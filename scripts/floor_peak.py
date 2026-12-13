#!/usr/bin/env python3
"""What a compiler's floor is made of, read from outside through `/proc/<pid>/smaps`.

A peak is one number; a floor is a composition. This runs one compile of a chosen
input, samples the compiler's own mappings every 2 ms, and reports the sample with
the largest total resident set broken down by mapping: its own text, a shared library
or mmap'd metadata by path, anonymous heap, thread stacks.

Two things about the instruments, both learned the hard way, and both of which make a
reading that looks like a measurement:

  `ru_maxrss` is not a floor. The kernel's high-water mark is inherited across fork
  and `exec` does not clear it, so `/bin/true` launched from a 214 MB parent reports
  `ru_maxrss` of about 210 MB while its own `VmHWM` is 2.3 MB. Every total here is the
  child's own `smaps_rollup.Rss`, cross-checked against `VmHWM` elsewhere.

  `smaps` is a walk, not a snapshot. A mapping that changes while the file is being
  read can be listed twice; summing regions once gave 16.4 MB for a compile whose
  `smaps_rollup.Rss` and `VmHWM` both said 11.8 MB. Peaks come from `smaps_rollup`;
  the regions are only used to compose, and they are deduplicated by start address.

Sampling also has to wait for the child to stop being the parent: between `fork` and
`exec` the child still carries the sampler's own address space, so a sample taken
there measures Python. The sampler skips samples until `/proc/<pid>/exe` names
something other than the interpreter.

One JSON object on stdout; `--out` writes the same object. Exit 0 measured, 2 for bad
input, a missing compiler, a compile that failed, or one too short to sample at all.

  ./scripts/floor_peak.py --compiler rustc --case /tmp/empty.rs --out /tmp/rc-empty.json
  ./scripts/floor_peak.py --compiler compiler/target/release/bustc --case bench/hello/main.rs \
      --crate-type bin --edition 2021 --label bustc-hello
"""

import argparse
import json
import os
import shutil
import sys
import tempfile
import time

SAMPLE_S = 0.002
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)

from harness.core.sampler import BLOCK_KB, image_pages, proc_stat_faults  # noqa: E402


def _portable(path):
    """A committed artifact must not carry this host's home directory."""
    for prefix in (ROOT + "/", os.path.expanduser("~") + "/", tempfile.gettempdir() + "/"):
        if path.startswith(prefix):
            return path[len(prefix):]
    return path


def parse_kb(line):
    try:
        return int(line.split(":", 1)[1].split()[0])
    except (IndexError, ValueError):
        return 0


def read_regions(pid):
    """Every mapping with its Rss/Pss. Composition only -- see the module docstring."""
    try:
        with open("/proc/%d/smaps" % pid) as f:
            text = f.read()
    except OSError:
        return None
    regions, cur = [], None
    for line in text.splitlines():
        if line and line[0] in "0123456789abcdef" and "-" in line.split()[0]:
            parts = line.split()
            path = parts[5] if len(parts) > 5 else ""
            if path.startswith("["):
                path = path.split("]")[0] + "]"
            cur = {"region": " ".join(parts[:2]), "path": path, "rss": 0, "pss": 0,
                   "private_dirty": 0, "shared_clean": 0, "size": 0}
            regions.append(cur)
        elif cur is not None:
            if line.startswith("Rss:"):
                cur["rss"] = parse_kb(line)
            elif line.startswith("Pss:"):
                cur["pss"] = parse_kb(line)
            elif line.startswith("Private_Dirty:"):
                cur["private_dirty"] = parse_kb(line)
            elif line.startswith("Shared_Clean:"):
                cur["shared_clean"] = parse_kb(line)
            elif line.startswith("Size:"):
                cur["size"] = parse_kb(line)
    return regions


def read_rollup(pid):
    """The kernel's own aggregate, not a sum over a walk that a concurrent mmap can repeat."""
    out = {}
    try:
        with open("/proc/%d/smaps_rollup" % pid) as f:
            for line in f:
                key = line.split(":")[0]
                if key in ("Rss", "Pss", "Private_Dirty", "Private_Clean", "Shared_Clean",
                           "Anonymous"):
                    out[key] = parse_kb(line)
    except OSError:
        return None
    return out


def thread_count(pid):
    try:
        with open("/proc/%d/status" % pid) as f:
            for line in f:
                if line.startswith("Threads:"):
                    return int(line.split()[1])
    except OSError:
        pass
    return None


