"""Numbers that a compiler prints about itself.

Each probe gets the captured streams of a case and returns JSON-able facts plus
any artifact files worth keeping. Nothing here is allowed to record a success
it did not observe: a missing tool or a missing table is a reason to fail the
case, never a zero.
"""

import json
import os
import re
import shutil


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
            # The project's unit as well as the decimal one: kB/1024, so a row
            # can be subtracted from a `ru_maxrss` or a sampled tree peak without
            # a unit change nobody sees. rustc prints bytes.
            "rss_start_kb": int(item.get("rss_start", 0)) // 1024,
            "rss_end_kb": int(item.get("rss_end", 0)) // 1024,
        })
    passes.sort(key=lambda p: p["seconds"] or 0, reverse=True)
    return passes


# The rows a codegen decomposition reads. A row not in 1.96.1 is listed here so
# the artifact says "not emitted by this rustc" rather than leaving the reader
# to guess whether the capture cut it: measured 2026-12-05, `LLVM_module_optimize`,
# `LLVM_module_codegen` and `optimize` are not `-Ztime-passes` activities there.
REQUIRED_CODEGEN_ROWS = ("codegen_crate", "codegen_to_LLVM_IR",
                         "monomorphization_collector_graph_walk", "link_binary")
OPTIONAL_CODEGEN_ROWS = ("LLVM_passes", "join_worker_thread", "finish_ongoing_codegen",
                         "partition_and_assert_distinct_symbols",
                         "monomorphization_collector_root_collections",
                         "generate_crate_metadata", "LLVM_module_optimize",
                         "LLVM_module_codegen", "optimize", "join_codegen", "link_crate")

# Three counts of codegen rows, three names, because one name for two counts is how
# D-13 and D-17 happened. Every producer carries the name of the count it publishes:
#
#   codegen_rows_in_table      the map's set (experiments/frontend-1m's map.json and
#                              capture-cut-500k.json publish this count under this name)
#   codegen_boundary_rows      the pair a codegen window is read from, start and end
#   codegen_crate_rows         the single row a boundary RSS is taken from
#
# `test_codegen_row_names` pins that the three sets stay distinct and that a table
# carrying all of them reads three different counts.
CODEGEN_CRATE_ROW = "codegen_crate"
CODEGEN_BOUNDARY_ROWS = ("codegen_crate", "codegen_to_LLVM_IR")
CODEGEN_ROWS_IN_TABLE = ("codegen_crate", "codegen_to_LLVM_IR", "LLVM_passes",
                         "finish_ongoing_codegen", "codegen_module")


def parse_row_stamps(stamps) -> tuple:
    """`[[t_s, "time: {...}"], ...]` -> (rows with when they ended, passes skipped).

    The stamp is the moment the line arrived on the pipe, which is when the pass
    that wrote it ended: rustc writes a `time:` line as the pass returns, so the
    line is the end of that pass's window and `seconds` is its length.

    A row without `rss_start`/`rss_end` is skipped and named in the second return
    value: defaulting it to zero would publish a free phase.
    """
    rows, skipped = [], []
    for at, line in stamps or []:
        if not line.startswith("time: "):
            continue
        try:
            item = json.loads(line[6:])
        except json.JSONDecodeError:
            continue
        seconds = item.get("time")
        if item.get("rss_start") is None or item.get("rss_end") is None:
            # A row with no RSS is not a zero: defaulting it to 0 would make a
            # phase look free. The count of such rows is returned beside the table.
            skipped.append(str(item.get("pass")))
            continue
        rows.append({
            "pass": item.get("pass"),
            "seconds": seconds,
            "end_at_s": round(float(at), 4),
            "start_at_s": round(float(at) - float(seconds or 0), 4),
            "rss_start_kb": int(item["rss_start"]) // 1024,
            "rss_end_kb": int(item["rss_end"]) // 1024,
        })
    rows.sort(key=lambda r: r["end_at_s"])
    return rows, skipped


def window_peak(series, start_s: float, end_s: float) -> dict:
    """The highest whole-tree sample inside one pass's window.

    `series` is `[[t_s, tree_rss_kb, tree_pss_kb], ...]` on the same clock as the
    stamps. `n` says how many samples landed in the window: a peak read from no
    samples is not a peak, and a window narrower than the 10 ms cadence is
    reported as such instead of quoting a neighbouring phase's reading.
    """
    inside = [row for row in series or [] if start_s <= row[0] <= end_s]
    if not inside:
        return {"window_peak_kb": None, "window_peak_at_s": None, "samples": 0}
    best = max(inside, key=lambda row: row[1] or 0)
    return {"window_peak_kb": best[1], "window_peak_at_s": round(best[0], 4),
            "samples": len(inside)}


