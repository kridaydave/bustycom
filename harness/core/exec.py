"""One measured process run.

fork + execvpe + wait4, so wall time, CPU, and max RSS come from the same
sample. A background thread polls /proc for tree-wide RSS and PSS when asked,
every 10 ms, and the samples and the GAP they expose live in `sampler.py`.

Three peaks, three meanings:
  maxrss_kb     the exact per-process high-water mark from wait4 (ru_maxrss)
  tree_rss_kb   the sum of VmRSS over the process tree, sampled at 10 ms: shared
                pages count once per process, so a parallel build is overstated
  tree_pss_kb   the sum of Pss from smaps_rollup over the tree, sampled: shared
                pages are split by mapping, so it does not overstate a build
and `rss_gap` says how far the sampled tree peak sits above the per-process
figure, which is memory `ru_maxrss` cannot report at all.
"""

import os
import resource
import signal
import subprocess
import sys
import time

from . import sampler as smp

# Kept as module-level names: `case` code and the tests read them here.
_children = smp.children
_rss_kb = smp.rss_kb
_pss_kb = smp.pss_kb
tree_rss_kb = smp.tree_rss_kb
tree_pss_kb = smp.tree_pss_kb
_Sampler = smp.TreeSampler


def run(cmd, cwd=".", env=None, timeout=900, monitor_tree=False, stdin_text="",
        capture_head=0, rss_interval_s=None, rss_keep=0, series_path=None):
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
        sampler = smp.TreeSampler(pid, rss_interval_s or smp.DEFAULT_INTERVAL_S, rss_keep)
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

    maxrss = ru.ru_maxrss if ru else None
    rec = {
        "wall_ms": round(wall_ms, 4),
        "user_ms": round(ru.ru_utime * 1000, 4) if ru else None,
        "sys_ms": round(ru.ru_stime * 1000, 4) if ru else None,
        "cpu_ms": round((ru.ru_utime + ru.ru_stime) * 1000, 4) if ru else None,
        # Exact per-process peak, straight from the kernel's accounting.
        "maxrss_kb": maxrss,
        # Sampled tree peaks; RSS double counts shared pages, PSS does not.
        "tree_rss_kb": sampler.peak if sampler and sampler.peak > 1024 else 0,
        "tree_pss_kb": sampler.peak_pss if sampler and sampler.pss_seen else 0,
        # The floor this instrument adds to every child: `fork` hands the child
        # the parent's resident set as copy-on-write pages, and `ru_maxrss` counts
        # them, so a child that allocates nothing still reports about this much.
        # Reported, never subtracted silently; the case floor in the plan is what
        # a peak is read against.
        "fork_floor_kb": resource.getrusage(resource.RUSAGE_SELF).ru_maxrss,
        "exit": os.waitstatus_to_exitcode(status) if status is not None else None,
        "timed_out": timed_out,
    }
    if sampler:
        rec["tree_rss_peak_kb"] = rec["tree_rss_kb"]
        rec["rss_samples"] = sampler.samples
        rec["rss_interval_s"] = round(sampler.interval_s, 4)
        rec["rss_peak_at_s"] = sampler.peak_at_s
        rec["rss_gap"] = smp.gap(rec["tree_rss_kb"], maxrss)
        if series_path:
            try:
                sampler.write_series(series_path)
                rec["rss_series_path"] = series_path
            except OSError as exc:
                rec["rss_series_error"] = str(exc)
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
    rec["stderr_tail"] = err[-400:] if capture_head and len(err) > capture_head else ""
    return rec


def run_quick(cmd, timeout=10) -> tuple:
    """Best-effort probe used by doctor/inventory. Never raises."""
    try:
        p = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout,
                           stdin=subprocess.DEVNULL)
        return p.returncode, (p.stdout + p.stderr).strip()
    except (OSError, subprocess.SubprocessError) as exc:
        return 127, str(exc)
