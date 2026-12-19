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
import signal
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


_ROLLUP = re.compile(r"^(Rss|Pss|Anonymous|AnonHugePages|Private_Dirty|Private_Clean|"
                     r"Shared_Clean|Shared_Dirty|Swap):\s+(\d+) kB", re.MULTILINE)


def rollup_kb(pid: int) -> dict:
    """One process's page-table resident set, from a single `smaps_rollup` read.

    `smaps_rollup` aggregates the process's mappings inside the kernel and reports
    the same resident set `VmRSS` counts, in one read; summing 35 separate mapping
    reads is a different number because the compiler keeps faulting pages in while
    they are read. `Rss` here is the basis the 10x bar is judged on: it is the pages
    the process actually has resident, not the kernel's water mark, so it can be
    split (anonymous against file-backed) and it moves when a build changes the
    binary's mapped text, which `VmHWM` only shows once everything is counted.
    """
    fields = ["Rss", "Pss", "Anonymous", "AnonHugePages", "Private_Dirty",
              "Private_Clean", "Shared_Clean", "Shared_Dirty", "Swap"]
    try:
        with open(f"/proc/{pid}/smaps_rollup") as f:
            found = {k: int(v) for k, v in _ROLLUP.findall(f.read())}
    except OSError:
        return {}
    return {name: found[name] for name in fields if name in found}


_LIBC_LIKE = ("libc", "ld-linux", "ld.so", "libgcc", "libm.so", "libpthread", "libdl",
              "librt", "libresolv", "libutil")


def smaps_classes_kb(pid: int, exe: str = None) -> dict:
    """The resident set by mapping class, from one full `/proc/<pid>/smaps` walk.

    A page-table sum is only comparable if it says what it counts. This splits the
    pages a stopped process holds into the classes that decide what a fix can move:

      own_text     the compiler's own file-backed image -- text, rodata, data: the
                   column the footprint work moves and `VmHWM` hides while the pages
                   are shared-clean
      own_anon     its heap, stack and anonymous mappings
      libc_ld      libc, the loader and the other system libraries it maps
      vdso         vdso, vvar, vsyscall
      other        anything else it maps by path
      shared_clean the part of all of the above that is shared-clean, so a reader can
                   see how much of the sum is not private to the process

    Taken while the process is stopped, so the walk and the sum describe one instant.
    """
    exe = exe or exe_link(pid)
    classes = {"own_text": 0, "own_anon": 0, "libc_ld": 0, "vdso": 0, "other": 0,
               "shared_clean": 0, "mappings": 0}
    try:
        with open(f"/proc/{pid}/smaps") as f:
            name, rss, shared = None, 0, 0
            for line in f:
                if line[:1].isdigit() or (line[:1] in "abcdef" and "-" in line.split()[0]):
                    if name is not None:
                        classes[name_class(name, exe)] += rss
                        classes["shared_clean"] += shared
                        classes["mappings"] += 1
                    fields = line.split()
                    name = fields[-1] if len(fields) > 5 else ""
                    rss, shared = 0, 0
                elif line.startswith("Rss:"):
                    rss = int(line.split()[1])
                elif line.startswith("Shared_Clean:"):
                    shared = int(line.split()[1])
            if name is not None:
                classes[name_class(name, exe)] += rss
                classes["shared_clean"] += shared
                classes["mappings"] += 1
    except (OSError, ValueError, IndexError):
        return {}
    return classes


def name_class(name: str, exe: str) -> str:
    if not name or name.startswith("[heap") or name.startswith("[stack") or name == "[anon]":
        return "own_anon"
    if name.startswith("[vdso") or name == "[vvar]" or name == "[vsyscall]":
        return "vdso"
    if exe and (name == exe or name.endswith(DELETED) and name.split(DELETED)[0] == exe):
        return "own_text"
    base = os.path.basename(name)
    return "libc_ld" if any(base.startswith(p) for p in _LIBC_LIKE) else "other"


