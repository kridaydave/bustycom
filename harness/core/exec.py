"""One measured process run.

fork + execvpe + wait4, so wall time, CPU, and max RSS come from the same
sample. A background thread polls /proc for tree-wide RSS and PSS when asked.

Two peaks, two meanings:
  maxrss_kb     the exact per-process high-water mark from wait4 (ru_maxrss)
  tree_rss_kb   the sum of VmRSS over the process tree, sampled: shared pages
                count once per process, so a parallel build is overstated
  tree_pss_kb   the sum of Pss from smaps_rollup over the tree, sampled: shared
                pages are split by mapping, so it does not overstate a build

A process shorter than one poll interval cannot be sampled at all. The sampler
polls eagerly (1 ms for the first 20 ms, then 20 ms), and when even that misses
a 6 ms `rustc --version` the row says so: `tree_pss_kb` is null, never a
fabricated zero, and `pss_samples` counts what the sampler actually read.
`tree_samples` counts the readings that saw the tree alive at all, and
`pss_supported` records whether this host exposes `Pss`; both let the gate tell
a process too short to poll from a kernel that cannot report Pss. `pss_denied`
counts live processes that refused the read itself (dumpability or ownership),
so a target that hides its Pss is a broken measurement, never a short process.
"""

import os
import re
import signal
import subprocess
import threading
import time

_RSS = re.compile(r"^VmRSS:\s+(\d+) kB", re.MULTILINE)
_PSS = re.compile(r"^Pss:\s+(\d+) kB", re.MULTILINE)


def _children(pid: int) -> list[int]:
    try:
        with open(f"/proc/{pid}/task/{pid}/children") as f:
            return [int(x) for x in f.read().split()]
    except (OSError, ValueError):
        return []


def _vm_kb(pid: int, pattern: re.Pattern, name: str) -> int:
    try:
        with open(f"/proc/{pid}/{name}") as f:
            m = pattern.search(f.read())
        return int(m.group(1)) if m else 0
    except OSError:
        return 0


def _rss_kb(pid: int) -> int:
    return _vm_kb(pid, _RSS, "status")


def _pss_read(pid: int) -> tuple[int, str]:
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
    m = _PSS.search(text)
    return (int(m.group(1)) if m else 0), ("" if m else "empty")


def _pss_kb(pid: int) -> int:
    # smaps_rollup exists since Linux 4.14; an unreadable or absent file is
    # zero, which the caller reports as "not sampled" rather than a false 0.
    return _pss_read(pid)[0]


def _tree_walk(root_pid: int) -> tuple[int, int, dict[str, int]]:
    """(summed VmRSS kB, summed Pss kB, Pss read failures) over the tree."""
    rss, pss, seen, stack, failures = 0, 0, set(), [root_pid], {}
    while stack:
        pid = stack.pop()
        if pid in seen:
            continue
        seen.add(pid)
        rss += _rss_kb(pid)
        value, why = _pss_read(pid)
        pss += value
        if why:
            failures[why] = failures.get(why, 0) + 1
        stack.extend(_children(pid))
    return rss, pss, failures


def _tree_kb(root_pid: int) -> tuple[int, int]:
    """(summed VmRSS kB, summed Pss kB) over root_pid and its descendants."""
    rss, pss, _ = _tree_walk(root_pid)
    return rss, pss


def tree_rss_kb(root_pid: int) -> int:
    return _tree_kb(root_pid)[0]


def tree_pss_kb(root_pid: int) -> int:
    return _tree_kb(root_pid)[1]


class _Sampler(threading.Thread):
    daemon = True

    # Sample eagerly: a 6 ms `rustc --version` exits inside a single 20 ms
    # interval. A 1 ms cadence for the first 20 ms gets a short process a few
    # readings, then the existing 20 ms cadence takes over.
    FAST_INTERVAL_S = 0.001
    FAST_WINDOW_S = 0.02
    SLOW_INTERVAL_S = 0.02

    def __init__(self, pid: int):
        super().__init__()
        self.pid, self.peak, self.peak_pss = pid, 0, 0
        # A tree smaller than a page of PSS is still a real peak; only "never
        # sampled" is reported, so a tiny process does not look unmeasured.
        self.pss_seen = False
        # How many readings actually carried a Pss, so a run the poller missed
        # is evidence instead of a zero that impersonates a measurement.
        self.pss_samples = 0
        # How many readings saw the tree alive at all. A row with zero of these
        # finished inside one poll interval; a row with samples but no Pss was
        # seen and the kernel still reported nothing, which is a read failure.
        self.tree_samples = 0
        # How many live processes refused the Pss read itself (dumpability or
        # ownership). That is a broken measurement and must not be excused as a
        # process too short to poll; a transient empty read is not a denial.
        self.pss_denied = 0
        self.stop = threading.Event()

    def run(self):
        started = time.perf_counter()
        while not self.stop.is_set():
            rss, pss, failures = _tree_walk(self.pid)
            self.peak = max(self.peak, rss)
            if rss:
                self.tree_samples += 1
                # Only a permission denial is a target refusing measurement; a
                # vanished or mid-exec child reports "gone" or "empty" and is
                # the short-process case the exemption exists for.
                self.pss_denied += failures.get("denied", 0)
            if pss:
                self.pss_seen = True
                self.pss_samples += 1
            self.peak_pss = max(self.peak_pss, pss)
            fast = time.perf_counter() - started < self.FAST_WINDOW_S
            self.stop.wait(self.FAST_INTERVAL_S if fast else self.SLOW_INTERVAL_S)


