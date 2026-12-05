#!/usr/bin/env python3
"""Re-render the 1M baseline page from its committed logs, and fail on any drift.

`experiments/1m-baseline/README.md` publishes what rustc costs at 750,000 and at
1,000,000 lines: the ten arm rows, both `rlib` tiers' rep spreads, the
`-Z time-passes` readings and their relation to those spreads, the pass-table
boundaries, and the tenth-of-peak headroom. Every one of those figures is a
field of a log or an evidence file in that directory, and this script is their
only writer: `--write` re-renders the marked blocks, and the default mode
re-renders them again and compares the result with the page character for
character.

Why it exists: until this gate, a percentage on that page could be typed wrong
and every check in the repository stayed green (bustycom#41, and the audit's
D-20/D-21). Four rules follow from that, and each is enforced below:

- **every published number re-derives from a committed log**, or is a declared
  constant in this file whose block says where it came from;
- **a log that is missing, empty or short is a failure, not a skip**: a
  comparison against nothing is not a pass (`NoSubject`), and each predicate
  that could see an empty subject is asked to fail on one (`self_test`);
- **each percentage prints the operands it divides**, in one unit, and the
  check fails when they do not divide to it;
- **every ledger row that quotes the page is read, against the block it is
  about**: a row free to drift from the page is how this defect crossed in the
  first place, so a number a row quotes must be that block's own token (not a
  substring of it), a percentage must divide from operands on its row, and the
  spread rows must carry every percentage the arms block prints;
- **the prose carries no figure at all**: every number lives in a block that
  re-derives it from a log, and the prose points at the block. A rule of
  "the token appears in some block" was not enough -- a prose copy sat outside
  the mutation test and could drift to any value another block held.

  ./scripts/check_1m_baseline.py                 # the committed page
  ./scripts/check_1m_baseline.py --mutate        # plus every numeric token flipped
  ./scripts/check_1m_baseline.py --write         # rewrite the blocks from the logs
  ./scripts/check_1m_baseline.py --readme ... --root ... --text

Exit 0 when the page re-derives and no mutation passes, 2 on any disagreement.
One JSON object on stdout unless `--text`.
"""

import argparse
import difflib
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
DEFAULT_EXPERIMENT = os.path.join(ROOT, "experiments", "1m-baseline")
DEFAULT_README = os.path.join(DEFAULT_EXPERIMENT, "README.md")
DEFAULT_LEDGER = os.path.join(ROOT, "docs", "claim-ledger.md")

# The date the run happened, from the BUST-39 report. No log carries a
# timestamp, so this is the one figure in the blocks that is typed rather than
# parsed, and its row says so. Everything else is read out of logs/.
MEASURED_ON = "2026-12-04"
# The programme's memory target: a tenth of rustc's measured peak. A stated
# target, not a reading, and the ceiling block names it as the programme's.
TARGET_MULTIPLE = "10×"

SECTIONS = ("runtime", "fixture", "arms", "peak", "ceiling")
# The ledger rows that quote this page. A row free to drift from the page is how
# D-20/D-21 crossed in the first place, so the check reads every one of them:
# each figure a row quotes has to appear in a rendered block (the row cannot
# carry a number the page does not print, nor swap the operands under a figure
# the page does), each row's percentages have to divide from operands the row
# prints, and the rows that quote the spreads and deltas have to carry every
# percentage those blocks publish.
# Each row is read against the block it is about, so a figure can only pass by
# being that block's own: a substring test over the whole page let `6,501.6` be
# truncated to `6` and `163.15` to `163.1`, since both strings occur somewhere.
LEDGER_ROWS = {
    "BS-1": ("arms",),
    "BS-2": ("arms",),
    "BS-3": ("arms",),
    "BS-4": ("arms",),
    "BS-5": ("arms",),
    "BS-6": ("arms",),
    "BS-7": ("fixture",),
}
SPREAD_ROWS = ("BS-3", "BS-5")
# A number in a ledger row: not part of an identifier (a digest, `750k`) and not
# a tier label, so only the figures a row actually quotes are compared.
LEDGER_NUMBER = re.compile(r"(?<![0-9A-Za-z_.])\d[\d,]*(?:\.\d+)?(?![0-9A-Za-z])")
# A row or PR reference (`D-20`, `PG-7`, `#43`) is a pointer, not a reading.
REFERENCE = re.compile(r"\b[A-Z]{1,3}-\d+\b|#\d+")
BEGIN = ("<!-- 1m-baseline:%s rendered from logs/ and evidence/ by "
         "scripts/check_1m_baseline.py; re-derived and compared by the same script -->")
END = "<!-- /1m-baseline:%s -->"

