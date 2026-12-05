"""Plan = named set of cases + execution order. Data, not code paths.

A JSON plan file has:

    {"name": "x", "order": "interleaved", "defaults": {"reps": 5},
     "toolchain": "stable",
     "variables": {"LEVEL": ["0", "3"]},
     "cases": [{"group": "hello", "variant": "opt$LEVEL",
                "run": ["rustc", "-C", "opt-level=$LEVEL", ...]}]}

`toolchain` is "stable" by default: rustc on the stable channel, run with
RUSTC_BOOTSTRAP=1 so -Z measurements work without a nightly install. Set
"nightly" to run every rustup-managed program on the nightly toolchain.

Built-ins below are the same shape, generated from the repo benches.
"""

import copy
import os
import shutil

from . import fixture, util
from .cases import expand_matrix, load_cases, schedule, with_toolchain


class Plan:
    def __init__(self, data: dict, root: str, source: str):
        self.data, self.root, self.source = data, root, source
        self.name = data.get("name") or "plan"
        self.slug = data.get("slug") or self.name
        self.order = data.get("order", "interleaved")
        self.toolchain = data.get("toolchain") or "stable"
        if self.toolchain not in ("stable", "nightly"):
            raise SystemExit(f"busty: plan toolchain must be stable or nightly, "
                             f"got {self.toolchain!r}")
        self.notes = data.get("notes", "")
        self.defaults = {"reps": 5, "warmup": 0, "timeout_s": 300, **(data.get("defaults") or {})}
        self.raw_cases = [{**self.defaults, **raw} for raw in data.get("cases", [])]
        self.cases = []

    def build(self) -> "Plan":
        self.cases = load_cases(self.raw_cases)
        for case in self.cases:
            case.run_cmd = with_toolchain(case.run_cmd, self.toolchain)
            case.pre = [with_toolchain(cmd, self.toolchain) for cmd in case.pre]
            if case.profile:
                case.profile = with_toolchain(case.profile, self.toolchain)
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
                "order": self.order, "toolchain": self.toolchain, "notes": self.notes,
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
    """Probes that write their own numbers. The default toolchain is stable with
    RUSTC_BOOTSTRAP=1, so -Z data arrives without a nightly install; a missing
    summarize makes the self-profile case fail loudly, not silently."""
    mid = _bench("mid", root) + "/src/lib.rs"
    return {"name": "numbers", "slug": "numbers", "order": "sequential",
            "toolchain": "stable",
            "notes": "Probes that write their own numbers: phases, sizes, toolchain.",
            "defaults": {"kind": "probe", "reps": 1, "timeout_s": 300},
            "cases": [
                {"group": "numbers", "variant": "time_passes", "run": ["rustc",
                 "--edition", "2024", "--crate-name", "rustc_mid", "--crate-type", "lib",
                 mid, "-o", "/tmp/busty-out/phases.rlib", "-Z", "time-passes",
                 "-Z", "time-passes-format=json"], "expect_stderr": '"pass":"total"'},
                {"group": "numbers", "variant": "type_sizes", "run": ["rustc",
                 "--edition", "2024", "--crate-type", "lib", mid, "-o",
                 "/tmp/busty-out/ts.rlib", "-Z", "print-type-sizes"]},
                # -Zmeta-stats prints one `meta-stats <section> <bytes>` line per
                # section on stable 1.96 under RUSTC_BOOTSTRAP=1; the assertion is
                # the real first line, so a silent table is a visible failure.
                {"group": "numbers", "variant": "meta_stats", "run": ["rustc",
                 "--edition", "2024", "--crate-name", "rustc_mid", "--crate-type", "lib",
                 mid, "--emit=metadata", "-o", "/tmp/busty-out/ms.rmeta",
                 "-Z", "meta-stats"], "expect_stderr": "meta-stats Section",
                 "out_dir": "/tmp/busty-out", "binaries": ["/tmp/busty-out/ms.rmeta"]},
                {"group": "numbers", "variant": "self_profile", "run": ["rustc",
                 "--edition", "2024", "--crate-name", "rustc_mid", "--crate-type", "lib",
                 mid, "-o", "/tmp/busty-out/sp.rlib",
                 "-Z", "self-profile=/tmp/busty-out/self-profile",
                 "-Z", "self-profile-events=all"], "timeout_s": 600},
            ]}