def sample_compile(argv, cwd, timeout):
    exe_parent = os.path.realpath(sys.executable)
    pid = os.fork()
    if pid == 0:
        try:
            os.chdir(cwd)
            devnull = os.open(os.devnull, os.O_WRONLY)
            os.dup2(devnull, 1)
            os.dup2(devnull, 2)
            os.execvp(argv[0], argv)
        finally:
            os._exit(127)
    samples, threads, start, status = [], 0, time.perf_counter(), None
    blocks_kb, blocks_at_peak = 0, {}
    while True:
        wpid, status, ru = os.wait4(pid, os.WNOHANG)
        if wpid == pid:
            break
        try:
            if os.path.realpath("/proc/%d/exe" % pid) == exe_parent:
                time.sleep(SAMPLE_S)
                continue
        except OSError:
            pass
        regions, rollup = read_regions(pid), read_rollup(pid)
        if regions and rollup:
            n = thread_count(pid)
            threads = max(threads, n or 0)
            faults = proc_stat_faults(pid)
            blocks = None
            # A page count says how much of the image is resident; the windows say how
            # many 64 kB blocks it landed in, which is the quantity a change moves. Only
            # walked when the resident set has risen, since it costs a pagemap read.
            if rollup["Rss"] > blocks_kb + BLOCK_KB - 1 or not blocks_at_peak:
                blocks = image_pages(pid)
                if blocks:
                    blocks_kb = rollup["Rss"]
                    blocks_at_peak = blocks
            samples.append({"t": round(time.perf_counter() - start, 4), "threads": n,
                            "regions": regions, "rollup": rollup, "faults": faults,
                            "image": blocks})
        if time.perf_counter() - start > timeout:
            os.kill(pid, 9)
        time.sleep(SAMPLE_S)
    wall = time.perf_counter() - start
    best = max(samples, key=lambda s: s["rollup"]["Rss"]) if samples else None
    return {"exit": os.waitstatus_to_exitcode(status) if status is not None else None,
            "image": blocks_at_peak,
            "peak_faults": (best or {}).get("faults") or {},
            # `wait4`'s own count for the child: the kernel's faults for its whole life,
            # including the pages it faulted after the peak sample was taken.
            "exit_minflt": ru.ru_minflt if ru else None,
            "exit_majflt": ru.ru_majflt if ru else None,
            "wall_ms": round(wall * 1000, 1), "samples": len(samples), "thread_peak": threads,
            # recorded, never used as a peak: see the module docstring
            "ru_maxrss_kb_unusable": ru.ru_maxrss if ru else None, "best": best}


def compose(best):
    """Bucket the peak sample by mapping kind, deduplicated by start address."""
    uniq = {}
    for r in best["regions"]:
        key = r["region"].split("-")[0]
        if key not in uniq or r["rss"] > uniq[key]["rss"]:
            uniq[key] = r
    buckets = {}
    for r in uniq.values():
        path = r["path"]
        if path == "":
            key = "anonymous"
        elif path.startswith("[stack"):
            key = "thread stacks"
        elif path.startswith("["):
            key = "special " + path.strip("[]").split(":")[0]
        elif "/rustlib/" in path:
            key = "sysroot metadata (mmap'd, shared)"
        else:
            key = path
        b = buckets.setdefault(key, {"rss_kb": 0, "pss_kb": 0, "private_dirty_kb": 0,
                                     "shared_clean_kb": 0, "regions": 0, "files": set()})
        for field in ("rss", "pss", "private_dirty", "shared_clean"):
            b[field + "_kb"] += r[field]
        b["regions"] += 1
        if path and not path.startswith("["):
            b["files"].add(os.path.basename(path))
    out = {}
    for key, v in sorted(buckets.items(), key=lambda kv: -kv[1]["rss_kb"]):
        v["files"] = sorted(v["files"])[:4]
        out[key] = v
    return out