# A figure outside the rendered blocks. The rule is not "a number that appears in
# a block somewhere" -- that only asked whether a token existed and left a prose
# copy free to drift to any value another block held -- it is *no figure in the
# prose at all*: a published figure lives in a block that re-derives it, and the
# prose points at the block instead of restating it.
#
# What counts as a figure is any run of digits, commas and one decimal point,
# except a tier label (`750k`, `1M`, `500k`), whose multiplier sits immediately
# after the digits. Code spans and fenced blocks are commands and identifiers,
# not claims, and are read out before the scan.
FIGURE = re.compile(r"(?<![0-9A-Za-z_.])\d[\d,]*(?:\.\d+)?")
LABEL_MULTIPLIERS = "kKMG"
FENCE = re.compile(r"^```.*?^```", re.S | re.M)
INLINE = re.compile(r"`[^`\n]*`")
# A percentage and the operands it divides. A ratio that divides a MiB numerator
# by a decimal-MB denominator reads as one basis while dividing two (D-18, D-19),
# so a line that prints a percentage has to print both numbers, in one unit, on
# the same line, and they have to divide to it.
PERCENT = re.compile(r"(?P<v>[+\u2212-]?\d+(?:\.\d+)?)\s?%")
OPERAND = re.compile(r"(?<![0-9A-Za-z.])(?P<n>\d[\d,]*(?:\.\d+)?)\s*(?P<u>kB|MiB|MB|GB|B)")
# A printed percentage is rounded to two places and its operands are exact
# integers, so the quotient lands within half a unit of the last place; a wrong
# digit at that place is 0.01 away, which is outside this band.
PERCENT_TOLERANCE = 0.0055


class NoSubject(Exception):
    """A comparison that has nothing to compare. Never a pass, never a skip."""


def read_text(path, label):
    if not os.path.exists(path):
        raise NoSubject("%s is missing, so nothing on the page can re-derive" % label)
    try:
        with open(path, encoding="utf-8") as handle:
            text = handle.read()
    except OSError as exc:
        raise NoSubject("%s cannot be read: %s" % (label, exc))
    if not text.strip():
        raise NoSubject("%s is empty, so a zero-row parse would pass as a match" % label)
    return text


def parse_results(path, label):
    """Every `RESULT` row in a log, or NoSubject -- never an empty list."""
    rows = []
    for line in read_text(path, label).splitlines():
        if line.startswith("RESULT "):
            try:
                rows.append(json.loads(line[len("RESULT "):]))
            except ValueError as exc:
                raise NoSubject("%s: a RESULT row is not JSON (%s)" % (label, exc))
    if not rows:
        raise NoSubject("%s carries no RESULT row" % label)
    return rows


def tier_of(row, label):
    match = re.search(r"/fixture/(\d+)/", row.get("cmd") or "")
    if not match:
        raise NoSubject("%s: a RESULT row names no fixture tier in its cmd" % label)
    return {"750000": "750k", "1000000": "1M"}.get(match.group(1)) or _unknown_tier(
        match.group(1), label)


def _unknown_tier(digits, label):
    raise NoSubject("%s: fixture tier %s is not one the page publishes" % (label, digits))


ARM_ROWS = (
    ("750k", "rlib", 1, "04-1m-rlib-rep1.log"),
    ("750k", "rlib", 2, "04b-1m-rlib-rep2.log"),
    ("750k", "time_passes", 1, "03-750k-arms.log"),
    ("750k", "metadata", 1, "03-750k-arms.log"),
    ("750k", "obj", 1, "03-750k-arms.log"),
    ("1M", "rlib", 1, "04-1m-rlib-rep1.log"),
    ("1M", "rlib", 2, "04b-1m-rlib-rep2.log"),
    ("1M", "time_passes", 1, "03-1m-arms.log"),
    ("1M", "metadata", 1, "03-1m-arms.log"),
    ("1M", "obj", 1, "03-1m-arms.log"),
)
REQUIRED_FIELDS = ("wall_s", "ru_maxrss_kb", "sampler_peak_kb", "exit_code",
                   "artifact_bytes", "mem_before_mb", "cmd")


def arms_of(logs):
    """The ten published arm rows, keyed and validated; one missing row is fatal."""
    cache = {}
    rows = {}
    for tier, arm, rep, name in ARM_ROWS:
        path = os.path.join(logs, name)
        label = "logs/" + name
        if name not in cache:
            cache[name] = parse_results(path, label)
        matches = [r for r in cache[name]
                   if r.get("arm") == arm and tier_of(r, label) == tier]
        if len(matches) != 1:
            raise NoSubject("%s: expected one `%s` row for %s, found %d"
                            % (label, arm, tier, len(matches)))
        row = matches[0]
        missing = [f for f in REQUIRED_FIELDS if row.get(f) in (None, "")]
        if missing:
            raise NoSubject("%s: the `%s` row for %s has no %s"
                            % (label, arm, tier, ", ".join(missing)))
        rows[(tier, arm, rep)] = dict(row, log=label)
    return rows


EVIDENCE_PASSES = ("expand_crate", "monomorphization_collector_graph_walk",
                   "partition_and_assert_distinct_symbols", "codegen_to_LLVM_IR",
                   "codegen_crate", "total")


def parse_evidence(path, label):
    """The kept `-Z time-passes` rows, keyed by pass; a missing pass is fatal."""
    rows = {}
    for line in read_text(path, label).splitlines():
        if line.startswith("time: "):
            try:
                row = json.loads(line[len("time: "):])
            except ValueError as exc:
                raise NoSubject("%s: a `time:` row is not JSON (%s)" % (label, exc))
            rows[row.get("pass", "")] = row
    if not rows:
        raise NoSubject("%s carries no `time:` row" % label)
    absent = [p for p in EVIDENCE_PASSES if p not in rows]
    if absent:
        raise NoSubject("%s does not carry %s, so the boundary table cannot re-derive"
                        % (label, ", ".join(absent)))
    for row in rows.values():
        if "rss_end" not in row:
            raise NoSubject("%s: the `%s` row has no rss_end" % (label, row.get("pass")))
    return rows