def run(cmd, cwd=".", env=None, timeout=900, monitor_tree=False, stdin_text="",
        capture_head=0):
    """Run cmd once. Never raises for a failing command: failures are data."""
    env = dict(os.environ if env is None else env)
    out_file = f"/tmp/busty-{os.getpid()}-{time.time_ns()}.out"
    err_file = f"/tmp/busty-{os.getpid()}-{time.time_ns()}.err"
    rd, wr = os.pipe()
    start = time.perf_counter_ns()
    pid = os.fork()
    if pid == 0:  # child
        try:
            os.close(rd)
            os.setsid()
            os.chdir(cwd)
            os.dup2(wr, 0)
            fd = os.open(out_file, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
            os.dup2(fd, 1)
            os.close(fd)
            fd = os.open(err_file, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
            os.dup2(fd, 2)
            os.close(fd)
            os.execvpe(cmd[0], list(cmd), env)
        except BaseException as exc:  # exec failed
            os.write(2, f"exec failed: {exc}\n".encode())
        finally:
            os._exit(127)
    os.close(wr)
    try:
        os.write(rd, stdin_text.encode())
    except OSError:
        pass
    os.close(rd)

    sampler = None
    if monitor_tree:
        sampler = _Sampler(pid)
        sampler.start()
    status = ru = None
    timed_out = False
    while True:
        wpid, status, ru = os.wait4(pid, os.WNOHANG)
        if wpid == pid:
            break
        if (time.perf_counter_ns() - start) / 1e9 > timeout:
            timed_out = True
            try:
                os.killpg(pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            _, status, ru = os.wait4(pid, 0)
            break
        time.sleep(0.005)
    wall_ms = (time.perf_counter_ns() - start) / 1e6
    if sampler:
        sampler.stop.set()
        sampler.join()

    def slurp(path):
        try:
            with open(path, errors="replace") as f:
                text = f.read()
        except OSError:
            return ""
        finally:
            try:
                os.unlink(path)
            except OSError:
                pass
        return text

    pss_samples = sampler.pss_samples if sampler else None
    pss_denied = sampler.pss_denied if sampler else None
    # Whether this kernel exposes Pss at all. A host without smaps_rollup makes
    # every PSS reading zero; that is a broken measurement, not a short process,
    # so the gate refuses the exemption when this is false.
    pss_supported = _pss_kb(os.getpid()) > 0 if sampler else None
    rec = {
        "wall_ms": round(wall_ms, 4),
        "user_ms": round(ru.ru_utime * 1000, 4) if ru else None,
        "sys_ms": round(ru.ru_stime * 1000, 4) if ru else None,
        "cpu_ms": round((ru.ru_utime + ru.ru_stime) * 1000, 4) if ru else None,
        # Exact per-process peak, straight from the kernel's accounting.
        "maxrss_kb": ru.ru_maxrss if ru else None,
        # Sampled tree peaks; RSS double counts shared pages, PSS does not.
        "tree_rss_kb": sampler.peak if sampler and sampler.peak > 1024 else 0,
        # A peak the sampler never observed is null, not zero: a number the
        # harness did not measure must never look like one it did.
        "tree_pss_kb": sampler.peak_pss if sampler and sampler.pss_seen else None,
        "pss_samples": pss_samples,
        "tree_samples": sampler.tree_samples if sampler else None,
        "pss_denied": pss_denied,
        "pss_supported": pss_supported,
        "exit": os.waitstatus_to_exitcode(status) if status is not None else None,
        "timed_out": timed_out,
    }
    if pss_samples == 0:
        if pss_supported is False:
            rec["tree_pss_unmeasured"] = (
                "Pss is not readable on this host (/proc/<pid>/smaps_rollup "
                "reported no Pss), so the tree PSS could not be measured")
        elif pss_denied:
            rec["tree_pss_unmeasured"] = (
                f"the process tree was seen alive ({sampler.tree_samples} readings) "
                f"but refused the Pss read ({pss_denied} denied), so the tree PSS "
                f"could not be measured")
        else:
            rec["tree_pss_unmeasured"] = (
                f"the process tree exited inside one poll interval "
                f"({wall_ms:.1f} ms wall), so no Pss sample landed; "
                f"ru_maxrss is the exact peak")
    rec["stdout"] = slurp(out_file)
    rec["stderr"] = slurp(err_file)
    return finish(rec, capture_head)


def finish(rec: dict, capture_head: int = 0) -> dict:
    """Split a raw sample into the CSV row and the detailed record."""
    out, err = rec.pop("stdout", ""), rec.pop("stderr", "")
    rec["stdout_bytes"], rec["stderr_bytes"] = len(out), len(err)
    rec["stdout_head"] = out[:capture_head] if capture_head else ""
    rec["stderr_head"] = err[:capture_head] if capture_head else ""
    # The tail as well as the head: a compiler's last words before an abort are at
    # the end of stderr, and an abort message at the start of a long log is not
    # something rustc writes. Without this a memory abort is invisible.
    rec["stderr_tail"] = err[-400:] if capture_head and len(err) > 400 else ""
    return rec


def run_quick(cmd, timeout=10) -> tuple[int, str]:
    """Best-effort probe used by doctor/inventory. Never raises."""
    try:
        p = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout,
                           stdin=subprocess.DEVNULL)
        return p.returncode, (p.stdout + p.stderr).strip()
    except (OSError, subprocess.SubprocessError) as exc:
        return 127, str(exc)
