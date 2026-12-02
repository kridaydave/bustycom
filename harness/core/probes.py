"""Numbers that a compiler prints about itself.

Each probe gets the captured streams of a case and returns JSON-able facts plus
any artifact files worth keeping.
"""

import json
import os
import re


def parse_time_passes(stderr: str) -> list:
    passes = []
    for line in stderr.splitlines():
        if not line.startswith("time: "):
            continue
        try:
            item = json.loads(line[6:])
        except json.JSONDecodeError:
            continue
        passes.append({
            "pass": item.get("pass"),
            "seconds": item.get("time"),
            "rss_start_mb": round(item.get("rss_start", 0) / 1e6, 3),
            "rss_end_mb": round(item.get("rss_end", 0) / 1e6, 3),
        })
    passes.sort(key=lambda p: p["seconds"] or 0, reverse=True)
    return passes


def parse_type_sizes(text: str) -> dict:
    types = [l for l in text.splitlines() if l.startswith("print-type-size type:")]
    fields = [l for l in text.splitlines() if l.startswith("print-type-size ")]
    return {"records": len(fields), "types": len(types),
            "largest": [l.strip() for l in fields if "type:" in l][:0]}


def parse_codegen_stats(text: str) -> dict:
    stats = {}
    for line in text.splitlines():
        m = re.match(r"\s*(\w[\w -]*?):\s+([\d.]+)", line)
        if m and len(stats) < 40:
            try:
                stats[m.group(1).strip()] = float(m.group(2))
            except ValueError:
                continue
    return stats


def inventory(root: str) -> dict:
    from .exec import run_quick
    facts = {}
    for key, cmd in {"rustc": ["rustc", "-vV"], "cargo": ["cargo", "-V"],
                     "clippy": ["clippy-driver", "--version"], "rustdoc": ["rustdoc", "--version"],
                     "rustfmt": ["rustfmt", "--version"]}.items():
        code, out = run_quick(cmd, timeout=30)
        facts[key] = out.splitlines()[0] if out else ""
        facts[key + "_ok"] = code == 0
    code, sysroot = run_quick(["rustc", "--print", "sysroot"], timeout=30)
    sysroot = sysroot.strip()
    facts["sysroot"] = sysroot
    facts["sysroot_bytes"] = _du(sysroot) if sysroot else None
    libdir = os.path.join(sysroot, "lib", "rustlib",
                          "x86_64-unknown-linux-gnu", "lib") if sysroot else ""
    rlibs = [f for f in (os.listdir(libdir) if os.path.isdir(libdir) else []) if f.endswith(".rlib")]
    facts["std_rlib_files"] = len(rlibs)
    facts["std_rlib_bytes"] = sum(os.path.getsize(os.path.join(libdir, f)) for f in rlibs)
    for key, cmd in {"targets": ["rustc", "--print", "target-list"],
                     "host_cpus": ["rustc", "--print", "target-cpus"],
                     "lints": ["rustc", "-W", "help"]}.items():
        code, out = run_quick(cmd, timeout=60)
        facts[key] = len(out.splitlines()) if code == 0 else None
    code, out = run_quick(["rustc", "+nightly", "-Z", "help"], timeout=60)
    facts["nightly_flags"] = len(out.splitlines()) if code == 0 else None
    facts["sample"] = _binary_info(facts["rustc"])
    return facts


def _du(path: str):
    try:
        return int(os.popen(f"du -sb {path!r}").read().split()[0])
    except (IndexError, ValueError):
        return None


def _binary_info(rustc_version: str) -> dict:
    return {"version": rustc_version.split(" (")[0] if rustc_version else ""}