TRIM = re.compile(r"trimmed: (\d+) of (\d+) pass rows kept, (\d+) dropped")


def parse_trim(sources):
    """The evidence files' own trim header, which must agree across them."""
    seen = {}
    for path, label in sources:
        match = TRIM.search(read_text(path, label))
        if not match:
            raise NoSubject("%s carries no trim header, so the trimming sentence is typed"
                            % label)
        seen[label] = {"kept": match.group(1), "kept_total": match.group(2),
                       "dropped": match.group(3)}
    values = {tuple(sorted(row.items())) for row in seen.values()}
    if len(values) != 1:
        raise NoSubject("the evidence files disagree about how many rows were trimmed: %s"
                        % seen)
    return next(iter(seen.values()))


def parse_runtime(path, label, arms):
    """Host readings from the specs log, with MemAvailable taken from the arms."""
    text = read_text(path, label)

    def need(pattern, what):
        match = re.search(pattern, text, re.M)
        if not match:
            raise NoSubject("%s carries no %s" % (label, what))
        return match

    mem = need(r"^Mem:\s+(\d+)\s+\d+\s+\d+\s+\d+\s+\d+\s+\d+$", "`Mem:` row")
    swap = need(r"^Swap:\s+(\d+)\s", "`Swap:` row")
    cores = need(r"^---\n(\d+)\n---$", "`nproc` reading")
    disk = need(r"^overlay\s+(\d+)G\s+(\d+)M\s+\d+G\s+\d+%\s+/$", "`df` row")
    model = need(r"^model name\s*:\s*(.+)$", "`model name` reading")
    python = need(r"^Python (\d+\.\d+\.\d+)$", "Python version")
    kernel = need(r"^Linux \S+ (\S+) ", "kernel release")
    after = need(r'\(0, ("(?:[^"\\]|\\.)*")', "`=== after ===` rustc payload")
    versions = json.loads(after.group(1)).strip().splitlines()
    if len(versions) < 8 or not versions[0].startswith("rustc "):
        raise NoSubject("%s: the rustc payload is shorter than the eight lines the page quotes"
                        % label)
    available = [r["mem_before_mb"] for r in arms.values()]
    return {
        "mem_total": int(mem.group(1)),
        "swap": int(swap.group(1)),
        "cores": int(cores.group(1)),
        "disk_gb": int(disk.group(1)),
        "disk_used_mb": int(disk.group(2)),
        "model": model.group(1).strip(),
        "python": python.group(1),
        "kernel": kernel.group(1),
        "versions": versions[:8],
        "available_lo": min(available),
        "available_hi": max(available),
    }


def parse_fixture(path, label):
    """The two fixture fingerprint rows, keyed by tier; a tier missing is fatal."""
    rows = {}
    for line in read_text(path, label).splitlines():
        if line.startswith("{"):
            try:
                row = json.loads(line)
            except ValueError as exc:
                raise NoSubject("%s: a fingerprint row is not JSON (%s)" % (label, exc))
            tier = {"750000": "750k", "1000000": "1M"}.get(str(row.get("tier")))
            if tier:
                rows[tier] = row
    for tier in ("750k", "1M"):
        if tier not in rows:
            raise NoSubject("%s carries no fingerprint row for %s" % (label, tier))
    for row in rows.values():
        absent = [f for f in ("lines", "files", "bytes", "sha256", "tree_digest", "seed",
                              "fanout", "items") if row.get(f) in (None, "")]
        if absent:
            raise NoSubject("%s: the %s row has no %s"
                            % (label, row.get("tier"), ", ".join(absent)))
    return rows


def measure(root=DEFAULT_EXPERIMENT):
    """Everything the page publishes, read out of the committed logs."""
    logs = os.path.join(root, "logs")
    evidence = os.path.join(root, "evidence")
    arms = arms_of(logs)
    return {
        "root": root,
        "arms": arms,
        "runtime": parse_runtime(os.path.join(logs, "01-runtime-specs-and-toolchain.log"),
                                 "logs/01-runtime-specs-and-toolchain.log", arms),
        "fixture": parse_fixture(os.path.join(logs, "02-fixture-fingerprints.log"),
                                 "logs/02-fixture-fingerprints.log"),
        "tp": {
            "750k": parse_evidence(os.path.join(evidence, "tp-750k.stderr"),
                                   "evidence/tp-750k.stderr"),
            "1M": parse_evidence(os.path.join(evidence, "tp-1m.stderr"),
                                 "evidence/tp-1m.stderr"),
        },
        "trim": parse_trim([
            (os.path.join(evidence, "tp-750k.stderr"), "evidence/tp-750k.stderr"),
            (os.path.join(evidence, "tp-1m.stderr"), "evidence/tp-1m.stderr"),
        ]),
    }


# --- the arithmetic ---------------------------------------------------------
# Each of these raises on an empty subject: a spread over one rep is not zero,
# and a bound over no rows is not agreement.