# The quantum a file-backed fault maps on this host: one page touched takes the
# mapping's `Rss` up 64 kB, measured four times out of four on a 64 MB private map,
# and `madvise(MADV_RANDOM)` does not change it. So a text row is charged in these
# windows, and `blocks entered` is the number of them the compiler walked into.
BLOCK_KB = 64

# What the kernel appends to a mapping's name when the file behind it was replaced
# or removed while the process kept running. `/proc/<pid>/exe` carries it too, and
# a mapping of an image that was deleted is the *same image*, so both sides of every
# comparison between the two are stripped of it.
DELETED = " (deleted)"


def _page_kb() -> int:
    return os.sysconf("SC_PAGE_SIZE") // 1024


def proc_stat_faults(pid: int) -> dict:
    """`minflt` and `majflt` from `/proc/<pid>/stat`, fields 10 and 12.

    The kernel's own count of the faults a process has taken. It counts *entries*:
    the pages a fault maps around itself (`BLOCK_KB` worth, see [BLOCK_KB]) do not
    each add one. That is why a row needs both this number and the blocks, and why
    neither can be inferred from the other.
    """
    try:
        with open(f"/proc/{pid}/stat") as f:
            text = f.read()
    except OSError:
        return {}
    # Field 2 is parenthesised and may itself contain spaces: count from the last ")".
    tail = text[text.rfind(")") + 2:].split()
    try:
        return {"minflt": int(tail[7]), "majflt": int(tail[9])}
    except (IndexError, ValueError):
        return {}


