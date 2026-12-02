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
        "rustc": rust.get("release", ""),
        "llvm": rust.get("LLVM version", ""),
        "target": rust.get("host", ""),
        "python": platform.python_version(),
    }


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