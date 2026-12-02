"""What to measure. A case is data: a program plus how many times to run it.

Kinds:
  cmd     run argv, polling the process tree for RSS (rustc, cargo, tools)
  shell   run a bash -c string
  profile warm-sample a binary in-process: compile once, then time the program
  probe   a measurement that writes its own numbers (compiler phases, sizes)
"""

import itertools
import os
import shlex

DEFAULTS = {"reps": 5, "warmup": 0, "timeout_s": 300, "kind": "cmd", "group": None}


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
        self.monitor_tree = bool(c.get("monitor_tree", c["kind"] == "cmd"))
        self.capture = int(c.get("capture", 0))
        self.binaries = c.get("binaries") or []
        self.tree = c.get("tree")  # directory whose total bytes is out_bytes
        self.note = c.get("note", "")
        # Paired comparison needs both sides interleaved in one run. Cases that
        # declare a comparison get shuffled together so drift hits both equally.
        self.compare_with = c.get("compare_with") or []
        self.fingerprint = _fingerprint(*self.run_cmd, *self.profile if self.profile else (),
                                        self.cwd, self.env)

    @property
    def programs(self) -> list[str]:
        return list(dict.fromkeys([c[0] for c in ([self.run_cmd] + self.pre)]))

    def validate(self) -> list[str]:
        problems = []
        if self.kind == "profile" and not self.profile:
            problems.append(f"{self.id}: kind=profile needs a profile binary")
        if self.kind == "shell" and self.run_cmd[0] != "bash":
            problems.append(f"{self.id}: kind=shell must run bash -c")
        return problems

    def describe(self) -> dict:
        return {"id": self.id, "group": self.group, "variant": self.variant,
                "run": self.run_cmd, "reps": self.reps, "warmup": self.warmup,
                "kind": self.kind, "timeout_s": self.timeout_s,
                "compare_with": self.compare_with}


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