def spread(values, label):
    """(max - min) / min over at least two readings, returned as a percentage."""
    if len(values) < 2:
        raise NoSubject("%s: a spread needs two readings, got %d" % (label, len(values)))
    low, high = min(values), max(values)
    if low <= 0:
        raise NoSubject("%s: a spread over a zero reading has no denominator" % label)
    return high - low, low, 100.0 * (high - low) / low


def delta(reading, base, label):
    """Reading against one named rep, as a percentage of that rep."""
    if not reading or not base:
        raise NoSubject("%s: a delta needs two non-zero readings" % label)
    return 100.0 * (reading - base) / base


def agreement_bound(rows, label):
    """The worst sampler-versus-ru_maxrss disagreement across the arm rows."""
    if not rows:
        raise NoSubject("%s: an agreement bound over no rows says nothing" % label)
    worst = max(rows, key=lambda r: abs(r["sampler_peak_kb"] - r["ru_maxrss_kb"])
                / r["ru_maxrss_kb"])
    if worst["ru_maxrss_kb"] <= 0:
        raise NoSubject("%s: a zero ru_maxrss_kb cannot bound anything" % label)
    return (100.0 * abs(worst["sampler_peak_kb"] - worst["ru_maxrss_kb"])
            / worst["ru_maxrss_kb"], worst)


def mib_of_kb(kb):
    return kb / 1024.0


def mib_of_bytes(count):
    return count / 1048576.0


def f_count(value):
    return "{:,}".format(value)


def f_mb(kb):
    return "{:,.1f}".format(mib_of_kb(kb))


def f_mib(count):
    return "{:,.1f}".format(mib_of_bytes(count))


def f_pct(value):
    return "{:.2f}".format(value).replace("-", "\u2212")


def f_signed_pct(value):
    return "{:+.2f}".format(value).replace("-", "\u2212")


# --- rendering --------------------------------------------------------------


def render_runtime(m):
    rt = m["runtime"]
    bound, worst = agreement_bound(list(m["arms"].values()), "the sampler bound")
    lines = [
        "| item | reading |",
        "|---|---|",
        "| memory | `MemTotal` %s MB, `MemAvailable` %s–%s MB before each arm, swap %s |"
        % (f_count(rt["mem_total"]), f_count(rt["available_lo"]),
           f_count(rt["available_hi"]), rt["swap"]),
        "| cores | `nproc` %s, `%s` |" % (rt["cores"], rt["model"]),
        "| disk | %s GB, %s MB used (the log's `df` row) |"
        % (rt["disk_gb"], f_count(rt["disk_used_mb"])),
        "| software | Python %s, kernel %s |" % (rt["python"], rt["kernel"]),
        "| peak basis | `wait4(2)` `ru_maxrss` in kB, printed as `kB / 1024`, so MB is MiB |",
        "| measured on | %s, from the report; no log carries a timestamp |" % MEASURED_ON,
        "",
        "```",
    ]
    lines += rt["versions"]
    lines += [
        "```",
        "",
        "The mid-run `VmRSS` sampler agrees with `ru_maxrss` to %s%% on the worst of the"
        " ten rows (%s kB on %s kB, the `%s` arm at %s)."
        % ("{:.3f}".format(bound), f_count(worst["sampler_peak_kb"]),
           f_count(worst["ru_maxrss_kb"]), worst["arm"], tier_of(worst, "the sampler row")),
    ]
    return "\n".join(lines)


def render_fixture(m):
    fixture = m["fixture"]
    lines = [
        "| tier | lines (`wc -l`) | files | source bytes | canonical `sha256` | tree digest |",
        "|---|---:|---:|---:|---|---|",
    ]
    for tier in ("750k", "1M"):
        row = fixture[tier]
        digest = row["tree_digest"].split()[0]
        lines.append("| %s | **%s** | %s | %s B (%s MiB) | `%s` | `%s` |"
                     % (tier, f_count(int(row["lines"])), f_count(int(row["files"])),
                        f_count(int(row["bytes"])), f_mib(int(row["bytes"])),
                        row["sha256"], digest))
    seed = fixture["1M"]
    lines += [
        "",
        "seed **%s**, fanout %s, `leaf_items` %s, rendered with the committed generator:"
        % (seed["seed"], seed["fanout"], seed["items"]),
        "",
        "```bash",
    ]
    for tier in ("750k", "1M"):
        lines.append("./scripts/gen_fixture.py --lines %-7s --out ~/busty1m/bench/fixture/%s"
                     % (fixture[tier]["lines"], fixture[tier]["lines"]))
    lines.append("```")
    return "\n".join(lines)


ARM_LABELS = {
    ("rlib", 1): "`rlib`, no extra flags — rep 1",
    ("rlib", 2): "`rlib`, no extra flags — rep 2",
    ("time_passes", 1): "`time_passes`: `-Z time-passes -Z time-passes-format=json`",
    ("metadata", 1): "`metadata`: `-Copt-level=0 --emit=metadata`",
    ("obj", 1): "`obj`: `-Copt-level=0 --emit=obj`",
}


def rlib_reps(m, tier):
    return [m["arms"][(tier, "rlib", rep)] for rep in (1, 2)]