def _fixture_tiers(root: str) -> list:
    """The generated tiers this checkout actually holds. A tier named in
    fixtures/tiers.json but never generated is not a case: a probe with no crate
    to compile is not a zero, and the plan does not pretend it ran one."""
    data = util.read_json(os.path.join(root, "fixtures", "tiers.json"), None) or {}
    tiers = []
    for tier in data.get("tiers") or []:
        name = str(tier.get("name") or "")
        lib = os.path.join(root, "bench", "fixture", name, "src", "lib.rs")
        if name and os.path.isfile(lib):
            tiers.append((name, lib))
    return tiers


def meta(root: str) -> dict:
    """The metadata image, priced: `.rmeta` bytes and the per-section table.

    Nothing here is a wall claim. The numbers this plan records are the byte
    counts a change to the metadata index is checked against: the file size, the
    `mir` share that bodies-out can move, and the index share that a lazy
    per-item decode leaves resident. `-Zprint-codegen-stats-json` does not exist
    on stable 1.96, so no codegen-side split is recorded here; that limitation is
    in the plan notes, not hidden behind a passing case.
    """
    hello = _bench("hello", root) + "/main.rs"
    mid = _bench("mid", root) + "/src/lib.rs"
    out = "/tmp/busty-out/meta"
    crates = [
        # A bin crate's metadata is empty, so hello is compiled as a lib here.
        ("hello", hello, "busty_hello_lib"),
        ("mid", mid, "rustc_mid"),
    ] + [(tier, lib, "fixture_" + tier.replace("-", "_")) for tier, lib in _fixture_tiers(root)]
    cases = []
    for group, src, name in crates:
        d = f"{out}/{group}"
        cases.append({
            "group": group, "variant": "meta_stats",
            # metadata,link is what cargo asks for: a metadata-only build writes a
            # smaller image (175,631 B on mid against 365,458 B linked), and the
            # linked one is what a dependent actually reads. debuginfo=0/2 changes
            # neither, so it is not a variable here.
            "run": ["rustc", "--edition", "2024", "--crate-type", "lib",
                    "--crate-name", name, src, "--emit=metadata,link",
                    "--out-dir", d, "-Z", "meta-stats"],
            "out_dir": d, "binaries": [f"{d}/lib{name}.rmeta"],
            "expect_stderr": "meta-stats Section",
        })
    return {"name": "meta", "slug": "meta", "order": "sequential",
            "toolchain": "stable",
            "notes": ("Metadata bytes, not wall: .rmeta size and the -Zmeta-stats section "
                      "table per crate and per generated tier, from a metadata,link build "
                      "so the image is the one a dependent reads. Gates on bytes present "
                      "and non-zero; never on ms. -Zprint-codegen-stats-json is absent on "
                      "stable 1.96, so no codegen-side split is recorded."),
            "defaults": {"kind": "probe", "reps": 1, "warmup": 0, "timeout_s": 300},
            "cases": cases}


