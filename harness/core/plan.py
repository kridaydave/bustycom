"""Plan = named set of cases + execution order. Data, not code paths.

A JSON plan file has:

    {"name": "x", "order": "interleaved", "defaults": {"reps": 5},
     "variables": {"LEVEL": ["0", "3"]},
     "cases": [{"group": "hello", "variant": "opt$LEVEL",
                "run": ["rustc", "-C", "opt-level=$LEVEL", ...]}]}

Built-ins below are the same shape, generated from the repo benches.
"""

import copy
import os

from . import util
from .cases import expand_matrix, load_cases, schedule


class Plan:
    def __init__(self, data: dict, root: str, source: str):
        self.data, self.root, self.source = data, root, source
        self.name = data.get("name") or "plan"
        self.slug = data.get("slug") or self.name
        self.order = data.get("order", "interleaved")
        self.notes = data.get("notes", "")
        self.defaults = {"reps": 5, "warmup": 0, "timeout_s": 300, **(data.get("defaults") or {})}
        self.raw_cases = [{**self.defaults, **raw} for raw in data.get("cases", [])]
        self.cases = []

    def build(self) -> "Plan":
        self.cases = load_cases(self.raw_cases)
        problems = [p for c in self.cases for p in c.validate()]
        if problems:
            raise SystemExit("busty: plan problems:\n  " + "\n  ".join(problems))
        return self

    def schedule(self) -> list:
        return schedule(self.cases, self.order)

    def estimate_s(self) -> float:
        """Before anything has run, guess per case; the runner re-estimates from
        observed durations and stops scheduling when the wall budget is gone."""
        total = 0.0
        for case, _ in self.schedule():
            words = " ".join(case.run_cmd)
            if any(word in words for word in ("cargo", "clippy", "rustfmt")):
                total += 6.0
            elif "rustc" in words or case.kind == "profile":
                total += 0.9
            else:
                total += 0.08
        return round(total, 1)

    def to_json(self) -> dict:
        return {"name": self.name, "slug": self.slug, "source": self.source,
                "order": self.order, "notes": self.notes,
                "cases": [c.describe() for c in self.cases],
                "schedule_len": len(self.schedule()),
                "estimate_s": self.estimate_s()}


def load(path_or_name: str, root: str) -> Plan:
    if os.path.isfile(path_or_name):
        data = util.read_json(path_or_name)
        if data is None:
            raise SystemExit(f"busty: {path_or_name} is not valid JSON")
        return Plan(_expand(data), root, os.path.abspath(path_or_name)).build()
    builder = BUILTINS.get(path_or_name)
    if not builder:
        raise SystemExit(f"busty: unknown plan {path_or_name!r}; have: "
                         + ", ".join(sorted(BUILTINS)))
    data = builder(root)
    return Plan(_expand(data), root, f"builtin:{path_or_name}").build()


def _expand(data: dict) -> dict:
    """Apply 'variables' as a cartesian product over cases, then $VAR substitution."""
    variables = data.get("variables") or {}
    out = copy.deepcopy(data)
    out.pop("variables", None)
    cases = []
    for raw in out.get("cases", []):
        for combo in expand_matrix(variables):
            cases.append(_subst(raw, combo))
    out["cases"] = cases
    return out


def _subst(value, bindings: dict):
    if isinstance(value, str):
        for k, v in bindings.items():
            value = value.replace("$" + k, str(v))
        return value
    if isinstance(value, list):
        return [_subst(v, bindings) for v in value]
    if isinstance(value, dict):
        return {k: _subst(v, bindings) for k, v in value.items()}
    return value


# --- built-in plans -------------------------------------------------------


def _bench(name: str, root: str) -> str:
    return os.path.join(root, "bench", name)


