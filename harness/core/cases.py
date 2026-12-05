"""What to measure. A case is data: a program plus how many times to run it.

Kinds:
  cmd     run argv, polling the process tree for RSS and PSS (rustc, cargo, tools)
  shell   run a bash -c string
  profile warm-sample a binary in-process: compile once, then time the program
  probe   a measurement that writes its own numbers (phases, sizes, self-profile)

Fields beyond the command itself, all optional:
  sizes          globs under the case's output directory whose bytes are recorded
  out_dir        that directory; defaults to the first binary's directory, else cwd
  incremental    a directory kept as `-C incremental=<dir>` across the case's reps
  expect_stderr  a regex or substring the captured stderr must match, or the case fails
  summarize      the measureme `summarize` argv a self_profile probe shells out to
  rss_keep       how many 10 ms whole-tree samples to keep as a series, not just the peak

A plan names its `toolchain`: "stable" (the default, run with RUSTC_BOOTSTRAP=1
so -Z flags work) or "nightly" (rustup's +nightly is spliced into every rust
program). Toolchain-affecting flags a case sets are echoed into its row.
"""

import itertools
import os
import shlex

from .probes import self_profile_dir

DEFAULTS = {"reps": 5, "warmup": 0, "timeout_s": 300, "kind": "cmd", "group": None}

# The flags that change what rustc is asked to do, echoed into every row so two
# baselines are never compared across a different thread count by accident.
TOOLCHAIN_FLAGS = ("codegen-units", "debuginfo", "opt-level", "threads")

# rustup proxies: `cargo +nightly` runs the nightly cargo, `rustdoc +nightly` too.
RUSTUP_PROGRAMS = {"cargo", "rustc", "rustfmt", "rustdoc"}


def _fingerprint(*parts) -> str:
    return "|".join(str(p) for p in parts if p not in (None, ""))


class Case:
    def __init__(self, raw: dict, index: int):
        c = {**DEFAULTS, **raw}
        if not c.get("run"):
            raise SystemExit(f"busty: case #{index + 1} has no run command")
        self.run_cmd = _argv(c["run"])
        self.group = c.get("group") or _slug(" ".join(self.run_cmd))
        self.variant = c.get("variant") or "default"
        self.id = c.get("id") or f"{self.group}/{self.variant}"
        self.pre = [_argv(x) for x in (c.get("pre") or [])]
        self.reps = max(1, int(c["reps"]))
        self.warmup = max(0, int(c["warmup"]))
        self.timeout_s = float(c["timeout_s"])
        self.env = {str(k): str(v) for k, v in (c.get("env") or {}).items()}
        self.cwd = c.get("cwd") or "."
        self.expect = c.get("expect")
        self.kind = "profile" if c.get("profile") else c["kind"]
        self.profile = _argv(c["profile"]) if c.get("profile") else None
        # Probes are rustc too, so their peak matters; a shell case is not measured.
        self.monitor_tree = bool(c.get("monitor_tree", c["kind"] in ("cmd", "probe")))
        self.capture = int(c.get("capture", 0))
        # How many 10 ms whole-tree samples to keep, not just the peak: a peak
        # with no series cannot say which pass held it.
        self.rss_keep = max(0, int(c.get("rss_keep", 0)))
        # Stamp every `time:` row as it arrives, so a pass boundary is a window the
        # 10 ms series can be read against instead of a point between samples.
        self.stamp_rows = bool(c.get("stamp_rows"))
        # A probe's own reader, when the variant name is the arm rather than the
        # measurement: `codegen-split` names its cases by the shape they compile.
        self.probe = c.get("probe")
        # Keep the whole stderr as its own file, not just the captured head and
        # tail. A pass table is a table only when it is whole: the row that names
        # the peak is emitted when its pass ends, so a `capture` that cuts the
        # middle of a tier's table drops exactly the row the probe exists to find.
        # Every `time_passes` probe therefore keeps its table by default, and a
        # plan that really wants the capture alone says `stderr_keep: false`.
        self.stderr_keep = bool(c.get("stderr_keep", self.variant.startswith("time_passes")))
        self.binaries = c.get("binaries") or []
        self.tree = c.get("tree")  # directory whose total bytes is out_bytes
        self.note = c.get("note", "")
        # Paired comparison needs both sides interleaved in one run. Cases that
        # declare a comparison get shuffled together so drift hits both equally.
        self.compare_with = c.get("compare_with") or []
        self.sizes = [str(g) for g in (c.get("sizes") or [])]
        self.out_dir = c.get("out_dir")
        self.incremental = c.get("incremental")
        self.expect_stderr = c.get("expect_stderr")
        self.summarize = _argv(c["summarize"]) if c.get("summarize") else ["summarize"]
        self.fingerprint = _fingerprint(*self.run_cmd, *self.profile if self.profile else (),
                                        self.cwd, self.env, self.incremental, self.sizes)

    @property
    def programs(self) -> list[str]:
        return list(dict.fromkeys([c[0] for c in ([self.run_cmd] + self.pre)]))

    def validate(self) -> list[str]:
        problems = []
        if self.kind == "profile" and not self.profile:
            problems.append(f"{self.id}: kind=profile needs a profile binary")
        if self.kind == "shell" and self.run_cmd[0] != "bash":
            problems.append(f"{self.id}: kind=shell must run bash -c")
        if self.incremental and os.path.basename(self.run_cmd[0]) != "rustc":
            problems.append(f"{self.id}: incremental needs a rustc command to carry -C incremental")
        if self.expect_stderr and self.kind != "probe":
            problems.append(f"{self.id}: expect_stderr is a probe assertion; set kind=probe")
        if self.sizes and not (self.out_dir or self.binaries):
            problems.append(f"{self.id}: sizes needs out_dir (or binaries to derive it from)")
        if self.kind == "probe" and self.variant == "self_profile" \
                and not self_profile_dir(self.run_cmd):
            problems.append(f"{self.id}: the self_profile probe needs -Zself-profile=<dir> "
                            f"in its command")
        return problems

    def out_dir_path(self, root: str) -> str:
        """Where this case's artifacts land: out_dir, else beside the first binary."""
        if self.out_dir:
            return self.out_dir if os.path.isabs(self.out_dir) else os.path.join(root, self.out_dir)
        if self.binaries:
            first = self.binaries[0]
            return os.path.dirname(first if os.path.isabs(first) else os.path.join(root, first))
        return self.cwd if os.path.isabs(self.cwd) else os.path.join(root, self.cwd)

    def describe(self) -> dict:
        out = {"id": self.id, "group": self.group, "variant": self.variant,
               "run": self.run_cmd, "reps": self.reps, "warmup": self.warmup,
               "kind": self.kind, "timeout_s": self.timeout_s,
               "compare_with": self.compare_with,
               "env": toolchain_flags(self.run_cmd)}
        for key in ("sizes", "out_dir", "incremental", "expect_stderr", "rss_keep",
                    "stderr_keep"):
            if getattr(self, key):
                out[key] = getattr(self, key)
        return out