def costs(root: str) -> dict:
    "What a change costs besides time: peak memory, artifact bytes, cache, probes."
    hello = _bench("hello", root) + "/main.rs"
    mid = _bench("mid", root) + "/src/lib.rs"
    out = "/tmp/busty-out/costs"
    cases = []

    hello_flags = [
        ("default", [], "hello.bin"),
        ("cgu1", ["-C", "codegen-units=1"], "hello.bin"),
        ("cgu16", ["-C", "codegen-units=16"], "hello.bin"),
        ("threads1", ["-Z", "threads=1"], "hello.bin"),
        ("threads2", ["-Z", "threads=2"], "hello.bin"),
        ("threads4", ["-Z", "threads=4"], "hello.bin"),
        # A bin crate's -Zmeta-stats metadata is empty; a lib crate's is not.
        ("metadata", ["--crate-type", "lib", "--emit=metadata"], "hello.rmeta"),
        ("obj", ["--emit=obj"], "hello.o"),
    ]
    for name, extra, artifact in hello_flags:
        d = f"{out}/hello-{name}"
        cases.append({
            "group": "hello", "variant": name,
            "run": ["rustc", "--edition", "2024", hello, "-o", f"{d}/{artifact}"] + extra,
            "out_dir": d, "sizes": ["*.bin", "*.o", "*.rmeta"],
            "reps": 7, "warmup": 1, "timeout_s": 120,
        })
    d = f"{out}/hello-incremental"
    cases.append({
        "group": "hello", "variant": "incremental",
        "run": ["rustc", "--edition", "2024", hello, "-o", f"{d}/hello.bin"],
        "incremental": f"{d}/cache", "out_dir": d, "sizes": ["*.bin"],
        "reps": 7, "warmup": 1, "timeout_s": 120,
        "note": "one incremental cache across the reps: the dev-loop floor",
    })

    mid_flags = [
        ("default", []),
        ("opt0", ["-C", "opt-level=0"]),
        ("opt3", ["-C", "opt-level=3"]),
        ("debug2", ["-C", "debuginfo=2"]),
        ("lto_thin", ["-C", "lto=thin"]),
        ("cgu1", ["-C", "codegen-units=1"]),
        ("cgu16", ["-C", "codegen-units=16"]),
    ]
    for name, extra in mid_flags:
        d = f"{out}/mid-{name}"
        cases.append({
            "group": "mid", "variant": name,
            "run": ["rustc", "--edition", "2024", "--crate-name", "cost_mid",
                    "--crate-type", "lib", mid, "-o", f"{d}/mid.rlib"] + extra,
            "out_dir": d, "sizes": ["*.rlib", "*.rmeta"],
            "reps": 3, "warmup": 1, "timeout_s": 300,
        })

    probes = [
        # A bin crate's metadata is empty, so this one compiles hello as a lib.
        ("time_passes", "probe.bin", ["-Z", "time-passes", "-Z", "time-passes-format=json"],
         '"pass":"total"'),
        ("input_stats", "probe.bin", ["-Z", "input-stats"], "ast-stats"),
        ("metadata", "probe.rmeta",
         ["--crate-type", "lib", "--emit=metadata"], None),
    ]
    for name, artifact, extra, expect in probes:
        d = f"{out}/probe-{name}"
        case = {"group": "probe", "variant": name, "kind": "probe", "reps": 1,
                "timeout_s": 300,
                "run": ["rustc", "--edition", "2024", hello, "-o", f"{d}/{artifact}"] + extra,
                "out_dir": d, "sizes": [f"*{os.path.splitext(artifact)[1]}"]}
        if expect:
            case["expect_stderr"] = expect
        cases.append(case)

    return {"name": "costs", "slug": "costs", "order": "interleaved",
            "toolchain": "stable",
            "notes": "Peak PSS, ru_maxrss, artifact bytes, incremental cache, probes.",
            "defaults": {"reps": 3, "warmup": 1, "timeout_s": 300},
            "cases": cases}


