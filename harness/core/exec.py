"""One measured process run.

fork + execvpe + wait4, so wall time, CPU, and max RSS come from the same
sample. A background thread polls /proc for tree-wide RSS when asked.
"""

import os
import re
import signal
import subprocess
import threading
import time

_RSS = re.compile(r"^VmRSS:\s+(\d+) kB", re.MULTILINE)


def _children(pid: int) -> list[int]:
    try:
        with open(f"/proc/{pid}/task/{pid}/children") as f:
            return [int(x) for x in f.read().split()]
    except (OSError, ValueError):
        return []


def _rss_kb(pid: int) -> int:
    try:
        with open(f"/proc/{pid}/status") as f:
            m = _RSS.search(f.read())
        return int(m.group(1)) if m else 0
    except OSError:
        return 0


def tree_rss_kb(root_pid: int) -> int:
    total, seen, stack = 0, set(), [root_pid]
    while stack:
        pid = stack.pop()
        if pid in seen:
            continue
        seen.add(pid)
        total += _rss_kb(pid)
        stack.extend(_children(pid))
    return total


class _Sampler(threading.Thread):
    daemon = True

    def __init__(self, pid: int):
        super().__init__()
        self.pid, self.peak, self.stop = pid, 0, threading.Event()

    def run(self):
        while not self.stop.is_set():
            self.peak = max(self.peak, tree_rss_kb(self.pid))
            self.stop.wait(0.02)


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

    rec = {
        "wall_ms": round(wall_ms, 4),
        "user_ms": round(ru.ru_utime * 1000, 4) if ru else None,
        "sys_ms": round(ru.ru_stime * 1000, 4) if ru else None,
        "cpu_ms": round((ru.ru_utime + ru.ru_stime) * 1000, 4) if ru else None,
        "maxrss_kb": ru.ru_maxrss if ru else None,
        "tree_rss_kb": sampler.peak if sampler and sampler.peak > 1024 else 0,
        "exit": os.waitstatus_to_exitcode(status) if status is not None else None,
        "timed_out": timed_out,
    }
    rec["stdout"] = slurp(out_file)
    rec["stderr"] = slurp(err_file)
    return finish(rec, capture_head)


def finish(rec: dict, capture_head: int = 0) -> dict:
    """Split a raw sample into the CSV row and the detailed record."""
    out, err = rec.pop("stdout", ""), rec.pop("stderr", "")
    rec["stdout_bytes"], rec["stderr_bytes"] = len(out), len(err)
    rec["stdout_head"] = out[:capture_head] if capture_head else ""
    rec["stderr_head"] = err[:capture_head] if capture_head else ""
    return rec


def run_quick(cmd, timeout=10) -> tuple[int, str]:
    """Best-effort probe used by doctor/inventory. Never raises."""
    try:
        p = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout,
                           stdin=subprocess.DEVNULL)
        return p.returncode, (p.stdout + p.stderr).strip()
    except (OSError, subprocess.SubprocessError) as exc:
        return 127, str(exc)