def render_arms(m):
    lines = [
        "Every arm is `rustc --edition 2024 --crate-name fixture_<tier> --crate-type lib"
        " <src>/src/lib.rs -o <out>/<artifact>` plus the flags in its row, with"
        " `RUSTC_BOOTSTRAP=1` in the environment, which is how `-Z` runs on stable here"
        " (`harness/core/runner.py`). The full command line is the `cmd` field of every"
        " `RESULT` row in the logs.",
        "",
        "| tier | arm (flags after the common prefix) | `ru_maxrss` kB | MB | wall s | artifact B | log |",
        "|---|---|---:|---:|---:|---:|---|",
    ]
    for tier in ("750k", "1M"):
        for arm, rep in (("rlib", 1), ("rlib", 2), ("time_passes", 1), ("metadata", 1),
                         ("obj", 1)):
            row = m["arms"][(tier, arm, rep)]
            mb = "**%s**" % f_mb(row["ru_maxrss_kb"]) if arm == "rlib" else f_mb(row["ru_maxrss_kb"])
            lines.append("| %s | %s | %s | %s | %.2f | %s | `%s` |"
                         % (tier, ARM_LABELS[(arm, rep)], f_count(row["ru_maxrss_kb"]), mb,
                            row["wall_s"], f_count(row["artifact_bytes"]), row["log"]))
    exits = sorted({r["exit_code"] for r in m["arms"].values()})
    reps_1m = rlib_reps(m, "1M")
    reps_750 = rlib_reps(m, "750k")
    delta_1m, low_1m, pct_1m = spread([r["ru_maxrss_kb"] for r in reps_1m], "the 1M reps")
    delta_750, low_750, pct_750 = spread([r["ru_maxrss_kb"] for r in reps_750], "the 750k reps")
    peaks_1m = sorted(r["ru_maxrss_kb"] for r in reps_1m)
    lines += [
        "",
        "Every arm exits %s. `rlib` is the arm the repository's ceiling is stated against,"
        " and it is the only arm with two reps: **the 1M peak is quoted as %s–%s MB, never"
        " as a single draw**."
        % (" and ".join(str(e) for e in exits), f_mb(peaks_1m[0]), f_mb(peaks_1m[-1])),
        "",
        "Each spread is `(max − min) ÷ min` over that tier's two `rlib` reps:"
        " **%s kB ÷ %s kB** at 1M (%s%%) and **%s kB ÷ %s kB** at 750k (%s%%)."
        % (f_count(delta_1m), f_count(low_1m), f_pct(pct_1m),
           f_count(delta_750), f_count(low_750), f_pct(pct_750)),
        "",
        "`-Z time-passes` reads %s kB at 750k and %s kB at 1M, which is inside the `rlib`"
        " reps' own spread at both tiers: against `rlib` rep 1 the flag moves the peak by"
        " %s%% (%s kB on %s kB) at 750k and %s%% (%s kB on %s kB) at 1M."
        % (f_count(m["arms"][("750k", "time_passes", 1)]["ru_maxrss_kb"]),
           f_count(m["arms"][("1M", "time_passes", 1)]["ru_maxrss_kb"]),
           f_signed_pct(delta(m["arms"][("750k", "time_passes", 1)]["ru_maxrss_kb"],
                              reps_750[0]["ru_maxrss_kb"], "the 750k time_passes delta")),
           f_count(m["arms"][("750k", "time_passes", 1)]["ru_maxrss_kb"]),
           f_count(reps_750[0]["ru_maxrss_kb"]),
           f_signed_pct(delta(m["arms"][("1M", "time_passes", 1)]["ru_maxrss_kb"],
                              reps_1m[0]["ru_maxrss_kb"], "the 1M time_passes delta")),
           f_count(m["arms"][("1M", "time_passes", 1)]["ru_maxrss_kb"]),
           f_count(reps_1m[0]["ru_maxrss_kb"])),
        "",
        "The `rlib` artifact is byte-identical with and without the flag (%s B at 750k,"
        " %s B at 1M), so the `time_passes` arm and the `rlib` arm are interchangeable"
        " within the reps' own spread."
        % (f_count(m["arms"][("750k", "time_passes", 1)]["artifact_bytes"]),
           f_count(m["arms"][("1M", "time_passes", 1)]["artifact_bytes"])),
    ]
    return "\n".join(lines)


BOUNDARY_LABELS = (
    ("expand_crate", "`expand_crate`"),
    ("monomorphization_collector_graph_walk", "`monomorphization_collector_graph_walk`"),
    ("partition_and_assert_distinct_symbols", "`partition_and_assert_distinct_symbols`"),
    ("codegen_crate", "`codegen_to_LLVM_IR` / `codegen_crate` (highest recorded)"),
)