def costs_10x(root: str) -> dict:
    """Peak RSS and PSS plus artifact bytes on a crate whose working set dominates
    rustc's own process floor. The crate is generated, never committed:
    `scripts/memory_tiers.py` (or `scripts/gen_fixture.py --tier <name>`) writes
    `bench/fixture/<tier>/src/lib.rs` first, and this plan only compiles it.

    Two variants per tier: `rlib` runs the whole pipeline, `metadata` stops after
    metadata encode, so the front half and the backend are separable. The floor
    case is `rustc --version`: its `maxrss_kb` is the process floor every tier's
    slope is measured against. Wall is recorded and never gated -- a busy host
    cannot claim it, and peak RSS and byte counts survive one.

    One pool is measured on the 100k tier at one, two and four codegen workers
    (CGU 16), with `/bin/true` through the same fork+wait4 path as the
    instrument's floor: `harness/core/pool.py` turns those three peaks into `K`
    and `n* = W(1+K)`. The 500k `time_passes` case keeps its 10 ms RSS series,
    so the GAP's peak is placed in the pass that held it.
    """
    defs = fixture.definitions(root)
    out = "/tmp/busty-fixture"
    edition = defs.get("edition", "2024")
    cases = [{"group": "floor", "variant": "rustc_version", "run": ["rustc", "--version"],
              "reps": 7, "warmup": 0, "timeout_s": 60,
              "note": "the fixed process floor the tiers have to outweigh"}]
    for entry in defs["tiers"]:
        name, lines = entry["name"], int(entry["lines"])
        src = fixture.dest(root, name) + "/src/lib.rs"
        for variant, extra, artifact, glob in (
            ("rlib", [], f"fixture-{name}.rlib", "*.rlib"),
            ("metadata", ["--emit", "metadata"], f"fixture-{name}.rmeta", "*.rmeta"),
            # The pass table and the sampled peak have to come from one build: a
            # peak from one rep minus a boundary from another is partly rep-to-rep
            # noise, which is the defect M2 found. This variant is the case the
            # GAP is measured on, so its stderr is captured whole: a 210 KB table
            # behind a 200 KB capture loses the row the peak is in.
            # The whole pipeline, not `--emit metadata`: the gap M2 measured is in
            # the rlib build, where codegen and the linker run, and a metadata-only
            # table stops before either of them. Same command as `rlib` plus the
            # table, so the accounting and the peak describe one process.
            ("time_passes",
             ["-Z", "time-passes", "-Z", "time-passes-format=json"],
             f"fixture-{name}.tp.rlib", "*.rlib"),
        ):
            d = f"{out}/{name}/{variant}"
            case = {
                "group": name, "variant": variant,
                "run": ["rustc", "--edition", edition, "--crate-name", f"fixture_{name}",
                        "--crate-type", "lib", src, "-o", f"{d}/{artifact}"] + extra,
                "out_dir": d, "sizes": [glob],
                "reps": 3, "warmup": 1, "timeout_s": 1800,
                "note": f"{lines} generated lines",
            }
            if variant == "time_passes":
                case["kind"] = "probe"
                case["capture"] = 4_000_000
                case["expect_stderr"] = '"pass":"total"'
                # Every `time_passes` probe keeps its whole table as a file per
                # rep (`cases.py` defaults `stderr_keep` on for the variant), so
                # the 100k table is whole too and no run's answer depends on where
                # the capture happened to cut. It is set again here because this
                # is the tier that burned it: 4 MB is a head capture, and the
                # `codegen_crate` row is emitted when its pass ends, past the cut.
                case["stderr_keep"] = True
                case["note"] += "; the whole pass table is kept as a file per rep"
                if name == "500k":
                    # The 500k peak is mid-pass and above every row, so the peak
                    # has to be read against the pass it happened in. The series
                    # places it; the same rep's table is what names it, which is
                    # why both are kept per rep and only ever paired within one.
                    case["rss_keep"] = 1_000_000
                    case["note"] += ("; the 10 ms whole-tree RSS series is kept per "
                                     "rep, and the peak is paired with its own table")
            cases.append(case)
    # The default shape is 16 codegen units and four workers, so whether feeding
    # a backend one item at a time pays is decided by one pool's per-worker cost
    # against a single unit's MIR share. Three peaks give it: one, two and four
    # codegen workers on the 100k tier at the default opt level, the same shape
    # `100k/time_passes` starts codegen from. `/bin/true` runs through the same
    # fork+wait4 path in the same run: that is the instrument's floor, and a peak
    # near it is the instrument rather than the arm.
    tier_100k = next((t for t in defs["tiers"] if t["name"] == "100k"), None)
    if tier_100k:
        name, lines = tier_100k["name"], int(tier_100k["lines"])
        src = fixture.dest(root, name) + "/src/lib.rs"
        for w in (1, 2, 4):
            d = f"{out}/{name}/pool-w{w}"
            cases.append({
                "group": name, "variant": f"pool-w{w}",
                "run": ["rustc", "--edition", edition, "--crate-name", f"fixture_{name}",
                        "--crate-type", "lib", src, "-o", f"{d}/fixture-{name}.rlib",
                        "-C", "codegen-units=16", "-Z", f"threads={w}"],
                "out_dir": d, "sizes": ["*.rlib"],
                "reps": 3, "warmup": 1, "timeout_s": 1800,
                "note": f"{lines} generated lines, one pool at {w} codegen worker(s), CGU 16",
            })
        d = f"{out}/{name}/pool-floor"
        cases.append({
            "group": name, "variant": "pool-floor", "run": ["/bin/true"],
            "out_dir": d, "reps": 7, "warmup": 0, "timeout_s": 60,
            "note": "the instrument floor: /bin/true through the same fork+wait4 path",
        })
    first = defs["tiers"][0]["name"]
    d = f"{out}/{first}/incremental"
    cases.append({
        "group": first, "variant": "incremental",
        "run": ["rustc", "--edition", edition, "--crate-name", f"fixture_{first}",
                "--crate-type", "lib", fixture.dest(root, first) + "/src/lib.rs",
                "-o", f"{d}/fixture-{first}.rlib"],
        "incremental": f"{d}/cache", "out_dir": d, "sizes": ["*.rlib"],
        # `costs` measures its incremental case the same way: the warmup creates the
        # cache once and every measured rep is a warm increment, so the dep-graph
        # floor is neither a cold build nor a cold/warm blend. No `pre`: that runs
        # before every measured rep and would make all of them cold.
        "reps": 7, "warmup": 1, "timeout_s": 1800,
        "note": "one incremental cache across the reps: the dep-graph floor",
    })
    return {"name": "costs-10x", "slug": "costs10x", "order": "interleaved",
            "toolchain": "stable",
            "notes": "Peak RSS and PSS plus artifact bytes on a generated crate, "
                     "one pool at 1/2/4 codegen workers on the 100k tier, and the "
                     "500k whole-tree RSS series; generate the tiers with "
                     "scripts/memory_tiers.py first.",
            "defaults": {"reps": 3, "warmup": 1, "timeout_s": 1800},
            "cases": cases}


