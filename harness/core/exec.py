"""One measured process run.

fork + execvpe + wait4, so wall time, CPU, and max RSS come from the same
sample. A background thread polls /proc for the child's own `VmHWM` from exec to
exit, and another polls the whole tree's RSS and PSS when asked, eagerly for the
first 20 ms and every 10 ms after that.

Four peaks, four meanings — and two of them are not "the process peak":
  process_hwm_kb  the child's own `VmHWM` from /proc, sampled every 2 ms from the
                  moment /proc/<pid>/exe names the program until it exits. This is
                  the compiler's own peak, and it is the number to quote.
  maxrss_kb       `wait4`'s `ru_maxrss`. The kernel initialises it at `fork` to
                  the *caller's* resident set and `exec` does not reset it, so it
                  is the parent's size at fork or the child's peak, whichever is
                  larger: `/bin/true` forked from a 214 MB harness reports
                  210,492 kB. Kept under its own name because it is the whole
                  reaped-tree figure a build question wants, and because it is
                  what caught this defect.
  tree_rss_kb     the sum of VmRSS over the process tree, sampled at 10 ms: shared
                  pages count once per process, so a parallel build is overstated
  tree_pss_kb     the sum of Pss from smaps_rollup over the tree, sampled: shared
                  pages are split by mapping, so it does not overstate a build

A process shorter than one poll interval cannot be sampled at all. The sampler
polls eagerly (1 ms for the first 20 ms, then 10 ms), and when even that misses
a 6 ms `rustc --version` the row says so: `tree_pss_kb` is null, never a
fabricated zero, and `pss_samples` counts what the sampler actually read.
`tree_samples` counts the readings that saw the tree alive at all, and
`pss_supported` records whether this host exposes `Pss`; both let the gate tell
a process too short to poll from a kernel that cannot report Pss. `pss_denied`
counts live processes that refused the read itself (dumpability or ownership),
so a target that hides its Pss is a broken measurement, never a short process.

`rss_gap` is the GAP `sampler.py` reports: the sampled tree peak above the
highest number the run's own counters reach, which is memory no pass boundary
and no `ru_maxrss` can name. It is measured, it is a lower bound, and it is
never subtracted from a peak.
"""

import os
import shutil
import signal
import subprocess
import sys
import threading
import time

from . import sampler as smp

# Kept as module-level names: `case` code and the tests read them here. The
# sampler lives in `sampler.py`; these are the same objects, not copies, so a test
# that patches `ex._pss_read` patches what the sampler calls.
_children = smp.children
_rss_kb = smp.rss_kb
_pss_kb = smp.pss_kb
_pss_read = smp._pss_read
_tree_walk = smp._tree_walk
_rss = smp._RSS
_pss = smp._PSS
tree_rss_kb = smp.tree_rss_kb
tree_pss_kb = smp.tree_pss_kb
_Sampler = smp.TreeSampler
_HwmSampler = smp.HwmSampler
_hwm_kb = smp.hwm_kb


def _program_path(cmd, cwd, env) -> str:
    """The file `execvpe` will exec, resolved the way the child would see it.

    Only a name is needed — the sampler compares it with /proc/<pid>/exe to know
    the exec has happened — so a name that cannot be resolved is "" and the
    sampler falls back to "any program that is not the parent's own".
    """
    program = cmd[0]
    if os.sep in program:
        return os.path.realpath(os.path.join(cwd, program))
    found = shutil.which(program, path=env.get("PATH", ""))
    return os.path.realpath(found) if found else ""