def render_peak(m):
    trim = m["trim"]
    lines = [
        "Each file is trimmed from %(kept_total)s pass rows to the %(kept)s the report cites, and"
        " its first line says so; the %(dropped)s dropped rows are the passes the report does not"
        " quote." % trim,
        "",
        "| boundary | 750k → 1M, MB |",
        "|---|---:|",
    ]
    for key, label in BOUNDARY_LABELS:
        left = mib_of_bytes(m["tp"]["750k"][key]["rss_end"])
        right = mib_of_bytes(m["tp"]["1M"][key]["rss_end"])
        high = "**%s**" % "{:,.1f}".format(right) if key == "codegen_crate" else "{:,.1f}".format(right)
        lines.append("| %s | %s → %s |" % (label, "{:,.1f}".format(left), high))
    peak_750 = m["arms"][("750k", "time_passes", 1)]["ru_maxrss_kb"]
    peak_1m = m["arms"][("1M", "time_passes", 1)]["ru_maxrss_kb"]
    lines.append("| process peak (`ru_maxrss`, the `time_passes` arm) | %s → **%s** |"
                 % (f_mb(peak_750), f_mb(peak_1m)))
    highest = max(m["tp"]["1M"][k]["rss_end"] for k in EVIDENCE_PASSES if k != "total")
    highest_names = " / ".join("`%s`" % k for k in EVIDENCE_PASSES
                               if k != "total" and m["tp"]["1M"][k]["rss_end"] == highest)
    under = mib_of_kb(peak_1m) - mib_of_bytes(highest)
    total_1m = mib_of_bytes(m["tp"]["1M"]["total"]["rss_end"])
    lines += [
        "",
        "The highest boundary is {:,.1f} MB under the process peak at 1M, so the high-water"
        " mark sits inside {} and above every row of the table. rustc's own `total` row"
        " reports {:,.1f} MB at 1M.".format(under, highest_names, total_1m),
    ]
    return "\n".join(lines)


def render_ceiling(m):
    peaks = sorted(r["ru_maxrss_kb"] for r in rlib_reps(m, "1M"))
    return ("The programme's target is %s under rustc's measured peak, so a tenth of it is"
            " **%s–%s MB** (the 1M reps' %s MB ÷ 10 and %s MB ÷ 10) for the whole compiler"
            " at %s lines."
            % (TARGET_MULTIPLE, "{:,.1f}".format(mib_of_kb(peaks[0]) / 10),
               "{:,.1f}".format(mib_of_kb(peaks[-1]) / 10), f_mb(peaks[0]), f_mb(peaks[-1]),
               f_count(int(m["fixture"]["1M"]["lines"]))))


RENDER = {
    "runtime": render_runtime,
    "fixture": render_fixture,
    "arms": render_arms,
    "peak": render_peak,
    "ceiling": render_ceiling,
}


def render_all(m):
    return {key: RENDER[key](m) for key in SECTIONS}


# --- checking ---------------------------------------------------------------


def block(text, key):
    """The (start, end) span of one rendered block, or None when it is absent."""
    begin = BEGIN % key
    start = text.find(begin)
    if start < 0:
        return None
    start = text.find("\n", start) + 1
    end = text.find(END % key, start)
    if start <= 0 or end < 0:
        return None
    return start, end


def write_blocks(text, m):
    bounds = []
    for key in SECTIONS:
        span = block(text, key)
        if span is None:
            raise NoSubject("the README has no `1m-baseline:%s` block to write into" % key)
        bounds.append((key, span))
    for key, (start, end) in reversed(bounds):
        text = text[:start] + "\n" + render_all(m)[key] + "\n" + text[end:]
    return text


def basis_problems(rendered):
    """Every percentage prints its operands, in one unit, and they divide to it."""
    problems = []
    for number, line in enumerate(rendered.splitlines(), 1):
        values = PERCENT.findall(line)
        if not values:
            continue
        operands = [(float(m.group("n").replace(",", "")), m.group("u"))
                    for m in OPERAND.finditer(line)]
        if len(operands) < 2:
            problems.append("line %d prints a percentage with no operands beside it: %s"
                            % (number, line.strip()[:140]))
            continue
        candidates = []
        for a, ua in operands:
            for b, ub in operands:
                if ua != ub or b == 0:
                    continue
                candidates.append(100.0 * a / b)
                candidates.append(100.0 * (a - b) / b)
        for raw in values:
            value = float(raw.replace("\u2212", "-"))
            if not any(abs(value - c) <= PERCENT_TOLERANCE for c in candidates):
                problems.append("line %d prints %s%% and no pair of its operands divides"
                                " to it: %s" % (number, raw, line.strip()[:140]))
    return problems


def self_test():
    """Each predicate, asked to fail on a subject that says nothing.

    A comparison of two absences reads as agreement, so this exercises the
    spread, the delta, the agreement bound and the empty log and requires each
    to raise instead of returning a number.
    """
    worse = []

    def raises(call):
        try:
            call()
        except NoSubject:
            return True
        return False

    checks = (
        ("a spread over no reps", lambda: spread([], "x")),
        ("a spread over one rep", lambda: spread([6657652], "x")),
        ("a spread over a zero reading", lambda: spread([0, 5], "x")),
        ("a delta against a zero rep", lambda: delta(5, 0, "x")),
        ("an agreement bound over no rows", lambda: agreement_bound([], "x")),
        ("a log with no RESULT row",
         lambda: parse_results(os.devnull, "an empty log")),
        ("an evidence file with no kept pass",
         lambda: parse_evidence(os.devnull, "an empty evidence file")),
    )
    for label, call in checks:
        if not raises(call):
            worse.append("%s is accepted, so an empty subject passes as a reading" % label)
    for label, call in (("a spread over two reps", lambda: spread([1, 2], "x")),
                        ("a delta against a named rep", lambda: delta(3, 2, "x"))):
        try:
            call()
        except NoSubject as exc:
            worse.append("%s is refused: %s" % (label, exc))
    return worse