def toolchain_flags(argv) -> dict:
    """-C/-Z flags that change the measurement, as {"opt-level": "3", ...}."""
    flags, i = {}, 0
    while i < len(argv):
        tok = str(argv[i])
        if tok in ("-C", "-Z") and i + 1 < len(argv):
            flag, i = str(argv[i + 1]), i + 2
        elif tok[:2] in ("-C", "-Z") and len(tok) > 2:
            flag, i = tok[2:], i + 1
        else:
            i += 1
            continue
        name, _, value = flag.partition("=")
        if name in TOOLCHAIN_FLAGS and value:
            flags[name] = value
    return {k: flags[k] for k in TOOLCHAIN_FLAGS if k in flags}


def with_toolchain(argv, toolchain: str) -> list:
    """Splice rustup's +nightly into every rust program a plan names."""
    if toolchain != "nightly" or not argv:
        return list(argv)
    if os.path.basename(str(argv[0])) not in RUSTUP_PROGRAMS:
        return list(argv)
    if len(argv) > 1 and str(argv[1]).startswith("+"):
        return list(argv)
    return [argv[0], "+nightly"] + [str(a) for a in argv[1:]]


def _slug(text: str) -> str:
    import re
    return re.sub(r"[^a-z0-9]+", "-", text.lower()).strip("-")[:40] or "cmd"


def _argv(value):
    if isinstance(value, list):
        return [str(v) for v in value]
    if isinstance(value, str):
        return shlex.split(value)
    raise SystemExit(f"busty: commands must be a list or a string, got {type(value).__name__}")


def load_cases(spec) -> list[Case]:
    if isinstance(spec, dict):
        cases = spec.get("cases") or []
    elif isinstance(spec, list):
        cases = spec
    else:
        raise SystemExit("busty: 'cases' must be a list")
    out, seen = [], set()
    for i, raw in enumerate(cases):
        case = Case(raw, i)
        if case.id in seen:
            raise SystemExit(f"busty: duplicate case id {case.id!r}; ids are how results are joined")
        seen.add(case.id)
        out.append(case)
    return out


def schedule(cases: list[Case], order: str = "interleaved") -> list[tuple[Case, int]]:
    """(case, rep) pairs in execution order.

    interleaved: for each rep index, run every case in a group, so warmup,
                 cache state, and drift hit every variant the same way.
    sequential:  finish a case before starting the next (right for cold builds,
                 which cannot share a target directory anyway).
    """
    if order == "sequential":
        return [(c, r) for c in cases for r in range(c.reps)]
    by_group: dict[str, list[Case]] = {}
    for c in cases:
        by_group.setdefault(c.group, []).append(c)
    plan = []
    depth = max((c.reps for c in cases), default=0)
    for rep in range(depth):
        for group in by_group.values():
            for c in group:
                if rep < c.reps:
                    plan.append((c, rep))
    return plan


def expand_matrix(matrix: dict) -> list[dict]:
    """product a variable map into case templates: {"VAR": {...}} or [[...]]."""
    if not matrix:
        return [{}]
    keys = list(matrix)
    return [dict(zip(keys, combo)) for combo in itertools.product(*(matrix[k] for k in keys))]