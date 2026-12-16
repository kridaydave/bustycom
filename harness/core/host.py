"""What machine is this, and is it quiet enough for a number to mean anything."""

import os
import platform
import re

from .exec import run_quick


def _read(path: str) -> str:
    try:
        with open(path) as f:
            return f.read().strip()
    except OSError:
        return ""


def host_info() -> dict:
    cpu = {}
    _, out = run_quick(["lscpu"], timeout=5)
    for line in out.splitlines():
        if ":" in line:
            k, v = line.split(":", 1)
            if k.strip() in {"Model name", "CPU(s)", "Thread(s) per core", "Core(s) per socket",
                             "Socket(s)", "CPU max MHz", "CPU min MHz", "L3 cache", "BogoMIPS"}:
                cpu[k.strip()] = v.strip()
    mem = {}
    for line in _read("/proc/meminfo").splitlines():
        if line.startswith(("MemTotal:", "MemAvailable:")):
            k, v = line.split(":", 1)
            mem[k] = v.strip()
    governors = set()
    try:
        for entry in os.listdir("/sys/devices/system/cpu"):
            if entry.startswith("cpu") and entry[3:].isdigit():
                g = _read(f"/sys/devices/system/cpu/{entry}/cpufreq/scaling_governor")
                if g:
                    governors.add(g)
    except OSError:
        pass
    rustc = run_quick(["rustc", "-vV"], timeout=20)[1]
    rust = {k: v for k, v in (l.split(": ", 1) for l in rustc.splitlines() if ": " in l)}
    return {
        "hostname": platform.node(),
        "kernel": platform.release(),
        "arch": platform.machine(),
        "cpu": cpu,
        "threads": os.cpu_count(),
        "memory": mem,
        "governors": sorted(governors),
        "hugepages": hugepages(),
        "alloc": alloc_probe(),
        "rustc": rust.get("release", ""),
        "llvm": rust.get("LLVM version", ""),
        "target": rust.get("host", ""),
        "python": platform.python_version(),
    }


def hugepages() -> dict:
    """How this host backs pages. sysfs only; `unknown` where the kernel has no THP.

    The setting is recorded because a compiler's own peak is a page count before it
    is a byte count: the same binary measured 23,360 kB on a 4-vCPU runner and
    21,108 kB on a 1-vCPU VM, and nothing in the source differed.
    """
    out = {}
    for key, path in ("enabled", "/sys/kernel/mm/transparent_hugepage/enabled"), ("defrag", "/sys/kernel/mm/transparent_hugepage/defrag"):
        raw = _read(path)
        chosen = re.search(r"\[(\w+)\]", raw)
        out[key] = chosen.group(1) if chosen else (raw or "unknown")
    return out


def _hwm_kb() -> int:
    for line in _read("/proc/self/status").splitlines():
        if line.startswith("VmHWM:"):
            try:
                return int(line.split()[1])
            except (IndexError, ValueError):
                return 0
    return 0


def alloc_probe(sizes_mb=(1, 4, 16)) -> dict:
    """What a touched allocation costs on this host, in kB of high-water mark.

    Each block is kept alive as the next is taken, so a step's figure is the cost of
    that many bytes and nothing else. On a host that rounds pages up, a step reads
    above the bytes asked for; the allocation overhead lands on every process the
    same way, which is why a peak can be compared only between rows that carry this.
    """
    steps, blocks = [], []
    try:
        for mb in sizes_mb:
            before = _hwm_kb()
            block = bytearray(mb * (1 << 20))
            for offset in range(0, len(block), 4096):
                block[offset] = 1
            steps.append({"mb": mb, "hwm_added_kb": _hwm_kb() - before})
            blocks.append(block)
    except MemoryError:
        return {"steps": steps, "note": "a block this size did not fit; the steps above are the ones it reached"}
    finally:
        del blocks
    return {"steps": steps}


def load_now() -> dict:
    l1, l5, l15 = os.getloadavg()
    return {"load1": round(l1, 2), "load5": round(l5, 2), "load15": round(l15, 2),
            "threads": os.cpu_count() or 1,
            "normalized": round(l1 / (os.cpu_count() or 1), 2)}


def thermal() -> dict:
    """MDS: quote the noise flags with the number. sysfs only, no sudo."""
    out = {}
    for key, path in {"governor": "/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor",
                      "cur_freq_khz": "/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq",
                      "max_freq_khz": "/sys/devices/system/cpu/cpu0/cpufreq/scaling_max_freq",
                      "boost": "/sys/devices/system/cpu/cpufreq/boost"}.items():
        v = _read(path)
        if v:
            out[key] = v
    return out


def noise(level_threshold: float = 0.5) -> dict:
    """Verdict on how trustworthy a number taken now would be."""
    load = load_now()
    busy = load["normalized"] > level_threshold
    flags = []
    if busy:
        flags.append(f"load {load['load1']} on {load['threads']} threads "
                     f"({load['normalized']}x); other work is running")
    th = thermal()
    if th.get("governor") == "powersave":
        flags.append("powersave governor; clock moves with load, so cold runs look faster than they are")
    return {"level": "busy" if busy else "quiet", "claimable": not busy,
            "load": load, "thermal": th, "flags": flags, "threshold": level_threshold}


def empty_reading(reading: str, noise_now: dict = None) -> str:
    """The refusal sentence for a host reading that came back empty, or "".

    A reading this harness takes from the kernel -- the resident pages of an image, a
    child's high-water mark, the Pss of a tree -- comes back empty for two reasons and
    the reading does not say which: the tree stopped producing it, or the host never
    allowed it. Reported as a failure, the second names the tree for what the machine
    was doing, which is how a required `selftest` lane went red at load 12 on the
    self-hosted box for one test out of 1021 (BUST-664).

    So a test refuses **by name** when the host has a reason, and keeps its assertion
    when it has none: a quiet host has no excuse for an empty reading. The refusal is a
    property of the reading *and* of the box, never of the reading alone -- a caller
    that skipped on the box alone would be a test that asserts nothing.
    """
    noise_now = noise() if noise_now is None else noise_now
    if noise_now["claimable"]:
        return ""
    load = noise_now["load"]
    return (f"an unmeasurable host: {reading}; load {load['load1']} on {load['threads']} "
            f"threads ({load['normalized']}x, over the {noise_now['threshold']}x this harness "
            f"stops claiming a number at), so the host is the candidate and the tree is not")


def canonical(host: dict) -> dict:
    """The fields a baseline must match before its numbers may be compared."""
    return {
        "arch": host.get("arch"),
        "cpu": host.get("cpu", {}).get("Model name"),
        "threads": host.get("threads"),
        "rustc": host.get("rustc"),
        "kernel": host.get("kernel"),
    }


def parse_version(text: str) -> tuple:
    return tuple(int(x) for x in re.findall(r"\d+", text or "")[:3])