def prose_figures(text, spans):
    """Every figure in the prose: outside the blocks, code fences and code spans.

    Regions are blanked in place rather than cut, so the line numbers stay the
    page's own.
    """
    chars = list(text)

    def blank(start, end):
        for index in range(start, end):
            if chars[index] != "\n":
                chars[index] = " "

    for start, end in spans:
        blank(start, end)
    for pattern in (FENCE, INLINE, re.compile(r"<!--.*?-->")):
        for match in pattern.finditer(text):
            blank(match.start(), match.end())
    prose = "".join(chars)
    found = []
    for match in FIGURE.finditer(prose):
        after = prose[match.end():match.end() + 1]
        if after in LABEL_MULTIPLIERS and after:
            continue                      # `750k`, `1M`: a tier label, not a figure
        found.append((prose.count("\n", 0, match.start()) + 1, match.group(0)))
    return found


def ledger_row(text, rid):
    for line in text.splitlines():
        if line.startswith("| %s |" % rid):
            return line
    raise NoSubject("docs/claim-ledger.md carries no %s row to compare with the page" % rid)


def ledger_problems(rendered, ledger_text):
    """The ledger's quoted figures, against the page they quote, in both directions."""
    problems = []
    cells = {}
    for rid, sections in LEDGER_ROWS.items():
        cell = ledger_row(ledger_text, rid).split("|")[2]
        cells[rid] = cell
        block = "\n".join(rendered[key] for key in sections)
        inside = set(LEDGER_NUMBER.findall(block))
        for token in dict.fromkeys(LEDGER_NUMBER.findall(REFERENCE.sub(" ", cell))):
            if token not in inside:
                problems.append("docs/claim-ledger.md %s quotes %r and the %s block does not"
                                " carry it, so the row has drifted from the page"
                                % (rid, token, "/".join(sections)))
        problems += ["docs/claim-ledger.md %s quotes %s" % (rid, problem)
                     for problem in basis_problems(cell)]
    quoted = " ".join(cells[rid] for rid in SPREAD_ROWS)
    normal = lambda values: {v.replace("\u2212", "-").strip() for v in values}
    have = normal(PERCENT.findall(quoted))
    for value in sorted(normal(PERCENT.findall(rendered["arms"]))):
        if value not in have:
            problems.append("the page prints %s%% and the ledger's %s rows quote only %s, so the"
                            " row has drifted from the page"
                            % (value, "/".join(SPREAD_ROWS), ", ".join(sorted(have))))
    return problems


def check(readme, m, ledger_text=None):
    """The page against a re-render of its own logs."""
    problems = []
    rendered = render_all(m)
    spans = {}
    for key in SECTIONS:
        span = block(readme, key)
        if span is None:
            problems.append("the README has no `1m-baseline:%s` block to check" % key)
            continue
        spans[key] = span
        carried = readme[span[0]:span[1]]
        if carried.strip("\n") != rendered[key].strip("\n"):
            diff = "\n".join(difflib.unified_diff(
                carried.strip("\n").splitlines(), rendered[key].strip("\n").splitlines(),
                "README", "re-rendered", lineterm=""))
            problems.append("the `%s` block does not re-derive from the logs:\n%s" % (key, diff))
    if len(spans) != len(SECTIONS):
        return problems
    for number, token in prose_figures(readme, spans.values()):
        problems.append("the prose carries %r outside every rendered block (line %d), so"
                        " nothing re-derives it" % (token, number))
    problems += basis_problems("\n".join(readme[start:end] for start, end in spans.values()))
    problems += invariants(m)
    if ledger_text is not None:
        problems += ledger_problems(rendered, ledger_text)
    return problems


def invariants(m):
    """The sentences the renderer writes, checked against the rows they explain."""
    problems = []
    for tier in ("750k", "1M"):
        reps = [r["ru_maxrss_kb"] for r in rlib_reps(m, tier)]
        peak = m["arms"][(tier, "time_passes", 1)]["ru_maxrss_kb"]
        if not min(reps) <= peak <= max(reps):
            problems.append("the `time_passes` reading at %s (%s kB) is outside the `rlib`"
                            " reps' spread (%s), and the block says it is inside"
                            % (tier, f_count(peak), "–".join(f_count(v) for v in sorted(reps))))
        sizes = {m["arms"][(tier, "rlib", rep)]["artifact_bytes"] for rep in (1, 2)}
        sizes.add(m["arms"][(tier, "time_passes", 1)]["artifact_bytes"])
        if len(sizes) != 1:
            problems.append("the `time_passes` artifact at %s differs from `rlib`'s (%s),"
                            " and the block says byte-identical"
                            % (tier, ", ".join(f_count(s) for s in sorted(sizes))))
    exits = {r["exit_code"] for r in m["arms"].values()}
    if exits != {0}:
        problems.append("arms exited %s, and the block says every arm exits 0"
                        % sorted(exits))
    for tier in ("750k", "1M"):
        codegen = m["tp"][tier]["codegen_crate"]["rss_end"]
        llvm_ir = m["tp"][tier]["codegen_to_LLVM_IR"]["rss_end"]
        if "{:,.1f}".format(mib_of_bytes(codegen)) != "{:,.1f}".format(mib_of_bytes(llvm_ir)):
            problems.append("the two passes the boundary table names in one row end at %s"
                            " and %s B at %s, and the row prints one figure"
                            % (f_count(codegen), f_count(llvm_ir), tier))
    highest = max(m["tp"]["1M"][k]["rss_end"] for k in EVIDENCE_PASSES if k != "total")
    if highest != m["tp"]["1M"]["codegen_crate"]["rss_end"]:
        problems.append("the highest kept boundary is not the row the table marks as"
                        " highest recorded, and the block says it is")
    return problems