def image_pages(pid: int, exe: str = None) -> dict:
    """Resident pages and `BLOCK_KB` blocks of the compiler's own image, from pagemap.

    `smaps` says how many bytes of a mapping are resident; it does not say *which*
    pages, and the row's cost is quantised by where they are. This reads the
    process's own page tables (`/proc/<pid>/pagemap`, present bit) for every mapping
    of its executable and counts the distinct `BLOCK_KB` windows holding at least one
    resident page -- the number that moves when a change removes a fault or moves one
    into a window already entered.

    Taken under [`frozen`], so the pages cannot move between the walk and the count.
    Returns `{}` when the kernel refuses pagemap for this process; a count that could
    not be read is null, never zero.

    A mapping of an image that was replaced on disk while its process ran is named
    `/path/to/exe (deleted)` in `maps`, where `/proc/<pid>/exe` still reads
    `/path/to/exe`: matching the two literally found no mapping at all and returned
    a page count of zero for a process whose text was entirely resident, which is a
    measurement that reads as "the image is not there". On a self-hosted runner that
    is an ordinary hour -- an interpreter or a toolchain upgraded under a running
    test -- so the suffix is stripped from both sides before they are compared.
    """
    exe = exe or exe_link(pid)
    named = exe.split(DELETED)[0]
    page_kb = _page_kb()
    per_block = max(1, BLOCK_KB // page_kb)
    out = {"own_image_pages": 0, "own_image_blocks": 0, "own_text_pages": 0,
           "own_text_blocks": 0, "block_kb": BLOCK_KB, "page_kb": page_kb}
    if not exe:
        return {}
    page_bytes = page_kb * 1024
    try:
        with open(f"/proc/{pid}/maps") as f:
            maps = f.read().splitlines()
        pm = open(f"/proc/{pid}/pagemap", "rb")
    except OSError:
        return {}
    with pm:
        for line in maps:
            fields = line.split()
            if len(fields) < 6 or fields[5].split(DELETED)[0] != named:
                continue
            lo, hi = (int(x, 16) for x in fields[0].split("-"))
            pages = (hi - lo) // page_bytes
            try:
                pm.seek((lo // page_bytes) * 8)
                bits = pm.read(pages * 8)
            except OSError:
                return {}
            if len(bits) < pages * 8:
                return {}
            first = lo // page_bytes
            present = [first + i for i in range(pages)
                       if (int.from_bytes(bits[i * 8:(i + 1) * 8], "little") >> 63) & 1]
            blocks = len({p // per_block for p in present})
            out["own_image_pages"] += len(present)
            out["own_image_blocks"] += blocks
            if "x" in fields[1]:
                out["own_text_pages"] += len(present)
                out["own_text_blocks"] += blocks
    return out


def frozen(pid: int, fn):
    """Run one reader against a stopped child, then let it run again.

    Never the harness's own pid: a reader that stops its caller deadlocks the run that
    is measuring, and a test that injects no class reader would otherwise stop itself.
    """
    if pid == os.getpid():
        return {}
    try:
        os.kill(pid, signal.SIGSTOP)
    except (ProcessLookupError, PermissionError):
        return {}
    try:
        return fn(pid)
    finally:
        try:
            os.kill(pid, signal.SIGCONT)
        except ProcessLookupError:
            pass


def frozen_rollup(pid: int, reader=None) -> dict:
    """The rollup of a process held still, so its resident set cannot move under the read.

    A sampled rollup is an undercount of the peak, and the undercount is asymmetric:
    measured on `bench/hello` against `rustc 1.96.1`, a 1 ms sampler reads **69.7 MB**
    where a stopped read reads **80.9 MB** -- rustc's peak is brief, so the poller
    misses it, while bustc's long plateau is caught exactly. A ratio of a caught peak
    to a missed one is a number about the poller, not about the compilers, and it read
    9.52x on a row that is really 10.18x.

    So when `VmRSS` reaches a new maximum the child is stopped, one `smaps_rollup` is
    read while it cannot fault another page in, and it is resumed: about fifteen of
    these per rep, each holding the compiler for ~0.2 ms. Do not optimise the stops
    away -- they are what makes the reference measurable.
    """
    return frozen(pid, reader or rollup_kb)


def exe_link(pid: int) -> str:
    try:
        return os.readlink(f"/proc/{pid}/exe")
    except OSError:
        return ""


def program_name(pid: int) -> str:
    """The basename of a process's image, falling back to its `comm`.

    `/proc/<pid>/exe` names the whole path and is what a reader compares against;
    `comm` is the kernel's 15-byte truncation of it (`busty-asm-helper` reads
    `busty-asm-helpe`), so it is the fallback for a process whose image has already
    been replaced or removed, not the first choice. Empty when neither can be read.
    """
    link = exe_link(pid).removesuffix(DELETED)
    if link:
        return os.path.basename(link)
    try:
        with open(f"/proc/{pid}/comm") as f:
            return f.read().strip()
    except OSError:
        return ""


def cmdline(pid: int) -> list:
    """A process's argv as a list of strings, or [] when it cannot be read."""
    try:
        with open(f"/proc/{pid}/cmdline", "rb") as f:
            return [w.decode("utf-8", "replace") for w in f.read().split(b"\0") if w]
    except OSError:
        return []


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
                 interval_s: float = HWM_INTERVAL_S, read=None, read_rollup=None,
                 read_rss=None, read_classes=None, read_blocks=None,
                 read_faults=None):
        super().__init__()
        self.pid = pid
        self.expect = expect
        self.argv0_expected = argv0_expected
        self.interval_s = interval_s
        self.read = read or hwm_kb
        # The page-table resident peak, read only while `VmHWM` is climbing: each
        # `smaps_rollup` is a kernel walk of the process's mappings (~0.1-0.3 ms),
        # and taking one on every 1 ms tick would cost more than the compile it
        # measures. A new high-water mark is exactly when new pages are being
        # faulted in, which is where the peak of `Rss` is set too.
        self.read_rollup = read_rollup or frozen_rollup
        self.read_rss = read_rss or rss_kb
        # The mapping classes at the peak, from one full smaps walk taken while the
        # child is stopped. Re-walked only when the resident peak has risen by 256 kB,
        # which keeps it to a handful of walks per rep while still describing the peak
        # that the verdict uses.
        self.read_classes = read_classes or (lambda pid: frozen(pid, smaps_classes_kb))
        # Pages and blocks of the compiler's own image, from the same frozen stop: the
        # classes say how many bytes of text are resident, this says how many 64 kB
        # windows they landed in, which is what a change can actually move.
        self.read_blocks = read_blocks or (lambda pid: frozen(pid, image_pages))
        self.read_faults = read_faults or proc_stat_faults
        self.blocks = {}
        self.faults = {}
        self.classes = {}
        self.classified_kb = 0
        self.frozen_at_hwm = 0
        self.vm_rss_peak = 0
        self.rss_peak = 0
        self.rss_detail = {}
        self.rss_at_s = 0.0
        self.rss_samples = 0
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
        # The page peak is keyed on `VmRSS`, not on `VmHWM`: the water mark is updated
        # on the kernel's own schedule and lags the resident set, and the rollup has to
        # be read while the set is at its largest.
        # Two signals, because each alone misses: `VmRSS` falling back between samples
        # hides the top of a trajectory, and the water mark is updated by the kernel on
        # its own schedule. A freeze on either a new resident maximum *or* a new water
        # mark catches the peak from both sides -- measured on `bench/hello` at 10 reps,
        # resident-only missed rustc's top by 7 MB on 1 rep in 10 (74.4 MB against
        # 81.5) and moved the row from 10.3x to 9.7x.
        resident = self.read_rss(self.pid)
        fresh_hwm = value > self.frozen_at_hwm
        fresh_resident = bool(resident) and resident > self.vm_rss_peak
        # A third trigger, for the top of the trajectory: while the resident set is
        # within 3% of the water mark, freeze on every tick. The peak of a compile that
        # lasts a few hundred milliseconds can sit flat for less than one sampling
        # interval, and a row whose low edge is set by whether the poller landed on it is
        # a row about the poller -- measured on CI, 2 reps in 10 read rustc 4.5 MB low and
        # the range's low edge went from 10.2 to 9.58.
        at_the_top = bool(resident) and value and resident >= 0.97 * value
        if fresh_hwm or fresh_resident or at_the_top:
            if fresh_hwm:
                self.frozen_at_hwm = value
            if fresh_resident:
                self.vm_rss_peak = resident
            faults = self.read_faults(self.pid)
            if faults:
                self.faults = faults
            rollup = self.read_rollup(self.pid)
            if rollup:
                self.rss_samples += 1
                rss = rollup.get("Rss") or 0
                if rss > self.rss_peak:
                    self.rss_peak = rss
                    self.rss_detail = rollup
                    self.rss_at_s = round(time.perf_counter() - self._t0, 4)
                    # Pages and blocks describe the same instant: a new resident peak is
                    # the moment the row is about, and one frozen pagemap read there says
                    # how many 64 kB windows those pages landed in.
                    blocks = self.read_blocks(self.pid)
                    if blocks:
                        self.blocks = blocks
                    if rss - self.classified_kb >= 256:
                        split = self.read_classes(self.pid)
                        if split:
                            self.classes = split
                            self.classified_kb = rss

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
    """(summed VmRSS kB, summed Pss kB, Pss read failures, pids walked) over the tree.

    The two readers are injected, never looked up here: a caller that owns a
    row's units also owns its reader, so patching the reader where the row is
    read is patching the one the sampler calls.

    The pids come back because naming a process must not cost a second walk: the
    membership is already read here, and the sampler names only the members it has
    not named yet.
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
    return rss, pss, failures, seen


def tree(root_pid: int, rss=None, pss=None) -> tuple:
    """(summed VmRSS kB, summed Pss kB) over root_pid and every descendant."""
    rss, pss, _, _ = _tree_walk(root_pid, rss, pss)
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
        # Every process this tree ever held, by the basename of its image, and the
        # name of the one holding the peak. A peak that includes a child is a cost
        # the compiler caused, and a number cannot say whether that child was the
        # host's linker or a helper the compiler spawned to move work out of its own
        # address space -- so the identity is kept beside the kB and the gate reads it.
        self.child_names = set()
        self.peak_name = None
        # The pids already read as a program, so each is named once rather than on
        # every poll. A pid caught before its own `execve` is deliberately not added:
        # `Command::new` forks and *then* execs, so a child in that window still looks
        # exactly like the parent, and a bar that charged it would charge every rung
        # that links for the `cc` it had not become yet. Naming waits for the exec.
        #
        # This set is never pruned, so a pid the kernel recycles inside one sampled
        # run is not read again and the program that inherited it goes unnamed. That
        # is under-reporting and nothing worse: the kB a name sits beside comes from
        # the walk on every poll, never from this set, so no peak moves. Exactness
        # would be a `pid -> starttime` map keyed on `/proc/<pid>/stat` field 22; the
        # box's `pid_max` is not small, and a chip-lifetime run spawns hundreds of
        # processes rather than tens of thousands.
        self._named = set()
        self.stop = threading.Event()
        # `_started` belongs to threading.Thread; this clock is ours.
        self._t0 = time.perf_counter()

    def run(self):
        while not self.stop.is_set():
            rss, pss, failures, members = _tree_walk(self.pid, self.rss, self.pss)
            at = time.perf_counter() - self._t0
            if rss:
                self.tree_samples += 1
                # Only a permission denial is a target refusing measurement; a
                # vanished or mid-exec child reports "gone" or "empty" and is the
                # short-process case the exemption exists for.
                self.pss_denied += failures.get("denied", 0)
                self._name_members(members)
            if rss > self.peak:
                self.peak = rss
                self.peak_at_s = round(at, 4)
                self.peak_pid = self._heaviest(self.pid)
                self.peak_name = program_name(self.peak_pid)
            if pss:
                self.pss_seen = True
                self.pss_samples += 1
            self.peak_pss = max(self.peak_pss, pss)
            if self.keep and len(self.series) < self.keep:
                self.series.append((round(at, 4), rss, pss))
            fast = at < self.FAST_WINDOW_S
            self.stop.wait(self.FAST_INTERVAL_S if fast else self.interval_s)

    def _name_members(self, members) -> None:
        """Name every process the tree holds, once each, as soon as it is a program.

        The names used to be collected only on a new high-water mark, and that mark
        is usually the fork before the root's own `execve`: the tree at that instant
        holds the harness's pages and no program below the root, and after `exec` the
        sum is *smaller*, so no later reading ever crossed the mark. Measured before
        this change, 137 of 150 runs of `/bin/sh -c 'sleep 0.25'` recorded no name at
        all while each was sampled 34 times — the names were missing, not the sample.
        Naming per pid costs a `readlink` and a `cmdline` once per process, so a
        compile pays that per helper it spawns, not once per 10 ms poll.

        A process is a program once `execve` has given it an argv, and the identity it
        is compared against is the root's *now*, not one cached on the first sample: a
        cache taken before the root's own exec never matches the root again, and every
        fork of the root then reads as a program.

        The fork guard is **root-scoped**, and that is the whole of its reach: it names
        no pid whose own argv is empty, and it withholds a pid that matches the *root* on
        image and argv. A grandchild is never compared with *its own parent*, so a helper
        that forks and only then execs -- `cc` forking `as` -- can have the child named
        `cc` for the few ms before its exec, and because that pid is then marked named,
        the program it becomes is not read under it. The cost is a name in a set and
        never a byte of a peak: the kB beside the names comes from the walk on every
        poll, and the peak's owner is read by pid.
        """
        root = self._identity(self.pid)
        if not root[1]:
            # The root is inside its own exec window, so nothing under it can be
            # classified: every descendant of a root with no argv is a fork of it.
            return
        for pid in members:
            if pid == self.pid or pid in self._named:
                continue
            image, argv = self._identity(pid)
            if not argv:
                # No argv: `execve` has not finished, so this is not yet a program and
                # is retried on the next poll rather than charged.
                continue
            if argv == root[1] and (not image or image == root[0]):
                # The root's fork before its own exec: same image, same argv. Still
                # retried, because this same pid becomes a program on its next exec.
                continue
            self._named.add(pid)
            self.child_names.add(os.path.basename(image or program_name(pid)))

    @staticmethod
    def _identity(pid: int) -> tuple:
        """(image, argv) of a process, each empty when `/proc` refused the read.

        `image` is the empty string for a target we may not `readlink` — a different
        uid, a setuid image — which is the one case `program_name` labels from the
        kernel's `comm` instead.
        """
        return exe_link(pid).removesuffix(DELETED), cmdline(pid)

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