def walk_totals(buckets):
    """The walk's own sum, and how far it sits from the rollup peak.

    A region walk is not atomic: pages can move between the walk and the rollup read,
    so the buckets sum above or below the peak (measured: +6.3% one run, -1% another).
    Composing must therefore be read as shares of the *walk*, not of the peak.
    """
    return {"walk_rss_kb": sum(v["rss_kb"] for v in buckets.values()),
            "walk_pss_kb": sum(v["pss_kb"] for v in buckets.values())}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--compiler", required=True, help="rustc, or a path to a bustc binary")
    ap.add_argument("--case", required=True, help="source file to compile")
    ap.add_argument("--label", default=None)
    ap.add_argument("--out", default=None)
    ap.add_argument("--crate-type", default="lib")
    ap.add_argument("--edition", default="2024")
    ap.add_argument("--timeout", type=int, default=600)
    ap.add_argument("--text", action="store_true")
    args = ap.parse_args()

    compiler = os.path.abspath(shutil.which(args.compiler) or args.compiler)
    if not os.path.exists(compiler):
        sys.stderr.write(json.dumps({"error": "no such compiler: %s" % args.compiler}) + "\n")
        return 2
    if not os.path.exists(args.case):
        sys.stderr.write(json.dumps({"error": "no such input: %s" % args.case}) + "\n")
        return 2
    out = os.path.abspath(args.out or os.path.join(os.getcwd(), "floor-peak.json"))
    os.makedirs(os.path.dirname(out), exist_ok=True)
    label = args.label or "%s-%s" % (os.path.basename(compiler),
                                     os.path.basename(args.case).replace(".rs", ""))
    argv = [compiler, "--edition", args.edition, "--crate-name",
            "floor_probe", "--crate-type", args.crate_type, os.path.abspath(args.case),
            "-o", os.path.join(tempfile.mkdtemp(prefix="floor-peak-"), "out.rlib")]
    rec = sample_compile(argv, os.path.dirname(out), args.timeout)
    best = rec["best"]
    payload = {"tool": "floor_peak.py", "label": label, "compiler": args.compiler,
               "case": args.case, "argv": argv[1:], "exit": rec["exit"],
               "wall_ms": rec["wall_ms"], "samples": rec["samples"],
               "thread_peak": rec["thread_peak"],
               "peak_rss_kb": best["rollup"]["Rss"] if best else None,
               "peak_pss_kb": best["rollup"].get("Pss") if best else None,
               "peak_private_dirty_kb": best["rollup"].get("Private_Dirty") if best else None,
               "peak_anonymous_kb": best["rollup"].get("Anonymous") if best else None,
               "ru_maxrss_kb_unusable": rec["ru_maxrss_kb_unusable"],
               # Beside the pages: the 64 kB windows of the compiler's own image that hold
               # a resident page at the peak sample, and the kernel's fault count. Pages
               # stay the primary number; these say what a text change can move.
               "own_image": rec.get("image") or None,
               "block_kb": BLOCK_KB,
               "peak_minflt": (rec.get("peak_faults") or {}).get("minflt"),
               "peak_majflt": (rec.get("peak_faults") or {}).get("majflt"),
               "exit_minflt": rec.get("exit_minflt"),
               "exit_majflt": rec.get("exit_majflt"),
               "buckets": compose(best) if best else {},
               "note": "peak_rss_kb is smaps_rollup.Rss of the child alone; ru_maxrss is "
                       "recorded and not used"}
    payload.update(walk_totals(payload["buckets"]) if payload["buckets"] else
                   {"walk_rss_kb": None, "walk_pss_kb": None})
    if payload["walk_rss_kb"] and payload["peak_rss_kb"]:
        payload["walk_over_rollup_pct"] = round(
            100.0 * (payload["walk_rss_kb"] - payload["peak_rss_kb"]) / payload["peak_rss_kb"], 1)
    for bucket in payload["buckets"].values():
        bucket["files"] = [_portable(f) for f in bucket["files"]]
    payload["buckets"] = {_portable(k): v for k, v in payload["buckets"].items()}
    payload["compiler"] = _portable(payload["compiler"])
    payload["case"] = _portable(payload["case"])
    with open(out, "w") as f:
        json.dump(payload, f, indent=2)
    if args.text:
        img = payload.get("own_image") or {}
        print("%s: peak %.1f MB RSS / %.1f MB PSS in %d samples, %s threads, "
              "own text %s blocks in %s pages, %s faults"
              % (label, (payload["peak_rss_kb"] or 0) / 1024.0,
                 (payload["peak_pss_kb"] or 0) / 1024.0, payload["samples"],
                 payload["thread_peak"], img.get("own_text_blocks", "-"),
                 img.get("own_text_pages", "-"), payload.get("exit_minflt", "-")))
        for key, v in payload["buckets"].items():
            if v["rss_kb"] < 1024:
                continue
            print("  %-46s %7.1f MB  %s" % (key[-46:], v["rss_kb"] / 1024.0,
                                            ",".join(v["files"])[:60]))
    else:
        print(json.dumps({k: payload[k] for k in ("label", "peak_rss_kb", "peak_pss_kb",
                                                  "samples", "thread_peak")}))
    if payload["exit"] != 0 or not payload["peak_rss_kb"]:
        # A compile that failed, or one too short to sample, is not a floor.
        sys.stderr.write(json.dumps({"error": "no peak measured", "label": label,
                                     "exit": payload["exit"],
                                     "samples": payload["samples"]}) + "\n")
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