def run(cmd, cwd=".", env=None, timeout=900, monitor_tree=False, stdin_text="",
        capture_head=0, rss_interval_s=None, rss_keep=0, series_path=None,
        stderr_keep_path=None, stamp_rows=False, return_series=False):
    """Run cmd once. Never raises for a failing command: failures are data."""
    env = dict(os.environ if env is None else env)
    out_file = f"/tmp/busty-{os.getpid()}-{time.time_ns()}.out"
    err_file = f"/tmp/busty-{os.getpid()}-{time.time_ns()}.err"
    rd, wr = os.pipe()
    srd = swr = None
    if stamp_rows:
        srd, swr = os.pipe()
    start = time.perf_counter_ns()
    # The floor `ru_maxrss` will carry, recorded so a row can show whose size it
    # is. Read before the fork, because that is when the kernel takes it.
    parent_rss = _rss_kb(os.getpid())
    expect = _program_path(cmd, cwd, env)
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
            if stamp_rows:
                # A pipe, so the parent can timestamp each row as the pass that
                # wrote it ends. That is what turns a phase boundary into a
                # window the 10 ms tree series can be read against.
                os.close(srd)
                os.dup2(swr, 2)
                os.close(swr)
            else:
                fd = os.open(err_file, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
                os.dup2(fd, 2)
                os.close(fd)
            os.execvpe(cmd[0], list(cmd), env)
        except BaseException as exc:  # exec failed
            os.write(2, f"exec failed: {exc}\n".encode())
        finally:
            os._exit(127)
    os.close(wr)
    if stamp_rows:
        os.close(swr)
    try:
        os.write(rd, stdin_text.encode())
    except OSError:
        pass
    os.close(rd)

    rows = []
    stamp_thread = None
    if stamp_rows:
        def _drain():
            buf = b""
            with open(err_file, "wb") as sink:
                while True:
                    chunk = os.read(srd, 65536)
                    if not chunk:
                        break
                    sink.write(chunk)
                    buf += chunk
                    while b"\n" in buf:
                        line, buf = buf.split(b"\n", 1)
                        if line.startswith(b"time: "):
                            rows.append((time.perf_counter(), line.decode("utf-8", "replace")))
                if buf:
                    sink.write(buf)
            os.close(srd)
        stamp_thread = threading.Thread(target=_drain, daemon=True)
        stamp_thread.start()

    # The compiler's own peak costs one /proc read every 2 ms and is the number a
    # memory row quotes; it is always taken, tree monitor or not.
    # The cadence the page basis needs: `VmRSS` is what decides when the child is frozen
    # and its rollup read, and rustc's peak lasts a few tens of milliseconds. At 10 ms
    # the sampler misses it and the reference is undercounted by 13% -- 69.7 MB against
    # 80.9 MB on `bench/hello` -- which fails rows that the frozen read clears.
    hwm = _HwmSampler(pid, expect or None, os.path.basename(cmd[0]), read=_hwm_kb,
                      interval_s=(rss_interval_s or 0.002))
    hwm.start()
    sampler = None
    if monitor_tree:
        # The readers are handed over, not looked up inside the sampler, so a
        # test that patches where the row is read patches what the sampler calls.
        sampler = smp.TreeSampler(pid, rss_interval_s or smp.DEFAULT_INTERVAL_S, rss_keep,
                                  rss=_rss_kb, pss=_pss_read)
        sampler.start()
    status = ru = None
    timed_out = False
    while True:
        # `WNOWAIT` looks at the exit without reaping it, so the last `VmHWM`
        # reading still finds /proc/<pid> — a reaped child's peak can no longer
        # be read at all, and the tail of a build is where the peak usually is.
        exited = os.waitid(os.P_PID, pid, os.WEXITED | os.WNOHANG | os.WNOWAIT) is not None
        if exited:
            hwm.sample()
            _, status, ru = os.wait4(pid, 0)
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
    hwm.stop.set()
    hwm.join()
    if stamp_thread:
        # The child's exit closes the pipe's write end, so this is the last row.
        stamp_thread.join(timeout=5)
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
    maxrss = ru.ru_maxrss if ru else None
    tree_rss = sampler.peak if sampler and sampler.peak > 1024 else 0
    rec = {
        "wall_ms": round(wall_ms, 4),
        "user_ms": round(ru.ru_utime * 1000, 4) if ru else None,
        "sys_ms": round(ru.ru_stime * 1000, 4) if ru else None,
        "cpu_ms": round((ru.ru_utime + ru.ru_stime) * 1000, 4) if ru else None,
        # The child's own peak, sampled from exec to exit. This is the number to
        # quote for "how much memory did this process use"; null when the process
        # exited before the exec gate opened, never zero.
        "process_hwm_kb": hwm.peak if hwm.samples else None,
        # The page-table resident peak: `smaps_rollup`'s `Rss` at the moment it was
        # highest, which is the basis the 10x bar is judged on. `process_hwm_kb` is
        # published beside it -- the kernel's water mark and the summed mapping read
        # disagree by ~1.5 MB on a quiet 6.1 host and by almost nothing on a host
        # that counts shared pages in both, and the row says both rather than
        # letting a reader pick.
        "process_rss_peak_kb": hwm.rss_peak if hwm.rss_samples else None,
        "process_rss_detail": hwm.rss_detail or None,
        # The mapping classes the page sum covers, taken at the peak while the child was
        # stopped: own text/rodata, own anonymous, libc and the loader, vdso, other, and
        # how much of all of it is shared-clean. A sum that does not say this is a
        # census without a timestamp.
        "process_rss_classes": hwm.classes or None,
        # The same peak, counted the way a text change can move it: the 64 kB windows
        # of the compiler's own image that hold at least one resident page, and the
        # kernel's own fault count (entries into those windows). `own_text_pages` is an
        # exact page count from the page tables, not the `Rss` line of a mapping walk.
        "process_image": hwm.blocks or None,
        "process_peak_faults": hwm.faults or None,
        "process_rss_samples": hwm.rss_samples,
        "hwm_samples": hwm.samples,
        "hwm_peak_at_s": hwm.peak_at_s if hwm.samples else None,
        # `wait4`'s figure. Its floor is the *parent's* resident set at fork
        # (`exec` does not reset it), recorded here so a row shows whose size the
        # number is: `/bin/true` from a 214 MB harness reads 210,492 kB.
        "process_minflt": ru.ru_minflt if ru else None,
        "process_majflt": ru.ru_majflt if ru else None,
        "maxrss_kb": maxrss,
        "maxrss_includes_parent_kb": parent_rss,
        # Sampled tree peaks; RSS double counts shared pages, PSS does not.
        "tree_rss_kb": tree_rss,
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
    if sampler:
        # The same reading under the name every GAP row reads, plus the peak's
        # owner and time, so a peak is never an unattributed number.
        rec["tree_rss_peak_kb"] = tree_rss
        rec["rss_samples"] = sampler.tree_samples
        rec["rss_interval_s"] = round(sampler.interval_s, 4)
        rec["rss_peak_at_s"] = sampler.peak_at_s
        # The GAP's floor is the process's *own* peak: a parent-inclusive floor
        # hides memory, because anything the child holds below the harness's size
        # stops counting as outside the process. Rows carry which floor was used.
        floor = hwm.peak if hwm.samples else maxrss
        rec["rss_gap"] = smp.gap(tree_rss, floor)
        rec["rss_gap_basis"] = "process_hwm_kb" if hwm.samples else "maxrss_kb"
        # Which programs the tree held, so the tree peak's extra kB can be attributed
        # to the host's linker or to a helper the compiler spawned itself. A peak with
        # no name beside it is a cost nobody can charge to an owner.
        rec["tree_child_names"] = sorted(sampler.child_names)
        rec["tree_peak_name"] = sampler.peak_name
        if series_path:
            try:
                sampler.write_series(series_path)
                rec["rss_series_path"] = series_path
            except OSError as exc:
                rec["rss_series_error"] = str(exc)
        if return_series:
            rec["rss_series"] = sampler.series
    if stamp_thread:
        # Times are on the sampler's clock when there is one, so a window and the
        # series it is read against share an origin; otherwise on the run's start.
        origin = sampler._t0 if sampler else start / 1e9
        rec["row_stamps"] = [[round(at - origin, 4), line] for at, line in rows]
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
                f"process_hwm_kb is the process's own peak")
    rec["stdout"] = slurp(out_file)
    rec["stderr"] = slurp(err_file)
    return finish(rec, capture_head, stderr_keep_path)


def finish(rec: dict, capture_head: int = 0, stderr_keep_path: str = None) -> dict:
    """Split a raw sample into the CSV row and the detailed record."""
    out, err = rec.pop("stdout", ""), rec.pop("stderr", "")
    rec["stdout_bytes"], rec["stderr_bytes"] = len(out), len(err)
    # The whole stderr as its own file, before the capture cuts it: a pass table
    # can be 4.5 MB and the one row a measurement exists to find can be in the
    # middle the capture drops. This file is what the probe parses; the head and
    # tail below are for a human and an abort message.
    if stderr_keep_path:
        try:
            with open(stderr_keep_path, "w") as f:
                f.write(err)
            rec["stderr_full_path"] = stderr_keep_path
        except OSError as exc:
            rec["stderr_full_error"] = str(exc)
    rec["stdout_head"] = out[:capture_head] if capture_head else ""
    rec["stderr_head"] = err[:capture_head] if capture_head else ""
    # The tail as well as the head: a compiler's last words before an abort are at
    # the end of stderr, and an abort message at the start of a long log is not
    # something rustc writes. Without this a memory abort is invisible. The tail
    # is appended only when the head actually cut the stream, or a whole capture
    # would count its last rows twice.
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