def codegen(root: str) -> dict:
    """Where the peak sits inside codegen, and whether it moves with codegen units.

    Two questions, two case groups. The `mid`, `hello`, `tier10k` and `tier100k`
    cases are `-Ztime-passes` probes: per-pass wall and `rss_start`/`rss_end`, so
    the peak can be placed at a pass boundary inside `codegen_crate` instead of
    read off the `total` row, which is not a peak. The `cgu` cases compile a wide
    crate at `-Ccodegen-units=$CGU` at both opt levels with `-Csave-temps=y`, so
    `sizes` counts the CGU objects and their bitcode: a CGU sweep whose object
    count does not move is not a sweep, and the driver refuses it.

    The sweep crate is not the fixture tier. The fixture's leaf functions are
    `#[inline]`, and at `-Copt-level=3` the partitioner merges inlined leaves back
    into one CGU, so every cap measures one object and the sweep prices a cap it
    never applied -- the 10k tier does exactly that (1 object at 16 caps, both
    opt levels). `scripts/codegen_peak.py` writes a `#[inline(never)]` wide crate
    that keeps 1/16/64/256 objects at both opt levels, and the driver's gate says
    so when it does not.

    The tiers are generated, never committed: `scripts/codegen_peak.py` writes
    `bench/fixture/<tier>/src/lib.rs` from `fixtures/tiers.json` first.
    """
    defs = fixture.definitions(root)
    out = "/tmp/busty-codegen"
    edition = defs.get("edition", "2024")
    cases = [{"group": "floor", "variant": "rustc_version", "run": ["rustc", "--version"],
              "reps": 7, "warmup": 0, "timeout_s": 60,
              "note": "the fixed process floor every peak here is measured against"}]
    sources = {
        "mid": _bench("mid", root) + "/src/lib.rs",
        "hello": _bench("hello", root) + "/main.rs",
        "tier10k": fixture.dest(root, defs["tiers"][0]["name"]) + "/src/lib.rs",
        "tier100k": fixture.dest(root, defs["tiers"][1]["name"]) + "/src/lib.rs",
    }
    for group, src in sources.items():
        for opt in ("0", "3"):
            crate_type = ["--crate-type", "lib"] if group != "hello" else []
            d = f"{out}/{group}-opt{opt}"
            cases.append({
                "group": group, "variant": f"time_passes-opt{opt}", "kind": "probe",
                "run": ["rustc", "--edition", edition, "--crate-name", f"codegen_{group}",
                        *crate_type, src, "--out-dir", d, "-C", f"opt-level={opt}",
                        "-Ztime-passes", "-Ztime-passes-format=json"],
                # hello links a binary, the rest write an rlib: the byte record has
                # to name what the case actually emits or it is a zero, not a size.
                "out_dir": d, "sizes": ["codegen_hello"] if group == "hello" else ["*.rlib"],
                "reps": 1, "warmup": 0, "timeout_s": 1800,
                # 2 MB: the 100k tier prints ~2,300 `time: {...}` rows (one drop_ast
                # per module), so the codegen rows are in the middle and a 200 KB
                # head+tail capture cuts them out. The assertion names `total`, the
                # row rustc prints last, so it reads what the capture cannot lose.
                "capture": 2_000_000,
                "expect_stderr": '"pass":"total"',
                "note": "per-pass boundaries: where inside codegen the peak sits",
            })
    wide = f"{out}/wide/src/lib.rs"
    for cgu in ("1", "16", "64", "256"):
        for opt in ("0", "3"):
            d = f"{out}/cgu{cgu}-opt{opt}"
            cases.append({
                "group": f"cgu{cgu}", "variant": f"time_passes-opt{opt}", "kind": "probe",
                "run": ["rustc", "--edition", edition, "--crate-name", "codegen_wide",
                        "--crate-type", "lib", wide, "--out-dir", d,
                        "-C", f"opt-level={opt}", "-C", f"codegen-units={cgu}",
                        "-Csave-temps=y", "-Ztime-passes", "-Ztime-passes-format=json"],
                # `*.rcgu.o` is the CGU count on disk and `*.rcgu.bc` the bitcode it
                # took; both are exact bytes, so the curve is a byte fact, not a timer.
                "out_dir": d, "sizes": ["*.rcgu.o", "*.rcgu.bc"],
                "reps": 2, "warmup": 0, "timeout_s": 1800,
                "capture": 2_000_000,
                "expect_stderr": '"pass":"total"',
                "note": "does the peak move when codegen units are capped",
            })
    return {"name": "codegen", "slug": "codegen", "order": "interleaved",
            "toolchain": "stable",
            "notes": "Codegen peak by pass boundary and by codegen-unit count on a "
                     "generated `#[inline(never)]` wide crate; generate both with "
                     "scripts/codegen_peak.py first.",
            "defaults": {"reps": 1, "warmup": 0, "timeout_s": 1800},
            "cases": cases}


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