def generated(root: str) -> dict:
    return {"name": "generated", "slug": "gen", "order": "interleaved",
            "notes": "Tool startup numbers: one command, many reps.",
            "defaults": {"reps": 15, "warmup": 2},
            "cases": [
                {"group": "tool_startup", "variant": "rustc", "run": ["rustc", "--version"]},
                {"group": "tool_startup", "variant": "cargo", "run": ["cargo", "--version"]},
                {"group": "tool_startup", "variant": "rustdoc", "run": ["rustdoc", "--version"]},
                {"group": "tool_startup", "variant": "true", "run": ["/bin/true"]},
                {"group": "tool_startup", "variant": "bash", "run": ["bash", "-c", "exit 0"]},
            ]}


def tools(root: str) -> dict:
    "The tools an agent reaches for. A missing tool is a failed case, and that is the point."
    return {"name": "tools", "slug": "tools", "order": "interleaved",
            "notes": "cargo subcommands and sibling tools; missing tools fail loudly.",
            "defaults": {"reps": 3, "warmup": 0, "timeout_s": 900},
            "cases": [
                {"group": "tool", "variant": "clippy", "run": ["cargo", "clippy", "--version"]},
                {"group": "tool", "variant": "rustfmt", "run": ["rustfmt", "--version"]},
                {"group": "tool", "variant": "rustdoc", "run": ["rustdoc", "--version"]},
                {"group": "cargo", "variant": "doc", "run": ["cargo", "doc", "--no-deps", "--jobs", "4"],
                 "cwd": _bench("app", root), "pre": [["rm", "-rf", "/tmp/busty-targets/doc"]],
                 "env": {"CARGO_TARGET_DIR": "/tmp/busty-targets/doc"}, "reps": 2},
            ]}


def bench(root: str) -> dict:
    return {"name": "bench", "slug": "bench", "order": "interleaved",
            "notes": "Arbitrary command benchmarking; edit cases.",
            "defaults": {"reps": 10, "warmup": 2},
            "cases": [
                {"group": "demo", "variant": "true", "run": ["/bin/true"]},
                {"group": "demo", "variant": "seq", "run": ["bash", "-c", "seq 1 100000 > /dev/null"]},
            ]}


def compile(root: str) -> dict:
    "rustc on the repo's inputs, across codegen flags."
    hello = _bench("hello", root) + "/main.rs"
    mid = _bench("mid", root) + "/src/lib.rs"
    out = "/tmp/busty-out"
    flags = [
        ("default", []),
        ("opt3", ["-C", "opt-level=3"]),
        ("optz", ["-C", "opt-level=z"]),
        ("debug2", ["-C", "debuginfo=2"]),
        ("strip", ["-C", "strip=symbols"]),
        ("cgu1", ["-C", "codegen-units=1"]),
        ("lto_thin", ["-C", "opt-level=3", "-C", "lto=thin"]),
        ("native_o3", ["-C", "opt-level=3", "-C", "target-cpu=native"]),
    ]
    cases = [
        {"group": "driver", "variant": "rustc_version", "run": ["rustc", "--version"], "reps": 15},
        {"group": "driver", "variant": "rustc_cfg", "run": ["rustc", "--print", "cfg"], "reps": 10},
    ]
    for name, extra in flags:
        cases.append({
            "group": "hello", "variant": name,
            "run": ["rustc", "--edition", "2024", hello, "-o", f"{out}/hello-{name}.bin"] + extra,
            "binaries": [f"{out}/hello-{name}.bin"], "reps": 7, "timeout_s": 180,
        })
    for name, extra in flags:
        cases.append({
            "group": "mid", "variant": name,
            "run": ["rustc", "--edition", "2024", "--crate-name", "rustc_mid",
                    "--crate-type", "lib", mid, "-o", f"{out}/mid-{name}.rlib"] + extra,
            "binaries": [f"{out}/mid-{name}.rlib"], "reps": 3, "timeout_s": 300,
        })
    return {"name": "compile", "slug": "compile", "order": "interleaved",
            "notes": "rustc flag matrix over the repo inputs.",
            "defaults": {"reps": 3, "warmup": 0, "timeout_s": 300},
            "cases": cases}