def check_expect(pattern: str, text: str, total: int = None) -> dict:
    """A probe assertion: a substring or regex the captured stderr must match.

    `text` is the head and the tail of stderr joined, so a line rustc writes last
    is seen even when the buffer is longer than the capture; `total` is the whole
    stderr's length for the failure message, since the joined text is not all of it.
    """
    text = text or ""
    out = {"pattern": pattern, "ok": True, "reason": ""}
    if pattern in text:
        return out
    try:
        if re.search(pattern, text):
            out["regex"] = True
            return out
    except re.error:
        pass
    out["ok"] = False
    out["reason"] = f"expect_stderr: stderr did not match {pattern!r} ({len(text)} bytes captured)"
    return out


_DURATION = re.compile(r"^([\d.]+)\s*(ns|us|\u00b5s|ms|s)?$")
_SCALE = {"ns": 1e-9, "us": 1e-6, "\u00b5s": 1e-6, "ms": 1e-3, "s": 1.0, None: 1.0}


def parse_duration(text):
    """'4.51s', '712.94ms', '0.00ns' -> seconds, or None when it is not a duration."""
    m = _DURATION.match((text or "").strip())
    if not m:
        return None
    try:
        return float(m.group(1)) * _SCALE[m.group(2)]
    except (KeyError, ValueError):
        return None


def parse_summarize(text: str) -> list:
    """The table `summarize summarize <dir>` prints, ranked by self time."""
    rows, header = [], None
    for line in (text or "").splitlines():
        line = line.strip()
        if not line.startswith("|"):
            continue
        cells = [c.strip() for c in line.strip("|").split("|")]
        lowered = [c.lower() for c in cells]
        if "item" in lowered and "self time" in lowered:
            header = lowered
            continue
        if header is None or not "".join(cells).strip("-: "):
            continue

        def col(*names):
            for name in names:
                if name in header and header.index(name) < len(cells):
                    return cells[header.index(name)]
            return None

        item, self_s = col("item"), parse_duration(col("self time"))
        if not item or self_s is None:
            continue
        count = col("item count")
        pct = col("% of total time")
        try:
            pct = round(float(pct), 3) if pct is not None else None
        except ValueError:
            pct = None
        rows.append({"query": item, "self_s": round(self_s, 6),
                     "total_s": (lambda v: None if v is None else round(v, 6))(
                         parse_duration(col("time"))),
                     "pct": pct,
                     "count": int(count) if count and count.isdigit() else None})
    rows.sort(key=lambda r: r["self_s"], reverse=True)
    for i, row in enumerate(rows, 1):
        row["rank"] = i
    return rows


def resolve_summarize(argv) -> list | None:
    """The argv prefix that runs measureme's summarize, or None when it is absent."""
    argv = [str(a) for a in (argv or ["summarize"])]
    head = os.path.expanduser(argv[0])
    if os.sep in argv[0]:
        return argv if os.access(head, os.X_OK) else None
    return argv if shutil.which(argv[0]) else None


def self_profile_dir(argv) -> str | None:
    """The directory a rustc command asked -Zself-profile to write."""
    argv = [str(a) for a in argv or []]
    for i, tok in enumerate(argv):
        value = None
        if tok in ("-Z", "--") and i + 1 < len(argv):
            value = argv[i + 1]
        elif tok.startswith("-Z") and len(tok) > 2:
            value = tok[2:]
        if value and value.startswith("self-profile="):
            return value.split("=", 1)[1] or None
    return None


def parse_type_sizes(text: str) -> dict:
    types = [l for l in text.splitlines() if l.startswith("print-type-size type:")]
    fields = [l for l in text.splitlines() if l.startswith("print-type-size ")]
    return {"records": len(fields), "types": len(types),
            "largest": [l.strip() for l in fields if "type:" in l][:0]}


_META_SECTION = re.compile(r"^(\S.*?)\s{2,}([\d_]+)(?:\s+\(\s*([\d.]+)%)?")


def parse_meta_stats(text: str) -> dict:
    """The per-section byte table `-Zmeta-stats` prints on stderr.

    Sections are what the encoder wrote, not what a dependent reads: `mir` is
    bodies, everything else is the index a dependent walks to find an item.
    A table with no sections, or a total of zero, is a failed probe, never a
    zero sample.
    """
    sections, total = {}, None
    for line in (text or "").splitlines():
        if not line.startswith("meta-stats "):
            continue
        body = line[len("meta-stats "):]
        m = _META_SECTION.match(body)
        if not m:
            continue
        name, size = m.group(1).strip(), int(m.group(2).replace("_", ""))
        if name == "Total":
            total = size
        elif name != "Section":
            sections[name] = size
    if total is None:
        total = sum(sections.values())
    mir = sections.get("mir", 0)
    return {
        "sections": sections,
        "section_count": len(sections),
        "total_bytes": total,
        "mir_bytes": mir,
        "index_bytes": total - mir,
        "mir_share_pct": round(100.0 * mir / total, 1) if total else None,
    }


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