def mutations(readme, m, ledger_text=None):
    """Every numeric token in the blocks, changed: the check must fail on each."""
    caught, missed = [], []
    spans = [block(readme, key) for key in SECTIONS]
    if any(span is None for span in spans):
        return caught, ["no block to mutate"]
    for start, end in spans:
        carried = readme[start:end]
        for match in re.finditer(r"-?\d[\d,]*(?:\.\d+)?", carried):
            token = match.group(0)
            mutated = mutate_number(token)
            if mutated == token:
                continue
            changed = (readme[:start] + carried[:match.start()] + mutated
                       + carried[match.end():] + readme[end:])
            if check(changed, m, ledger_text):
                caught.append(token)
            else:
                missed.append(token)
    return caught, missed


def mutate_number(token):
    value = float(token.replace(",", ""))
    if value == 0:
        return token[:-1] + "1" if token[-1].isdigit() else token
    changed = value * 1.5 if value > 4 else value + 1
    if "." in token:
        return "{:,.1f}".format(changed) if "," in token else "{:.1f}".format(changed)
    return "{:,.0f}".format(changed) if "," in token else "{:.0f}".format(changed)


def derived(m):
    """The figures a reader of the JSON wants without opening the page."""
    out = {}
    for tier in ("750k", "1M"):
        reps = [r["ru_maxrss_kb"] for r in rlib_reps(m, tier)]
        delta_kb, low, pct = spread(reps, tier)
        out[tier] = {
            "reps_kb": sorted(reps),
            "spread_kb": delta_kb,
            "spread_over_kb": low,
            "spread_pct": round(pct, 4),
            "time_passes_kb": m["arms"][(tier, "time_passes", 1)]["ru_maxrss_kb"],
            "time_passes_vs_rep1_pct": round(delta(
                m["arms"][(tier, "time_passes", 1)]["ru_maxrss_kb"], reps[0], tier), 4),
        }
    bound, worst = agreement_bound(list(m["arms"].values()), "the sampler bound")
    out["sampler_worst_pct"] = round(bound, 4)
    out["sampler_worst_row"] = "%s/%s" % (tier_of(worst, "row"), worst["arm"])
    return out


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--readme", default=DEFAULT_README)
    parser.add_argument("--root", default=DEFAULT_EXPERIMENT)
    parser.add_argument("--ledger", default=DEFAULT_LEDGER,
                        help="docs/claim-ledger.md, whose BS-3/BS-5 rows quote this page")
    parser.add_argument("--mutate", action="store_true")
    parser.add_argument("--write", action="store_true")
    parser.add_argument("--text", action="store_true")
    parser.add_argument("--json", action="store_true",
                        help="one JSON object (the default; `--text` is for humans)")
    args = parser.parse_args(argv)

    def emit(payload, text):
        if args.text:
            print(text)
        else:
            print(json.dumps(payload, indent=2))

    try:
        m = measure(args.root)
    except NoSubject as exc:
        emit({"ok": False, "error": str(exc)}, "FAIL: %s" % exc)
        return 2
    try:
        readme = read_text(args.readme, os.path.relpath(args.readme, ROOT))
        ledger_text = read_text(args.ledger, os.path.relpath(args.ledger, ROOT))
    except NoSubject as exc:
        emit({"ok": False, "error": str(exc)}, "FAIL: %s" % exc)
        return 2

    if args.write:
        try:
            text = write_blocks(readme, m)
        except NoSubject as exc:
            emit({"ok": False, "error": str(exc)}, "FAIL: %s" % exc)
            return 2
        with open(args.readme, "w", encoding="utf-8") as handle:
            handle.write(text)
        problems = check(text, m, ledger_text)
        emit({"ok": not problems, "written": list(SECTIONS), "problems": problems},
             "wrote %d blocks%s" % (len(SECTIONS),
                                   "" if not problems else "\n" + "\n".join(problems)))
        return 0 if not problems else 2

    problems = self_test() + check(readme, m, ledger_text)
    caught, missed = [], []
    if args.mutate:
        caught, missed = mutations(readme, m, ledger_text)
        if not caught:
            problems.append("the mutation test caught no number, so it tested nothing")
        if missed:
            problems.append("%d published number(s) survive a mutation: %s"
                            % (len(missed), ", ".join(missed[:10])))
    ok = not problems
    payload = {"ok": ok, "problems": problems, "self_check": self_test(),
               "derived": derived(m)}
    if args.mutate:
        payload["mutations"] = {"caught": len(caught), "missed": missed}
    emit(payload, ("ok: the page re-derives from the logs"
                   + (", %d mutations caught" % len(caught) if args.mutate else "")
                   + "\n" + json.dumps(payload["derived"], indent=2))
         if ok else "FAIL\n" + "\n".join(problems))
    return 0 if ok else 2


if __name__ == "__main__":
    sys.exit(main())