def runtime(root: str) -> dict:
    cases = []
    for level in ["0", "2", "3"]:
        cases.append({
            "group": "workload", "variant": f"opt{level}", "kind": "profile",
            "profile": ["rustc", "--edition", "2024", _bench("workload", root) + "/main.rs",
                        "-C", f"opt-level={level}", "-o", f"/tmp/busty-out/workload-{level}"],
            "run": [f"/tmp/busty-out/workload-{level}"], "reps": 5, "warmup": 1,
        })
    return {"name": "runtime", "slug": "runtime", "order": "interleaved",
            "notes": "Generated-code speed: compile the workload, then time it.",
            "defaults": {"reps": 5}, "cases": cases}


def cargo(root: str) -> dict:
    app = _bench("app", root)
    tgt = "/tmp/busty-targets"
    cases = [
        {"group": "cargo_version", "variant": "v", "run": ["cargo", "--version"], "reps": 10},
        {"group": "cargo_check", "variant": "cold", "run": ["cargo", "check", "--jobs", "4"],
         "pre": [["rm", "-rf", f"{tgt}/check"]], "env": {"CARGO_TARGET_DIR": f"{tgt}/check"},
         "cwd": app, "reps": 2, "timeout_s": 900},
        {"group": "cargo_build", "variant": "cold", "run": ["cargo", "build", "--jobs", "4"],
         "pre": [["rm", "-rf", f"{tgt}/build"]], "env": {"CARGO_TARGET_DIR": f"{tgt}/build"},
         "cwd": app, "reps": 2, "timeout_s": 900},
        {"group": "cargo_build", "variant": "release_cold",
         "run": ["cargo", "build", "--release", "--jobs", "4"],
         "pre": [["rm", "-rf", f"{tgt}/release"]], "env": {"CARGO_TARGET_DIR": f"{tgt}/release"},
         "cwd": app, "reps": 2, "timeout_s": 900},
    ]
    return {"name": "cargo", "slug": "cargo", "order": "sequential",
            "notes": "Cold cargo workflows over the dependency-bearing app.",
            "defaults": {"reps": 2, "warmup": 0, "timeout_s": 900},
            "cases": cases}


def numbers(root: str) -> dict:
    mid = _bench("mid", root) + "/src/lib.rs"
    return {"name": "numbers", "slug": "numbers", "order": "sequential",
            "notes": "Probes that write their own numbers: phases, sizes, toolchain.",
            "defaults": {"kind": "probe", "reps": 1, "timeout_s": 300},
            "cases": [
                {"group": "numbers", "variant": "time_passes", "run": ["rustc", "+nightly",
                 "--edition", "2024", "--crate-name", "rustc_mid", "--crate-type", "lib",
                 mid, "-o", "/tmp/busty-out/phases.rlib", "-Z", "time-passes",
                 "-Z", "time-passes-format=json"]},
                {"group": "numbers", "variant": "type_sizes", "run": ["rustc", "+nightly",
                 "--edition", "2024", "--crate-type", "lib", mid, "-o",
                 "/tmp/busty-out/ts.rlib", "-Z", "print-type-sizes"]},
            ]}


def full(root: str) -> dict:
    merged = []
    for builder in (compile, runtime, cargo):
        merged.extend(copy.deepcopy(builder(root)["cases"]))
    return {"name": "full", "slug": "full", "order": "sequential",
            "notes": "Unattended sweep: rustc flags, generated-code runtime, cold cargo.",
            "defaults": {"reps": 3, "warmup": 0, "timeout_s": 600}, "cases": merged}


def quick(root: str) -> dict:
    return {"name": "quick", "slug": "quick", "order": "interleaved",
            "notes": "Smoke plan: seconds, proves the harness path.",
            "defaults": {"reps": 5, "warmup": 1},
            "cases": [
                {"group": "startup", "variant": "rustc", "run": ["rustc", "--version"]},
                {"group": "startup", "variant": "cargo", "run": ["cargo", "--version"]},
                {"group": "startup", "variant": "true", "run": ["/bin/true"]},
            ]}


BUILTINS = {"generated": generated, "bench": bench, "compile": compile,
            "runtime": runtime, "cargo": cargo, "tools": tools, "numbers": numbers,
            "full": full, "quick": quick}