def codegen_split(root: str, rungs=None) -> dict:
    """What the ~2.4 GB inside `codegen_crate` is made of, at a tier rung.

    One case per (tier, arm). An arm compiles the generated tier with the whole
    `-Ztime-passes` table kept and every `time:` row stamped as it lands, while a
    10 ms sampler reads the whole process tree. The probe pairs the two: each
    codegen row becomes a window `[end - duration, end]`, and the series says what
    the tree held inside it. That is the only shape that can attribute a peak to a
    sub-phase instead of to a gap between two boundary readings.

    The arms price the levers the 2.4 GB could answer to:

    - `cgu1-t1`, `cgu16-t1`, `cgu64-t4`, `cgu256-t4`: whether the peak is one
      codegen unit's build or N summed. At a fixed tier, a peak that does not move
      across 1/16/64/256 units is the crate's IR held whole, not the split.
    - `cgu16-t1` against `cgu16-t4`: the per-worker cost, `(P4 - P1) / 3`, which is
      the number a codegen pool is priced by. At 21k lines M2 measured 18-20 MB per
      worker; whether that is flat or scales with the crate is what decides whether
      a pool is a memory lever at 1M at all.
    - `cgu16-t4-bc`: the same build with `-Csave-temps=y`, so `sizes` counts the
      bitcode LLVM was asked to emit: the measured payload floor under the IR the
      phase holds, which bounds how much of the increment is rustc's rather than
      LLVM's.
    - `cgu16-t4-opt3`: the optimizer's share, as the difference in the
      `LLVM_passes` window between the two opt levels.

    Every arm is `-Copt-level=0` unless its variant says otherwise, so a row's
    opt level is readable off its id. The tier crate is generated, never committed:
    `scripts/codegen_split.py` writes it from `fixtures/tiers.json` first.
    """
    defs = fixture.definitions(root)
    edition = defs.get("edition", "2024")
    # `rungs` lets a driver expand a rung the fixture does not name (250k, or a
    # line count): the crate is generated either way, and a plan that could only
    # compile the named tiers could not price the rung between them.
    rungs = ([{"name": r["name"], "lines": int(r["lines"])} for r in rungs]
             if rungs else defs["tiers"])
    # (variant, codegen units, workers, opt level, save-temps, reps, why this
    # many). The two arms the per-worker cost is a difference of carry 3 reps: the
    # spread between identical builds is tens of MB, so one rep each would price a
    # derivative below its own noise -- the defect M6 recorded on this exact number.
    arms = (
        ("cgu16-t1", "16", "1", "0", False, 3, "the single-worker peak, one rep is noise"),
        ("cgu16-t4", "16", "4", "0", False, 3, "the default shape, one rep is noise"),
        ("cgu1-t1", "1", "1", "0", False, 3, "one module holding the whole crate"),
        ("cgu64-t4", "64", "4", "0", False, 2, "does the split move the peak"),
        ("cgu256-t4", "256", "4", "0", False, 2, "does the split move the peak"),
        ("cgu16-t4-bc", "16", "4", "0", True, 1, "the bitcode payload floor"),
        ("cgu16-t4-opt3", "16", "4", "3", False, 2, "the optimizer's share"),
    )
    out = "/tmp/busty-codegen-split"
    cases = []
    for tier in rungs:
        name = tier["name"]
        src = fixture.dest(root, name) + "/src/lib.rs"
        for variant, cgu, threads, opt, save, reps, why in arms:
            d = f"{out}/{name}/{variant}"
            cases.append({
                "group": name, "variant": variant, "kind": "probe",
                "probe": "codegen_split",
                "run": ["rustc", "--edition", edition, "--crate-name", f"split_{name}",
                        "--crate-type", "lib", src, "--out-dir", d,
                        "-C", f"opt-level={opt}", "-C", f"codegen-units={cgu}",
                        "-Z", f"threads={threads}",
                        *(["-Csave-temps=y"] if save else []),
                        "-Ztime-passes", "-Ztime-passes-format=json"],
                "out_dir": d, "sizes": ["*.rcgu.bc"] if save else ["*.rlib"],
                # The whole series, not the peak: a phase window without the
                # samples inside it is the boundary reading this exists to replace.
                "rss_keep": 200_000, "stamp_rows": True,
                "reps": reps, "warmup": 0, "timeout_s": 2400, "capture": 2000,
                "note": f"{tier['lines']} generated lines, CGU {cgu}, {threads} "
                        f"worker(s), opt {opt}: {why}",
            })
        # The query table, where the toolchain ships measureme's `summarize`: the
        # rows that name `codegen_crate` and the queries inside it. It is skipped
        # without the binary, and the report says so, because a case that records
        # nothing and calls it success is how a silent no-op hides.
        if shutil.which("summarize") and int(tier["lines"]) <= 500000:
            profile_dir = f"{out}/{name}/self-profile"
            cases.append({
                "group": name, "variant": "self-profile", "kind": "probe",
                "run": ["rustc", "--edition", edition, "--crate-name", f"split_{name}",
                        "--crate-type", "lib", src, "--out-dir", profile_dir,
                        "-C", "opt-level=0", "-C", "codegen-units=16", "-Z", "threads=4",
                        "-Z", f"self-profile={profile_dir}/prof",
                        "-Z", "self-profile-events=all"],
                "out_dir": profile_dir, "sizes": ["*.rlib"], "summarize": ["summarize"],
                "reps": 1, "warmup": 0, "timeout_s": 2400,
                "note": f"{tier['lines']} generated lines, the query table's codegen rows",
            })
        # The instrument's floor, through the same fork+wait4+sampler path: a peak
        # near it is the instrument, not the arm.
        cases.append({"group": name, "variant": "floor", "run": ["/bin/true"],
                      "reps": 3, "warmup": 0, "timeout_s": 60,
                      "note": "instrument floor on this host, same run"})
    return {"name": "codegen-split", "slug": "codegen-split", "order": "interleaved",
            "toolchain": "stable",
            "notes": "The codegen phase decomposed by pass window and worker count; "
                     "generate the tiers with scripts/codegen_split.py first.",
            "defaults": {"reps": 1, "warmup": 0, "timeout_s": 2400},
            "cases": cases}


BUILTINS = {"generated": generated, "bench": bench, "compile": compile, "meta": meta,
            "runtime": runtime, "cargo": cargo, "tools": tools, "numbers": numbers,
            "costs": costs, "costs-10x": costs_10x, "codegen": codegen,
            "codegen-split": codegen_split,
            "full": full, "quick": quick}
