#!/usr/bin/env python3
"""Peak memory, head to head: `bustc` against `rustc` compiling the same crate.

The bar this repository is built on is 10x less peak memory than rustc, and
until this instrument existed no committed number backed it. Every memory figure
elsewhere measures one side: the rustc tiers (`memory_tiers.py`), the store's own
process (`store_peak.py`), the phase stamps (`compiler_slice.py`). This measures
both compilers on the same bytes, in one session, on one host.

Two arms, one argv. Each input is compiled by `rustc` and by `bustc` with the
identical command line -- `--edition`, `--crate-name`, the input's
`--crate-type`, one source path, one `-o` -- so what differs between the arms is
the compiler and nothing else. Neither arm goes through `cargo`: a peak that
included the driving cargo would be a peak of the build system. The
repository's own plans compile a tier this way already (`costs-10x`'s `10k/rlib`
case is this argv), so the peak measured here is of the same work the published
rustc peaks describe.

Inputs come in four classes:

  bin       a tiny `fn main()` compiled as `--crate-type bin`, so the link path
            is measured: both arms spawn the system linker (`cc`), and the row
            says so (`children: true`). A lib rung spawns none -- `bustc` writes
            its `.rlib` in process -- so its own `VmHWM` and its tree peak are
            the same number by construction, and a ratio taken over a tree that
            contains `cc` is a different claim from one taken over a compiler
            alone. `hello` is `bench/hello/main.rs`.
  tier      a crate from `fixtures/tiers.json`, written by `harness.core.fixture`
            -- the sizes the 10x claim is about (10k and 100k lines by default).
  portable  a crate this script generates itself from the subset `bustc`
            implements today: free functions, named-field structs with inherent
            impls, unit and payload enums read by `match`, `while`, `if`, `u64`
            arithmetic. It exists because a compiler that refuses an input has
            no peak to report, and the ratio has to be shown to hold or move with
            scale on inputs both compilers actually accept.
  crate     a real crate from crates.io at its own size, compiled as a library
            with the argv its own manifest names. It exists because the claim is
            about real crates, and no generated rung is one: a crate is what a
            reader builds, and a crate's peak includes whatever its source does
            that a fixture's does not (one enormous const table, in the case this
            class was added for). The sources are copied out of the corpus tree
            into the sweep's own directory, so a compile can never leave an
            object beside a pinned case.

Per arm and rep:

  process peak   the compiler process's own `VmHWM`, kB, sampled every 2 ms from
                 the moment `/proc/<pid>/exe` names it until it exits. The
                 `wait4` ru_maxrss that used to be this column is carried beside
                 it as `process_maxrss_kb`, because it is not the child's peak:
                 the kernel initialises it at `fork` to the *caller's* resident
                 set and `exec` does not reset it, so a harness that is 20 MB
                 heavy reads 20 MB as its child's floor.
  tree peak      the sum of VmRSS over the compiler's process tree, 10 ms
                 sampler. It counts a backend the compiler spawns; on a single
                 process it reads at or just under the process peak.
  tree PSS       the same tree, Pss, so a shared page is not counted per process.
  wall, CPU      recorded per arm and **not turned into a ratio by this file**, because
                 this file cannot read a clock honestly. The peak above is read by
                 freezing the child (`SIGSTOP`), walking its page tables and resuming it,
                 on every new high-water mark -- and on a 222 MB `rustc` that is hundreds
                 of stops in one compile. The same `tier:10k` compile takes 740 ms through
                 plain fork/exec and 1,742-2,308 ms here, at 832 -> 1,274 ms of its own
                 CPU; a 12 MB `bustc` loses about 150 ms to the same treatment, so a ratio
                 of the two is mostly the difference in their sizes. `wall_ms` and
                 `cpu_ms` stay on each arm as what this instrument saw under sampling;
                 `wall_ratio` and `cpu_ratio` are refusals that say so, and a time claim
                 comes from a timer that reads nothing of the target's `/proc` (the
                 measurement that found this is BUST-383's report in the crew drive).

A measured row has to carry a reading of the child's own peak, and **every** one of
its reps has to clear `MIN_PEAK_KB`. With no reading at all there is nothing a
ratio could have been taken from — the row is not a measurement, and that is what
`gate` says rather than blaming the exit status it prints beside it. A reading
under the floor is the other fault, a process the sampler caught inside its loader
window: it is named as that, because it is a different bug and a reader has to be
able to tell which one happened. One rep read in the loader window fails the row
even when another rep measured: the number the row reports is a median of its
reps, so a rep that was not a clean measurement is not a clean median either.

Reps are interleaved and the order alternates (`rustc` then `bustc`, then
`bustc` then `rustc`), so a box that gets busier mid-sweep moves both arms
together instead of charging one of them. The ratio is the median of the paired
per-rep ratios with the observed range beside it.

Two ratios are recorded per measured row, with the basis named on each. `ratio` is the
whole tree -- the compiler plus every process it spawned -- and that is what a build
costs. `own_ratio` is the compiler process's own `VmHWM`, paired the same way, and that
is what the compiler costs. `ten_x` reads the own basis, because the bar this repository
stands on is a compiler bar; `tree_ten_x` carries the whole-tree verdict beside it, so a
`bin` rung's link-path floor is stated rather than folded into a number it does not
belong in. On a lib rung the two agree by construction: nothing is spawned.

A ratio has two members and this file names both. The denominator is the reference
compiler, and two of them matter: `rustc 1.96.1`, the graded class's pin, is the bar's
canonical denominator and is what `ratio` and `own_ratio` are taken against; the
toolchain `--gate` runs is published beside it as `alt` on every row (`--rustc` and
`--rustc-alt`, both resolved to an absolute path, both recorded with their `-vV` and
their md5). The two are worth up to 15% of a ratio at the larger rungs, so a row that
names one number has not said which compiler it beat. The alt arm is a second
*reference*, measured in the same rounds as the canonical arms and paired against the
same `bustc` series: it never replaces the canonical reading, and when it does not
resolve or does not measure the row says `refused` there and stands on its own. It
costs one extra rustc run per rep -- `bustc` is unchanged.

A ratio is only reported when it clears the instrument's noise. The floor is the
larger of the two arms' run-to-run spread (1.4826 x MAD, the statistic
`stats.compare` calls `noise_floor_abs`) and their full observed ranges, carried
into ratio space against the bustc median; a ratio at or below `1 + floor/bustc`
is refused and the row says so instead of quoting it.
`noise.level` and `can_claim_differences` are read from the host before and after
the sweep and recorded as `busty` records them.

With `--aa`, each rung that measured (and whose own rep is cheap enough to double)
also gets the A/A: the **same** binary spawned twice per round, alternating which
copy goes first and paired copy against copy rep to rep. It reports the difference
this instrument reads between two runs of one binary, the floor under it, and
`resolves_kb` -- the smallest delta a change would have to move the rung by before
this session can attribute it. One rep cannot carry this control at all (`ratio_of`
refuses under two paired reps), which is why the pull-request lane asks for three:
two reps make the median the midpoint of a single gap, and three is the count the
landing sweep uses, so a pull request's row and the row it lands on are one
measurement at one sample size.

A refusal is data, not a zero. When `bustc` exits non-zero the row's status is
`refused` and carries the first `error[...]` line it printed, its error count and
its `BUSTY` codes -- never a peak, never a ratio. An input `rustc` cannot compile
is a broken fixture and fails the run: the reference side is the instrument.

An arm that ends without a measurement says how, because the three ways it can
end have opposite fixes and one of them is silence:

  timeout  this harness killed it at the `--input-timeout` wall. The row is
           `timeout`, carries the wall it hit and the peak it had reached, and is
           a named diagnostic: the rung is too slow for the wall. It is never
           rendered as a refusal, never as a number, and never as a silent death
           -- the difference between "said no" and "was still working" matters to
           whoever reads the row next.
  signal   something outside this harness killed it -- the OOM killer, a cgroup
           limit, a supervisor -- and the row names the signal and the peak it
           had reached (`SIGKILL`, exit -9). An outside kill is named. A crash
           signal (SIGSEGV, SIGABRT, SIGBUS, SIGILL, SIGFPE) is the compiler's
           own bug and fails the gate.
  silent   the process exited on its own and printed nothing. That is the shape
           this instrument refuses to fold into a refused row: a compiler that
           dies silently neither measured nor refused, so the gate exits 2.

With `--attribution`, each measured rung also gets one extra `bustc` run that is
asked for `BUSTY_PHASE_STAMPS` and `--print=busty-memory`: the phase boundary
whose `VmHWM` is the peak, the store/sources/diags capacity bytes, and their share
of the peak. That run never enters the ratio -- a process asked to write stamps is
not the process the peak was measured on -- and the payload grows a `scaling`
block over every measured rung: `fits`, each arm's own `VmHWM` fitted against
lines (kB per 1k lines, intercept, and the held-out residual on the largest
rung), and `tree_fits`, the same fit on the whole-tree sampled peak, which
includes the backend `bustc` spawns. Neither is substituted for the other. Each
series row keeps its own ratio and says whether that ratio cleared the noise
floor, so a rung whose difference is real but goes against bustc is a labelled
row rather than a reason to publish no slope: the slope is a claim about one
arm's peak against size, and the ratio is a claim about the two arms against each
other. The block also carries the marginal slope between the ends, which needs no
model, and answers whether the ratio holds or moves with scale.

One JSON object on stdout, also written to `<out>/head-to-head.json` beside a
rendered `<out>/summary.md`. Exit 0 when every input measured, refused with a
named diagnostic, or was stopped at a named wall; 2 when an input produced
neither (or rustc failed on it); 3 when the wall budget ran out; 4 when `bustc`
is missing -- nothing measured.

  ./scripts/head_to_head.py --bustc compiler/target/release/bustc --tiers 10k,100k --text
  ./scripts/head_to_head.py --bustc compiler/target/release/bustc --portable 2k,20k --reps 5
  ./scripts/head_to_head.py --bustc compiler/target/release/bustc --bins hello --tiers 10k
  ./scripts/head_to_head.py --bustc compiler/target/release/bustc --crates unicode-ident --text
  ./scripts/head_to_head.py --bustc compiler/target/debug/bustc --tiers 10k

`--bustc` is required and there is no default. It used to default to the debug build,
and because two of the four CI calls passed nothing, the block published as the
head-to-head sweep was a debug emitter -- whole-tree 6.49x where the gate, on the release
binary, read 6.69x. A default that silently picks one is how that survived; an error that
says `pass --bustc` cannot.
"""

import argparse
import glob
import hashlib
import json
import os
import re
import shutil
import signal
import statistics
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)

from harness.core import exec as ex  # noqa: E402
from harness.core import fixture, host, identity, util  # noqa: E402

# The debug build, named rather than defaulted to. `head_to_head` has no default for
# `--bustc`; the two instruments that import this (`shape_peak`, `phase_peak`) measure
# the debug profile on purpose and say so at their own argument.
DEBUG_BUSTC = os.path.join(ROOT, "compiler", "target", "debug", "bustc")
# The cargo profile the measured binary was built with, read off its path: a
# release build's peak is not a debug build's, and a payload that called both
# "debug" would let two slopes be read as one number.
PROFILE_PATH = re.compile(r"[\\/]target[\\/](debug|release)[\\/]")
COMPILER_DIR = os.path.join(ROOT, "compiler")
DEFAULT_TIERS = "10k,100k"
DEFAULT_PORTABLE = "2k,20k"
DEFAULT_BINS = ""
# The crate rungs: a real crate, at its own size, in the subset it was published
# in. `unicode-ident` is the smallest crate in `fixtures/distance-tree` that both
# compilers build today, and it is 976 lines of real code with one enormous const
# table -- the shape no generated rung has, and the one a real crate's peak is
# made of. Its sources are the corpus case's own copy
# (`conformance/corpus/crate/real_crate_dependency`), pinned byte for byte from
# crates.io; a rung compiled from a different copy would be a different crate.
DEFAULT_CRATES = "unicode-ident"
CRATE_SOURCES = {
    "unicode-ident": {
        "dir": os.path.join(ROOT, "conformance", "corpus", "crate",
                            "real_crate_dependency", "unicode-ident"),
        "version": "1.0.27",
        # The crate's own manifest: `[package] edition = "2021"`, `[lib] name =
        # "unicode_ident"`, `path = "src/lib.rs"`.
        "edition": "2021",
        "crate_name": "unicode_ident",
    },
}
# The binary rungs this script knows by name. `hello` is the smallest program the
# link path can be measured on: one call, one relocatable, one linker run.
# `workload` is the other entry point in `bench/`: a hot loop and a `println!`, so
# the link path is measured on a crate whose codegen is not three lines. It is a
# rung by name because `check_bar.py` prices it by path and the two must agree.
BIN_SOURCES = {
    "hello": os.path.join(ROOT, "bench", "hello", "main.rs"),
    "workload": os.path.join(ROOT, "bench", "workload", "main.rs"),
}
# The bar: bustc at a tenth of rustc's peak on the same input.
BAR = 10.0
# The bar's denominator, and the one published beside it. `rustc 1.96.1` is the graded
# class's pin (`compiler/rust-toolchain.toml`), and it is the compiler the record's
# published rows were taken on; `rustc 1.100.1` is what `--gate` requires first on
# `PATH`. At 444k lines the same physical row reads 9.209x on the first and 8.977x on
# the second (BUST-857), so which one a ratio is a multiple of is not a footnote: a
# row that names one number has not said which compiler it beat.
DEFAULT_RUSTC = "1.96.1"
DEFAULT_RUSTC_ALT = "1.100.1"
# A rustup channel name: `1.96.1`, `1.96.1-x86_64-unknown-linux-gnu`, `nightly-2026-01-01`.
RUSTC_SPEC = re.compile(r"^\d+\.\d+\.\d+(?:[-+][0-9A-Za-z._\-]+)?$")
RUSTC_VERSION = re.compile(r"^rustc (\d+\.\d+\.\d+)", re.MULTILINE)
# 10 ms, the interval every tree series in this repository is sampled at.
# 1 ms, because the page basis depends on catching the resident peak: at 2 ms the
# frozen read still misses rustc's top ~7 MB (69-74 MB sampled against a `VmHWM` of 78-80)
# while a 1 ms poll finds it at 80.9 MB. The cost is two `/proc` reads per millisecond.
SAMPLE_INTERVAL_S = 0.001
# A compiler's own peak below this is a process that was read before it finished
# starting, not a measurement. The number is the smallest a program that actually
# runs can show: `/bin/sh` running a two-line script peaks at 1,884 kB here, so a
# reading in the hundreds of kB — never mind the 4 kB a dash is sampled at inside
# its loader window — is the loader, not the compiler.
MIN_PEAK_KB = 1024
# Read enough stderr to find the first refusal and count the rest.
CAPTURE = 1 << 16
FIRST_ERROR = re.compile(r"^error(?:\[[A-Z0-9]+\])?[: ]", re.MULTILINE)
BUSTY_CODE = re.compile(r"^error\[(BUSTY\d+)\]", re.MULTILINE)
# Signals that mean something outside this harness stopped the compile: the OOM
# killer and a cgroup limit send SIGKILL, a supervisor sends SIGTERM. Both leave
# no stderr, so the row has to name them rather than report the silence as a
# refusal. Every other fatal signal is a crash, which is this compiler's bug.
OUTSIDE_KILLS = ("SIGKILL", "SIGTERM")


def _mb(kb):
    return round(kb / 1000.0, 3) if kb else None


def _signal_name(exit_code):
    """`SIGKILL` for an exit status of -9, and None for a status the shell called a code."""
    if exit_code is None or exit_code >= 0:
        return None
    try:
        return signal.Signals(-exit_code).name
    except ValueError:
        return "signal %d" % -exit_code


def _median(values):
    vals = [v for v in values if v]
    return statistics.median(vals) if vals else None


def _mad_scaled(values):
    """1.4826 x MAD: the run-to-run floor, the statistic `stats.compare` uses."""
    vals = [v for v in values if v]
    if len(vals) < 2:
        return 0.0
    med = statistics.median(vals)
    return 1.4826 * statistics.median(abs(v - med) for v in vals)


# --- inputs -----------------------------------------------------------------


PORTABLE_PRELUDE = """// generated by scripts/head_to_head.py from the subset `bustc` implements today:
// free functions, named-field structs with inherent impls, unit and payload
// enums read by `match`, `while`, `if` and `u64` arithmetic. No generics, no
// derives, no const parameters, no compound assignment -- each of those is a
// wall `bustc` refuses today, and an input it refuses has no peak to measure.
#![allow(dead_code)]
"""

PORTABLE_ITEM = """
pub struct S{n} {{
    pub a: u64,
    pub b: u64,
}}

impl S{n} {{
    pub fn total(&self) -> u64 {{
        let mut s = self.a ^ self.b;
        let mut k = 0u64;
        while k < {width}u64 {{
            s = s.wrapping_mul(6364136223846793005u64).wrapping_add(k ^ self.b);
            k = k + 1u64;
        }}
        s
    }}
}}

pub enum E{n} {{
    Zero,
    One(u64),
}}

pub fn pick{n}(v: u64) -> u64 {{
    let e = if v > {constant}u64 {{ E{n}::One(v) }} else {{ E{n}::Zero }};
    match e {{
        E{n}::Zero => {constant}u64,
        E{n}::One(w) => w.wrapping_add({constant}u64),
    }}
}}

pub fn run{n}(x: u64) -> u64 {{
    let m = S{n} {{ a: x.wrapping_add({constant}u64), b: x.wrapping_mul(31u64) }};
    let t = m.total();
    let p = pick{n}(t & 15u64);
    if p > {constant}u64 {{
        t.wrapping_add(p)
    }} else {{
        t.wrapping_sub(p)
    }}
}}
"""

# Lines one item contributes, counted from the template: the generator lands the
# crate on its rung by choosing how many items to write.
ITEM_LINES = PORTABLE_ITEM.count("\n") - 2
MODULE_ITEMS = 8
# The crate root joins its modules with `^` in one expression, so the join's depth
# is the module count -- and `compiler/crates/busty-syntax/src/lib.rs` refuses an
# expression nested past `MAX_EXPR_DEPTH` (256) with `BUSTY002`. A 100k rung is 321
# modules and was refused for exactly that reason, which is why nothing above 20k
# had ever been measured. Above this many modules the same join is written as one
# statement per module: same arithmetic, same order, same items, no nesting.
#
# The two forms are not the same shape and the difference is measured, so a row
# records which one it was taken on (`join`). On the release build, bustc's own
# page peak: 64 modules 13,088 vs 12,268 kB, 129 modules 19,856 vs 18,588, 225
# modules 30,092 vs 28,356 -- about 5.7 kB of stack per joined module plus a fixed
# ~0.5 MB. That is also the reason the cap exists and cannot simply be raised: the
# recursion the chain costs is the stack the compiler would overflow. The two rungs
# the bar is stated on (2k, 20k) are far under the cap and keep the chain byte for
# byte.
CHAIN_MAX_TERMS = 256


def portable_crate(dest, lines, seed=20261209):
    """Write a crate of about `lines` lines that `bustc` compiles today.

    Every item is a distinct body at a distinct constant, so the count is work
    the compiler must lower, type-check and emit rather than repetition it can
    fold; the bytes are the same on every run. The result carries `join`, the form
    the crate root uses to reach every module, because that form is a property of
    the rung (see `CHAIN_MAX_TERMS`).
    """
    items = max(1, int(lines) // ITEM_LINES)
    modules = max(1, (items + MODULE_ITEMS - 1) // MODULE_ITEMS)
    root = [PORTABLE_PRELUDE, ""]
    for m in range(modules):
        root.append("mod m%d;" % m)
        body = []
        for j in range(MODULE_ITEMS):
            n = m * MODULE_ITEMS + j
            if n >= items:
                break
            body.append(PORTABLE_ITEM.format(n=n, constant=(seed + 7919 * n) % 65521 + 1,
                                             width=4 + (n % 5)))
        path = os.path.join(dest, "src", "m%d.rs" % m)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w") as f:
            f.write("".join(body) or "pub fn empty_%d() -> u64 { 0u64 }\n" % m)
    # One root function reaching into every module, so the crate root is not a
    # file with nothing to compile.
    calls = " ^ ".join("m%d::run%d(%du64)" % (m, m * MODULE_ITEMS, m + 1) for m in range(modules))
    if modules <= CHAIN_MAX_TERMS:
        root += ["", "pub fn entry() -> u64 {", "    %s" % calls, "}"]
        join = "chain"
    else:
        body = ["    let mut acc = 0u64;"]
        body += ["    acc = acc ^ m%d::run%d(%du64);" % (m, m * MODULE_ITEMS, m + 1)
                 for m in range(modules)]
        root += ["", "pub fn entry() -> u64 {"] + body + ["    acc", "}"]
        join = "statements"
    with open(os.path.join(dest, "src", "lib.rs"), "w") as f:
        f.write("\n".join(root) + "\n")
    total = 0
    for dp, _, fns in os.walk(dest):
        for fn in fns:
            if fn.endswith(".rs"):
                with open(os.path.join(dp, fn)) as f:
                    total += len(f.readlines())
    return {"dir": dest, "lines": total, "items": items, "modules": modules, "join": join}


def _source_files(directory):
    return sorted(os.path.join(dp, fn) for dp, _, fns in os.walk(directory) for fn in fns
                  if fn.endswith(".rs"))


def _fingerprint(directory):
    """sha256 over the crate's (relative path, bytes) pairs, sorted."""
    digest = hashlib.sha256()
    for path in _source_files(directory):
        digest.update(os.path.relpath(path, directory).encode())
        digest.update(b"\0")
        with open(path, "rb") as f:
            digest.update(f.read())
        digest.update(b"\0")
    return digest.hexdigest()


def lines_of(spec):
    """`2k` -> 2000, `2000` -> 2000, `1m` -> 1000000; anything else -> None."""
    text = str(spec).strip().lower()
    factor = 1
    for suffix, scale in (("k", 1000), ("m", 1000000)):
        if text.endswith(suffix):
            text, factor = text[:-1], scale
            break
    try:
        value = float(text)
    except ValueError:
        return None
    return int(value * factor) if value > 0 else None


def tier_inputs(names):
    """The synthetic rungs, from the generator the plans use."""
    known = {t["name"]: int(t["lines"]) for t in fixture.definitions(ROOT)["tiers"]}
    unknown = [n for n in names if n not in known]
    if unknown:
        raise SystemExit("busty: no such tier: %s (known: %s)"
                         % (", ".join(unknown), ", ".join(sorted(known))))
    edition = str(fixture.definitions(ROOT).get("edition", "2024"))
    out = []
    for name in names:
        gen = fixture.generate(ROOT, name)
        out.append({"name": "tier:%s" % name, "kind": "tier", "label": name,
                    "lines": gen["lines"], "files": gen["files"], "dir": gen["dir"],
                    "path": os.path.join(gen["dir"], "src", "lib.rs"),
                    "sha256": gen["sha256"], "edition": edition})
    return out


def bin_inputs(specs):
    """A binary, so the link path is measured: `hello` links a real executable.

    A bin rung is the only one here whose tree peak contains a process the
    compiler spawned -- the system linker, `cc`, which `rustc` and `bustc` both
    drive. The row carries `children: true` so a ratio taken over that tree is
    never read as a compiler-only one.
    """
    out = []
    for spec in specs:
        path = BIN_SOURCES.get(spec) or spec
        if not os.path.isfile(path):
            raise SystemExit("busty: no bin source for %r (known: %s)"
                             % (spec, ", ".join(sorted(BIN_SOURCES))))
        with open(path, "rb") as f:
            digest = hashlib.sha256(f.read()).hexdigest()
        with open(path) as f:
            lines = len(f.readlines())
        # A rung is named for the directory that holds it when its file is `main.rs`:
        # two crates' entry points are both `main`, and two rows labelled `bin:main`
        # are one rung measured twice as far as anything downstream can tell.
        if spec in BIN_SOURCES:
            label = spec
        elif os.path.basename(path) == "main.rs":
            label = os.path.basename(os.path.dirname(os.path.abspath(path)))
        else:
            label = os.path.splitext(os.path.basename(path))[0]
        out.append({"name": "bin:%s" % label, "kind": "bin", "label": label,
                    "crate_type": "bin", "children": True, "lines": lines, "files": 1,
                    "dir": os.path.dirname(path), "path": path, "sha256": digest,
                    "edition": str(fixture.definitions(ROOT).get("edition", "2024"))})
    return out


def portable_inputs(specs, out_dir):
    """The portable rungs; `2k` is 2,000 lines."""
    out = []
    for spec in specs:
        want = lines_of(spec)
        if not want:
            raise SystemExit("busty: portable rung %r is not a line count (2k, 2000)" % spec)
        dest = os.path.join(out_dir, "portable", spec)
        gen = portable_crate(dest, want)
        out.append({"name": "portable:%s" % spec, "kind": "portable", "label": spec,
                    "lines": gen["lines"], "files": len(_source_files(dest)), "dir": dest,
                    "path": os.path.join(dest, "src", "lib.rs"),
                    "sha256": _fingerprint(dest), "edition": "2024", "join": gen["join"]})
    return out


def crate_inputs(specs, out_dir):
    """A real crate at its own size, compiled from a copy of its pinned sources.

    The copy is not a formality: `bustc` compiling a source beside a corpus case
    leaves a `busty_out.objN/` directory there, which is gitignored (so the tree
    looks clean) and which the next `conformance.py --gate` refuses the whole run
    over with `cannot be read as UTF-8 source`. A graded rung must not be able to
    poison the corpus it was cut from, so the rung compiles a copy inside the
    sweep's own directory and the pinned sources are only ever read.
    """
    out = []
    for spec in specs:
        known = CRATE_SOURCES.get(spec)
        if not known:
            raise SystemExit("busty: no known crate %r (known: %s)"
                             % (spec, ", ".join(sorted(CRATE_SOURCES))))
        source = os.path.join(known["dir"], "src")
        files = _source_files(source)
        if not files:
            raise SystemExit("busty: %s holds no source at %s" % (spec, source))
        dest = os.path.join(out_dir, "crates", spec)
        if os.path.isdir(dest):
            shutil.rmtree(dest)
        shutil.copytree(source, os.path.join(dest, "src"))
        lines = 0
        for path in files:
            with open(path) as f:
                lines += len(f.readlines())
        out.append({"name": "crate:%s" % spec, "kind": "crate", "label": spec,
                    "version": known["version"], "lines": lines,
                    "files": len(files), "dir": dest,
                    "path": os.path.join(dest, "src", "lib.rs"),
                    "sha256": _fingerprint(source), "edition": known["edition"],
                    "crate_name": known["crate_name"]})
    return out


# --- the reference compilers -------------------------------------------------


def _toolchain_dirs():
    """Every directory rustup may have put a toolchain in, most specific first."""
    roots = []
    for env in ("RUSTUP_HOME",):
        value = os.environ.get(env)
        if value:
            roots.append(os.path.join(value, "toolchains"))
    roots.append(os.path.expanduser("~/.rustup/toolchains"))
    cargo = os.environ.get("CARGO_HOME") or os.path.expanduser("~/.cargo")
    roots.append(os.path.join(os.path.dirname(cargo), "rustup", "toolchains"))
    roots.append("/usr/local/rustup/toolchains")
    return roots


def _toolchain_binary(spec):
    """`<toolchain>/bin/rustc` for an installed toolchain `spec`, or None."""
    for root in _toolchain_dirs():
        for candidate in sorted(glob.glob(os.path.join(root, spec + "*", "bin", "rustc"))):
            if os.path.isfile(candidate):
                return candidate
    return None


def _rustc_identity(path, cwd=None):
    """What the binary at `path` says it is: `-vV`, its version, its sysroot, its md5."""
    cwd = cwd or (COMPILER_DIR if os.path.isdir(COMPILER_DIR) else ROOT)
    rec = ex.run([path, "-vV"], cwd=cwd, timeout=60, capture_head=4096)
    vV = (rec.get("stdout_head") or "").strip()
    match = RUSTC_VERSION.search(vV)
    sysroot = ex.run([path, "--print", "sysroot"], cwd=cwd, timeout=60, capture_head=4096)
    return {"exit": rec.get("exit"),
            "vV": vV or None,
            "version": match.group(1) if match else None,
            "sysroot": ((sysroot.get("stdout_head") or "").strip()
                        if sysroot.get("exit") == 0 else None),
            "md5": _md5_file(path)}


def resolve_rustc(spec, cwd=None):
    """The one binary `spec` names, by absolute path, with the identity it reports.

    `spec` is a path, a rustup channel (`1.96.1`), or a name on `PATH` (`rustc`). A
    channel is resolved through rustup first and then through the toolchain
    directories, and the first two words of the rule are that **nothing is ever
    substituted**: a channel that is not installed, or a path whose `-vV` gives a
    different version than the one asked for, comes back with `resolved: False` and
    the sentence saying so. A ratio is a claim about one binary, and a resolver that
    quietly handed back the default toolchain would make every row's denominator a
    guess.

    The arms run with `cwd=compiler/`, where `rust-toolchain.toml` pins the rustc the
    proc-macro host speaks, so a bare `rustc` is resolved through rustup in that
    directory -- the same toolchain the arm will run, not one a caller's directory
    happens to select.
    """
    cwd = cwd or (COMPILER_DIR if os.path.isdir(COMPILER_DIR) else ROOT)
    out = {"spec": spec, "path": None, "resolved": False, "vV": None, "version": None,
           "md5": None, "sysroot": None, "refused": None}
    if not spec:
        out["refused"] = "no compiler named"
        return out
    expanded = os.path.expanduser(spec)
    path = None
    if os.sep in expanded or os.path.isfile(expanded):
        candidate = os.path.abspath(expanded)
        if os.path.isfile(candidate):
            path = candidate
        else:
            out["refused"] = "no file at `%s`" % candidate
            return out
    elif RUSTC_SPEC.match(spec):
        rec = ex.run(["rustup", "which", "rustc", "--toolchain", spec], cwd=cwd,
                     timeout=120, capture_head=4096)
        got = (rec.get("stdout_head") or "").strip()
        if rec.get("exit") == 0 and got and os.path.isfile(got):
            path = got
        else:
            path = _toolchain_binary(spec)
        if not path:
            # Last, and still not a substitution: a `rustc` on `PATH` is offered, and the
            # check below refuses it if its own `-vV` names another version. A runner whose
            # record toolchain is the ambient one (what `--gate` needs first on `PATH`) is
            # resolved here; a rustup shim is resolved to the binary it dispatches to.
            found = shutil.which("rustc")
            if found:
                rec = ex.run(["rustup", "which", "rustc"], cwd=cwd, timeout=120,
                             capture_head=4096)
                got = (rec.get("stdout_head") or "").strip()
                path = got if rec.get("exit") == 0 and got and os.path.isfile(got) \
                    else os.path.abspath(found)
    else:
        found = shutil.which(spec)
        if found:
            rec = ex.run(["rustup", "which", "rustc"], cwd=cwd, timeout=120, capture_head=4096)
            got = (rec.get("stdout_head") or "").strip()
            path = got if rec.get("exit") == 0 and got and os.path.isfile(got) \
                else os.path.abspath(found)
    if not path:
        out["refused"] = ("`rustc %s` is not installed: no rustup toolchain answers to it and "
                          "no `bin/rustc` is on this host under that name. Install it "
                          "(`rustup toolchain install %s`) or name a path with the flag"
                          % (spec, spec)) if RUSTC_SPEC.match(spec) else \
            "`%s` is not a path and no program by that name is on `PATH`" % spec
        return out
    ident = _rustc_identity(path, cwd)
    out.update({k: ident[k] for k in ("vV", "version", "md5", "sysroot")})
    out["path"] = path
    if not ident["vV"]:
        out["refused"] = "`%s -vV` printed nothing, so it is not a compiler" % path
    elif RUSTC_SPEC.match(spec) and ident["version"] and not spec.startswith(ident["version"]):
        out["refused"] = ("`%s` is rustc %s, not the %s it was asked for"
                          % (path, ident["version"], spec))
    if out["refused"]:
        # A refused reference carries no identity: a reader who saw an md5 here could take
        # the wrong binary for the row's denominator. The sentence names what was found.
        out.update({"path": None, "vV": None, "version": None, "md5": None, "sysroot": None})
        return out
    out["resolved"] = True
    return out


def reference_name(ref):
    """`rustc 1.96.1` for a resolved reference, and None when it named nothing."""
    if not ref:
        return None
    version = ref.get("version") or None
    if not version:
        match = RUSTC_VERSION.search(ref.get("vV") or "")
        version = match.group(1) if match else None
    if version:
        return "rustc %s" % version
    first = (ref.get("vV") or "").strip().splitlines()
    return first[0].strip() if first else None


# --- measurement ------------------------------------------------------------


def argv_for(compiler, entry, out_path):
    """The one command line both arms are given, and the one `costs-10x` uses."""
    return [compiler, "--edition", entry["edition"], "--crate-name",
            entry.get("crate_name") or entry["name"].replace(":", "_"),
            "--crate-type", entry.get("crate_type", "lib"),
            entry["path"], "-o", out_path]


def _out_suffix(entry):
    """`.bin` for a binary rung, `.rlib` for a library one: the artifact it makes."""
    return ".bin" if entry.get("crate_type") == "bin" else ".rlib"


def transparent_hugepage():
    """The host's hugepage policy: `enabled` and `defrag`, as the kernel spells them.

    These are the two settings that make two hosts disagree about one binary. A `hello`
    row on a kernel whose hugepage policy differs reads about 2 MB apart on a 7 MB
    compiler (measured 13 Dec: `own 6.75 MB` at `madvise`, `8.89 MB` at `always`, five
    reps each, spreads under 0.3 MB), and BUST-205 has the same effect for one binary
    md5 on two boxes: `tier:10k` 23,360 kB on a 7.0.0-aws runner against 21,108 kB on a
    6.1 VM. A row that does not say which policy it was taken under is not comparable
    with one that does.
    """
    out = {}
    for name in ("enabled", "defrag"):
        try:
            with open("/sys/kernel/mm/transparent_hugepage/%s" % name) as f:
                text = f.read().strip()
        except OSError:
            continue
        chosen = [m for m in text.split() if m.startswith("[")]
        out[name] = chosen[0].strip("[]") if chosen else text
    return out or None


def page_probe_kb(size_kb=4096):
    """What a fixed anonymous allocation costs in RSS on this host, kB.

    Four MiB, faulted one page at a time and measured as a `VmRSS` delta. It is a
    geometry check, not a hugepage test: a host whose pages collapse on fault reads
    more than the size asked for, and one that hands out 4 KiB pages reads what it was
    asked for. The policy above is the number that separates two hosts; this is the
    number that says whether that policy is reaching an allocation at all.
    """
    def rss():
        try:
            with open("/proc/self/status") as f:
                for line in f:
                    if line.startswith("VmRSS:"):
                        return int(line.split()[1])
        except OSError:
            return None
        return None

    import mmap as _mmap
    before = rss()
    if before is None:
        return None
    buf = _mmap.mmap(-1, size_kb * 1024)
    try:
        for offset in range(0, size_kb * 1024, 4096):
            buf[offset] = 1
        after = rss()
    finally:
        buf.close()
    return None if after is None else after - before


def _run_arm(compiler, entry, index, out_dir, timeout):
    path = os.path.join(out_dir, "out%d%s" % (index, _out_suffix(entry)))
    if os.path.exists(path):
        os.remove(path)
    # The 1-minute load as this arm starts, so a row can say what the host was
    # doing around each arm rather than only at the ends of the sweep.
    load = host.load_now()
    rec = ex.run(argv_for(compiler, entry, path), cwd=COMPILER_DIR, timeout=timeout,
                 monitor_tree=True, rss_interval_s=SAMPLE_INTERVAL_S, capture_head=CAPTURE,
                 stderr_keep_path=os.path.join(out_dir, "stderr%d.txt" % index))
    # The process peak is the child's own `VmHWM`, not `ru_maxrss`: that figure
    # carries this harness's resident set at fork as a floor. The floor is kept
    # on the row so a reader can see how much of it was the harness.
    hwm = rec.get("process_hwm_kb")
    return {
        "exit": rec.get("exit"),
        "timed_out": bool(rec.get("timed_out")),
        "process_peak_kb": hwm if hwm else rec.get("maxrss_kb"),
        "process_hwm_kb": hwm,
        # The page-table resident peak: `smaps_rollup`'s Rss at its highest, which is
        # the basis the bar is judged on. `process_hwm_kb` rides beside it.
        "process_rss_kb": rec.get("process_rss_peak_kb"),
        "process_rss_hwm_kb": rec.get("process_hwm_kb"),
        "process_rss_detail": rec.get("process_rss_detail"),
        "process_rss_classes": rec.get("process_rss_classes"),
        # Blocks entered and faults taken, beside the pages: a page count says how much
        # of the image is resident, these say how many 64 kB windows a change moved it
        # into or out of. Pages stay the judged number; these are what a diff moves.
        "process_image": rec.get("process_image"),
        "process_peak_faults": rec.get("process_peak_faults"),
        "process_minflt": rec.get("process_minflt"),
        "process_majflt": rec.get("process_majflt"),
        "process_maxrss_kb": rec.get("maxrss_kb"),
        "process_peak_basis": "process_hwm_kb" if hwm else "maxrss_kb",
        "hwm_samples": rec.get("hwm_samples"),
        "tree_peak_kb": rec.get("tree_rss_kb"),
        "tree_pss_kb": rec.get("tree_pss_kb"),
        "tree_samples": rec.get("tree_samples"),
        # Which programs the tree held while this rep ran, and the one holding the
        # peak: a whole-tree figure above the process's own is somebody else's kB, and
        # whether that somebody is the host's linker or a helper this compiler spawned
        # is a different claim about the tree. The gate reads these by name.
        "tree_child_names": rec.get("tree_child_names") or [],
        "tree_peak_name": rec.get("tree_peak_name"),
        "wall_ms": rec.get("wall_ms"),
        # `wait4`'s own-time for this process: every thread it ran, no child it
        # waited on. The pair to `wall_ms`, which carries a linker on a bin rung.
        "user_ms": rec.get("user_ms"),
        "sys_ms": rec.get("sys_ms"),
        "cpu_ms": rec.get("cpu_ms"),
        "load_before": {"load1": load.get("load1"), "load5": load.get("load5")},
        "bytes": os.path.getsize(path) if os.path.exists(path) else None,
        # The head, for a reader, and the path to the whole stream, which is what
        # `refusal_of` reads: a 10k-line crate earns tens of thousands of warnings
        # before the compiler says no, and a refusal past the 64 KiB capture is
        # still a refusal.
        "stderr": rec.get("stderr_head") or "",
        "stderr_path": rec.get("stderr_full_path"),
    }


def sweep(entry, rustc, bustc, reps, warmup, out_dir, timeout, budget, deadline, alt=None):
    """Interleave the two arms over `warmup + reps` rounds, order alternating.

    Returns (rustc_runs, bustc_runs, alt_runs, outcome) where outcome is "measured",
    "refused", "timeout", "failed" or "budget". A wall this harness imposed is
    "timeout" and never "refused": the compiler said nothing because it was still
    compiling, which is the opposite of having refused the input.

    `alt` is a second reference compiler, and it is measured in the **same rounds** as
    the two canonical arms, so its series is paired rep i to rep i with the `bustc`
    series the canonical ratio already reads -- one interleaving, one rep count, one
    session. It is a second *reference* and not a second `bustc` sweep: `bustc` runs
    once per round as it always did, and the added cost is one more reference run per
    rep. A reference that stops is recorded and never stops the sweep: it answers a
    second question about the row, and a compiler that would not start cannot unsay
    the first answer.
    """
    os.makedirs(os.path.join(out_dir, "rustc"), exist_ok=True)
    os.makedirs(os.path.join(out_dir, "bustc"), exist_ok=True)
    if alt:
        os.makedirs(os.path.join(out_dir, "alt"), exist_ok=True)
    r_runs, b_runs, a_runs = [], [], []
    alt_stopped = False
    for i in range(warmup + reps):
        if budget and time.time() > deadline:
            return r_runs, b_runs, a_runs, "budget"
        order = [(rustc, r_runs, "rustc"), (bustc, b_runs, "bustc")]
        if alt and not alt_stopped:
            order.append((alt, a_runs, "alt"))
        if i % 2:
            order.reverse()
        for compiler, runs, name in order:
            rec = _run_arm(compiler, entry, i, os.path.join(out_dir, name), timeout)
            rec["warm"] = i < warmup
            runs.append(rec)
            if name == "alt":
                # Kept out of the canonical arms' failure path on purpose: a second
                # reference that would not run says so on the row and leaves it alone.
                alt_stopped = bool(rec["timed_out"] or rec["exit"] != 0)
                continue
            if rec["timed_out"]:
                # This harness killed it at the input wall. The row says so, with
                # the wall and the peak it had reached; calling that "refused"
                # made a compiler that was still working look like one that died
                # silently, which is the reading the 100k tier once produced.
                return r_runs, b_runs, a_runs, ("failed" if name == "rustc" else "timeout")
            if rec["exit"] != 0:
                # An input rustc refuses is a broken fixture, not a measurement.
                # A bustc refusal is the answer for this rung: keep going to the
                # next input rather than spending more reps on a compiler that
                # has already said no.
                return r_runs, b_runs, a_runs, ("failed" if name == "rustc" else "refused")
    return r_runs, b_runs, a_runs, "measured"


def status_of(outcome):
    """The row status a sweep outcome means.

    One mapping for every script that drives `sweep`, because two of them had
    their own and both defaulted an unknown outcome to `measured`: a rung this
    harness stopped at its wall entered their slopes with a partial peak. A
    `timeout` is never a measurement, and an outcome nobody mapped must not
    silently become one either.
    """
    return {"measured": "measured", "refused": "refused", "timeout": "timeout",
            "failed": "failed", "budget": "budget"}.get(outcome, "failed")


def _arm_summary(runs):
    kept = [r for r in runs if not r.get("warm")]
    # A rung that refused on its first round has no measured rep, and its one
    # warm run is then the only peak the arm produced. It is reported, labelled,
    # rather than dropped: a refused row still wants the reference side's peak.
    warm_only = not kept
    if warm_only:
        kept = list(runs)
    peaks = [r.get("tree_peak_kb") or r.get("process_peak_kb") for r in kept]
    process = [r.get("process_peak_kb") for r in kept]
    tree = [r.get("tree_peak_kb") for r in kept]
    return {
        "reps": len(kept),
        "warm_only": warm_only,
        "exits": [r.get("exit") for r in kept],
        "peak_kb": peaks,
        "peak_mb": [_mb(p) for p in peaks],
        "median_kb": _median(peaks),
        "median_mb": _mb(_median(peaks)),
        "process_peak_kb": process,
        "process_median_mb": _mb(_median(process)),
        # Both the child's own peak and the parent-inclusive `ru_maxrss`, so a
        # reader can see which one the row is and how big the harness was.
        "process_rss_kb": [r.get("process_rss_kb") for r in kept],
        **_page_reps([r.get("process_rss_kb") for r in kept]),
        "process_rss_median_kb": _median([r.get("process_rss_kb") for r in kept]),
        # The class split of the rep whose page peak is the median one, so the classes
        # describe the same rep the median does rather than a different one.
        "process_rss_classes": _classes_at_median(kept),
        # The same rep the classes come from, counted in blocks and paired with that
        # rep's own fault count: both describe one instant.
        "process_image": _image_at_median(kept),
        "process_peak_evidence": _peak_evidence_at_median(kept),
        "process_minflt": [r.get("process_minflt") for r in kept],
        "process_minflt_median": _median([r.get("process_minflt") for r in kept]),
        "process_majflt": [r.get("process_majflt") for r in kept],
        "process_rss_median_mb": _mb(_median([r.get("process_rss_kb") for r in kept])),
        "process_hwm_kb": [r.get("process_hwm_kb") for r in kept],
        "process_maxrss_kb": [r.get("process_maxrss_kb") for r in kept],
        "process_peak_basis": sorted({r.get("process_peak_basis") or "maxrss_kb" for r in kept}),
        "tree_peak_kb": tree,
        # The union over this arm's reps: a child that appeared in one rep is part of
        # what the tree peak can contain, and a rung that spawned a helper once spawned
        # it every time.
        "tree_child_names": sorted({n for r in kept for n in (r.get("tree_child_names") or [])}),
        "tree_peak_names": sorted({r.get("tree_peak_name") for r in kept if r.get("tree_peak_name")}),
        "tree_median_mb": _mb(_median(tree)),
        "spread_kb": (max(peaks) - min(peaks)) if len(peaks) > 1 else 0,
        "noise_floor_kb": round(_mad_scaled(peaks), 1),
        "tree_samples": [r.get("tree_samples") for r in kept],
        "wall_ms": [r.get("wall_ms") for r in kept],
        "wall_median_ms": round(_median([r.get("wall_ms") for r in kept]) or 0, 1),
        # The compiler process's own CPU, from `wait4`'s rusage: every thread it ran,
        # and none of the children it waited on. The pair to `wall_ms`, which is the
        # elapsed time from spawn to exit and therefore carries a linker on a bin rung.
        "cpu_ms": [r.get("cpu_ms") for r in kept],
        "cpu_median_ms": round(_median([r.get("cpu_ms") for r in kept]) or 0, 1),
        # The 1-minute load as each rep of this arm started: the number a reader
        # checks before believing the arm was measured on a quiet host.
        "load1_before": _range_of([(r.get("load_before") or {}).get("load1") for r in kept]),
        "bytes": _median([r.get("bytes") for r in kept]),
    }


def _range_of(values):
    """`{min, max, values}` over the readings that are there, or None for none."""
    vals = [v for v in values if v is not None]
    if not vals:
        return None
    return {"min": min(vals), "max": max(vals), "values": vals}


def refusal_of(runs):
    """The first error line a refusing compiler printed, and how many followed.

    Read from the whole stream, not from the 64 KiB head the record keeps: a refusal
    is written after every warning the crate earned, and a rung large enough to be
    worth measuring earns enough warnings to fill the capture before `bustc` reaches
    the construct it refuses. Reading only the head made such a refusal invisible,
    and the gate below refuses a compiler that "dies silently" -- so the row that
    moved the wall later read as a silent death rather than as a refusal.

    It also carries how the last run stopped: its exit status, the signal that
    took it when the kernel named one, whether this harness's wall was the cause,
    and the first line it wrote when it wrote anything that is not an error line.
    Those are the only evidence a process that printed nothing leaves, and a row
    that does not record them cannot tell a refusal from a kill from a crash.
    """
    text = ""
    for rec in runs:
        path = rec.get("stderr_path")
        if path and os.path.exists(path):
            try:
                with open(path, "r", errors="replace") as f:
                    text += f.read()
                continue
            except OSError:
                pass
        text += rec.get("stderr") or ""
    lines = [l.strip() for l in text.splitlines() if FIRST_ERROR.match(l)]
    codes = sorted(set(BUSTY_CODE.findall(text)))
    # The run that stopped the sweep: the last one that did not exit 0, else the
    # last one recorded. A sweep returns on its first bad run, so this is the run
    # whose stderr the block above just read.
    stopped = next((r for r in reversed(runs) if r and r.get("exit") not in (0, None)), {})
    exit_code = stopped.get("exit")
    return {"first_error": lines[0] if lines else None,
            "errors": len(lines),
            "busty_codes": codes,
            "stderr_bytes": len(text),
            "first_stderr_line": next((l.strip() for l in text.splitlines() if l.strip()), None),
            "exit": exit_code,
            "signal": _signal_name(exit_code),
            "timed_out": bool(stopped.get("timed_out")),
            "wall_ms": stopped.get("wall_ms")}


def _suffix(unit):
    """The key suffix for a unit: `kb` and `ms` carry on the names the artifact already
    used, so a reader that keyed on `noise_floor_kb` keeps finding it."""
    return {"kB": "kb", "ms": "ms"}.get(unit, unit.lower())


def time_refusal():
    """Why **no** time ratio leaves this file, whatever the row measured.

    The memory peak here is only readable by freezing the child: `HwmSampler` stops it
    on every new `VmHWM` high to walk `smaps_rollup` and its mapping classes. That is the
    right price for a peak and a fatal one for a clock -- measured on `tier:10k`, one
    medium cloud box, the same argv both arms, 5 interleaved reps: `rustc` took 740 ms
    through plain fork/exec and 1,742-2,308 ms through this harness, at 832 -> 1,274 ms
    of the child's own CPU, while a 12 MB `bustc` lost ~150 ms to the same stops. A
    ratio of those two numbers is a ratio of how much page table each compiler has, and
    it read 1.645x where a timer that reads nothing of the target read 0.904x.

    So the two mutating fields are refusals, not gates: there is no threshold at which a
    stopped process's elapsed time becomes a claim. `wall_ms`/`cpu_ms` stay on each arm
    as what this instrument saw, and `pr_memory_comment.py` renders this sentence
    instead of a table.
    """
    return {
        "value": None,
        "claimable": False,
        "resolved": False,
        "publishing": "refused",
        "refused": ("this instrument freezes the child to read its page tables, so its "
                    "clock is not the compiler's: a 740 ms `tier:10k` compile reads "
                    "1,742-2,308 ms here. No time ratio is published -- a time claim "
                    "belongs to a timer that reads nothing of the target's /proc"),
    }


def _floor_kb(series):
    """The run-to-run floor over one arm's peaks: its MAD and its full observed range.

    Both, because three reps can agree closely enough that the MAD is zero, and a zero
    floor would let a ratio with no spread evidence claim anything; the range is the
    coarser estimate that does not collapse to zero.
    """
    vals = [v for v in series if v]
    spread = (max(vals) - min(vals)) if len(vals) > 1 else 0.0
    return max(_mad_scaled(vals), spread)


def ratio_of(rustc_peaks, bustc_peaks, unit="kB"):
    """The paired ratio, refused when it sits inside the instrument's own noise.

    `pairs` are rep i to rep i, so drift across the sweep moves both arms and
    the ratio stays the ratio. The floor is the wider arm's run-to-run spread,
    carried into ratio space below.

    `unit` names what the series is in -- `kB` for a peak, `ms` for a time -- so a
    refusal message quotes the quantity it is about instead of calling a wall time
    a number of kilobytes.
    """
    pairs = [(r, b) for r, b in zip(rustc_peaks, bustc_peaks) if r and b]
    if len(pairs) < 2:
        return {"value": None, "claimable": False, "resolved": False,
                "refused": "fewer than two paired reps, so no ratio is claimable"}
    ratios = sorted(r / b for r, b in pairs)
    diffs = [r - b for r, b in pairs]
    arms = ([r for r, _ in pairs], [b for _, b in pairs])
    floor_kb = max(_floor_kb(a) for a in arms)
    b_median = statistics.median([b for _, b in pairs])
    ratio_floor = 1.0 + floor_kb / b_median if b_median else None
    med = statistics.median(ratios)
    out = {
        "value": round(med, 3),
        "range": [round(ratios[0], 3), round(ratios[-1], 3)],
        "paired_reps": len(pairs),
        "pairing": "rep i to rep i, interleaved and order-alternating",
        ("diff_median_%s" % _suffix(unit)): round(statistics.median(diffs), 1),
        ("noise_floor_%s" % _suffix(unit)): round(floor_kb, 1),
        "ratio_floor": round(ratio_floor, 3) if ratio_floor else None,
        "claimable": True,
        "resolved": True,
        "refused": None,
    }
    # Two different questions, and only one of them is about noise. `resolved`
    # asks whether the difference is bigger than the floor at all; the sign says
    # which way. A difference of -72 MB is not "inside the floor of 188 kB" --
    # that is the reading the fixed tree sampler produced, and reporting it as
    # unresolvable would hide a real regression behind an instrument complaint.
    med_diff = statistics.median(diffs)
    if abs(med_diff) <= floor_kb:
        out["claimable"] = False
        out["resolved"] = False
        out["refused"] = (
            "the paired difference (%s %s) is inside the run-to-run floor (%s %s): "
            "this instrument cannot resolve it"
            % (round(med_diff, 1), unit, round(floor_kb, 1), unit))
    elif med_diff <= 0:
        out["claimable"] = False
        noun = "peak" if unit == "kB" else "time"
        out["refused"] = (
            "bustc's %s is %s %s above rustc's (ratio %s): the difference is resolved, "
            "and it is the wrong way -- the bar is bustc below rustc"
            % (noun, round(-med_diff, 1), unit, round(med, 3)))
    elif ratio_floor and med <= ratio_floor:
        out["claimable"] = False
        out["refused"] = ("the ratio %s is at or below the noise floor %s (1 + %s %s / %s %s)"
                          % (round(med, 3), round(ratio_floor, 3), round(floor_kb, 1), unit,
                             round(b_median, 1), unit))
    return out


def self_control(entry, bustc, reps, warmup, out_dir, timeout, budget, deadline):
    """The A/A: one binary as both arms, so this session has a floor of its own.

    A row's ratio is paired over `reps` rounds of two *different* binaries and its
    floor is each arm's spread -- which at one rep is no spread at all, so a tail reads
    as a delta. That is how the `portable:20k` margin was argued about for a day. This
    measures the **same** binary twice per round, alternating which copy goes first, and
    pairs copy against copy rep to rep: the difference it leaves is the instrument's own
    on this host, and nothing smaller than `resolves_kb` is attributable to a change.

    `warmup` and `reps` are the row's, not a control's own: a control that discarded a
    cold round the row kept would not describe the row.
    """
    sub = os.path.join(out_dir, entry["name"].replace(":", "-"))
    os.makedirs(sub, exist_ok=True)
    first, second = [], []
    run = 0
    for index in range(warmup + reps):
        if budget and time.time() > deadline:
            return {"input": entry["name"], "reps": 0,
                    "refused": "the sweep's wall budget ran out before the control"}
        order = (0, 1) if index % 2 == 0 else (1, 0)
        got = {}
        for side in order:
            rec = _run_arm(bustc, entry, run, sub, timeout)
            run += 1
            if rec.get("timed_out") or rec.get("exit") != 0:
                return {"input": entry["name"], "reps": 0,
                        "refused": ("the same binary stopped at its wall or exited %s on "
                                    "round %d" % (rec.get("exit"), index + 1))}
            got[side] = rec.get("process_rss_kb")
        if index >= warmup:
            first.append(got[0])
            second.append(got[1])
    return _aa_result(entry["name"], first, second)


def _aa_result(name, first, second):
    """What two series of one binary say about each other, and what they resolve.

    Pure, so the arithmetic can be tested without a compiler: the difference is the
    median of the copy-to-copy gaps, the floor is the wider series' spread, and
    `resolves_kb` is the larger of the two -- the smallest delta a change would have to
    move this rung by before this session could attribute it.
    """
    pairs = [(a, b) for a, b in zip(first, second) if a and b]
    if len(pairs) < 2:
        return {"input": name, "reps": len(pairs), "series": {"a": first, "b": second},
                "holds": None, "refused":
                "fewer than two paired reps, so the control has no floor"}
    diffs = [a - b for a, b in pairs]
    floor_kb = max(_floor_kb([a for a, _ in pairs]), _floor_kb([b for _, b in pairs]))
    median = statistics.median(diffs)
    return {"input": name, "reps": len(pairs), "basis": "page",
            "series": {"a": first, "b": second},
            "diff_median_kb": round(median, 1),
            "noise_floor_kb": round(floor_kb, 1),
            "resolves_kb": round(max(abs(median), floor_kb), 1),
            # `holds` is the control passing: two runs of one binary read the same
            # within the spread the sweep already calls noise. False means this host
            # moved one copy against the other by more than its own floor, and no delta
            # smaller than that reading is attributable at this rung.
            "holds": abs(median) <= floor_kb,
            "refused": None}


def attribution(entry, bustc, out_dir, timeout):
    """One extra bustc run that says where the peak was, not only how big.

    `BUSTY_PHASE_STAMPS` makes the driver record `VmHWM` at every phase boundary
    (`pipeline.rs`), and `--print=busty-memory` prints the capacity bytes of the
    crate-wide structures its budget table names (`store`, `sources`, `diags`).
    Both are recorded from a run of their own and never enter the ratio: a run
    asked to write stamps is not the run the peak was measured on, and a counter
    read inside a process is not a peak.
    """
    stamps = os.path.join(out_dir, "phases.json")
    if os.path.exists(stamps):
        os.remove(stamps)
    out_path = os.path.join(out_dir, "attributed.rlib")
    env = dict(os.environ)
    env["BUSTY_PHASE_STAMPS"] = stamps
    cmd = argv_for(bustc, entry, out_path) + ["--print=busty-memory"]
    rec = ex.run(cmd, cwd=COMPILER_DIR, timeout=timeout, env=env, monitor_tree=True,
                 rss_interval_s=SAMPLE_INTERVAL_S, capture_head=CAPTURE)
    # The peak this run is read against is the compiler's own `VmHWM`; the
    # `ru_maxrss` figure sits beside it, because it carries the harness's size.
    peak_kb = rec.get("process_hwm_kb") or rec.get("maxrss_kb")
    payload = {"exit": rec.get("exit"), "peak_kb": peak_kb,
               "peak_mb": _mb(peak_kb), "peak_basis": rec.get("process_hwm_kb") and "process_hwm_kb" or "maxrss_kb",
               "maxrss_kb": rec.get("maxrss_kb"), "wall_ms": rec.get("wall_ms"),
               "phase_path": (os.path.relpath(stamps, os.path.dirname(out_dir))
                              if os.path.exists(stamps) else None),
               "instrument": "one extra run: BUSTY_PHASE_STAMPS + --print=busty-memory, "
                             "never part of the ratio"}
    try:
        with open(stamps) as f:
            table = json.load(f)
    except (OSError, ValueError):
        table = None
    if table:
        marks = table.get("stamps") or []
        payload["phases"] = [{"phase": m.get("phase"), "vm_hwm_kb": m.get("vm_hwm_kb"),
                              "defs": m.get("defs"), "hir": m.get("hir"),
                              "bodies": m.get("bodies")} for m in marks]
        ranked = sorted((m for m in marks if m.get("vm_hwm_kb")),
                        key=lambda m: m["vm_hwm_kb"], reverse=True)
        if ranked:
            payload["peak_phase"] = ranked[0]["phase"]
            payload["peak_phase_kb"] = ranked[0]["vm_hwm_kb"]
            if peak_kb:
                payload["peak_phase_share"] = round(ranked[0]["vm_hwm_kb"] / peak_kb, 3)
        payload["prelude_rows"] = table.get("prelude_rows")
    arenas = {}
    for line in (rec.get("stdout_head") or "").splitlines():
        parts = line.split()
        if len(parts) == 2 and parts[0] in ("store", "sources", "diags") and parts[1].isdigit():
            arenas[parts[0]] = int(parts[1])
    if arenas:
        total = sum(arenas.values())
        payload["arenas_bytes"] = arenas
        payload["arenas_bytes_total"] = total
        payload["arenas_mb"] = round(total / 1e6, 3)
        if peak_kb:
            payload["arenas_share_of_peak"] = round(total / 1000.0 / peak_kb, 3)
    return payload


AA_MAX_WALL_S = 20.0


def _aa_affordable(row):
    """Whether an A/A on this rung buys a control, not a second copy of the sweep.

    The control runs two bustc reps per round, so a rung whose own rep already spends
    minutes -- the 100k tier on a release build -- would double the sweep to answer a
    question a cheaper rung answers. A rung that refused or hit its wall is not
    measured at all and gets no control.
    """
    arm = row["arms"]["bustc"]
    wall = arm.get("wall_median_ms")
    return (not arm.get("partial") and isinstance(wall, (int, float))
            and 0 < wall <= AA_MAX_WALL_S * 1000.0)


def measure(entries, bustc, reps, warmup, out_dir, timeout, budget, deadline,
            attribute=False, rustc="rustc", aa=False, alt=None):
    rows = []
    for entry in entries:
        sub = os.path.join(out_dir, "runs", entry["name"].replace(":", "-"))
        r_runs, b_runs, a_runs, outcome = sweep(entry, rustc, bustc, reps, warmup, sub, timeout,
                                               budget, deadline,
                                               alt=(alt or {}).get("path"))
        row = {
            "input": entry["name"], "kind": entry["kind"], "label": entry["label"],
            "lines": entry["lines"], "files": entry["files"], "source_sha256": entry["sha256"],
            "crate_type": entry.get("crate_type", "lib"),
            "children": bool(entry.get("children")),
            # How the crate root reaches its modules (`chain` / `statements`), and the
            # published version of a real crate. Both are properties of the rung, not
            # of the measurement, and a row that omits them is a row two shapes could
            # be read out of.
            "join": entry.get("join"), "version": entry.get("version"),
            "dir": entry["dir"],
            "argv": argv_for("<compiler>", entry, "<out>" + _out_suffix(entry)),
            "status": status_of(outcome),
            "arms": {"rustc": _arm_summary(r_runs), "bustc": _arm_summary(b_runs)},
        }
        row["arms"]["rustc"]["compiler"] = "rustc"
        row["arms"]["bustc"]["compiler"] = bustc
        # What the compiler's own tree actually held this run, by program name, and
        # which of them held the peak. `children` above says what the *rung* links,
        # which is a design; this says who was really there while it was measured.
        row["children_comms"] = row["arms"]["bustc"].get("tree_child_names") or []
        row["peak_owner"] = (row["arms"]["bustc"].get("tree_peak_names") or [None])[0]
        if row["status"] in ("refused", "timeout"):
            # The peak a compiler reached before it stopped is recorded, never
            # rendered as a comparable one: it is the cost of a partial run. The
            # wall it hit and the signal that took it are recorded beside it, so a
            # reader can tell a refusal from a timeout from an outside kill.
            stop = refusal_of(b_runs)
            key = "timeout" if row["status"] == "timeout" else "refused"
            if key == "timeout":
                stop["peak_before_timeout_mb"] = row["arms"]["bustc"]["median_mb"]
            else:
                stop["peak_before_refusal_mb"] = row["arms"]["bustc"]["median_mb"]
            row[key] = stop
            row["arms"]["bustc"]["partial"] = True
            row["ratio"] = None
            row["ten_x"] = "unmeasurable"
        elif row["status"] == "measured":
            # One basis for both arms and every rep: the tree peak when the
            # sampler saw the tree alive in all of them, else the exact
            # ru_maxrss. Mixing the two inside one ratio would compare a sampled
            # sum against a per-process high-water mark.
            basis = "tree" if _tree_basis(row["arms"]) else "process"
            row["basis"] = basis
            row["ratio"] = ratio_of(*_peaks(row["arms"], basis))
            # Two bases and two ratios, both recorded, because they answer two
            # questions: the whole tree is what a build costs, the process peak is
            # what the compiler costs. The standing bar is a compiler bar, so
            # `ten_x` reads the own basis and `tree_ten_x` keeps the whole-tree
            # verdict beside it -- a rung that links cannot carry a child into a
            # claim about a compiler, and a rung that links nothing has one number.
            # The primary own basis is the page-table resident peak, and the water
            # mark is carried beside it: on a host that counts shared pages in both
            # they agree to a rounding, on a quiet 6.1 host they differ by ~1.5 MB,
            # and one of them has to be the number the verdict uses.
            row["own_ratio"] = ratio_of(*_peaks(row["arms"], "page"))
            row["own_ratio_hwm"] = ratio_of(*_peaks(row["arms"], "process"))
            # Time is recorded per arm and never turned into a ratio here: the sampler
            # that makes the peak readable stops the child, and a stopped process's
            # elapsed time belongs to the sampler. `time_refusal` carries the measured
            # size of that effect; the arms keep `wall_ms`/`cpu_ms` as what was seen.
            row["cpu_ratio"] = time_refusal()
            row["wall_ratio"] = time_refusal()
            if attribute:
                row["attribution"] = attribution(entry, bustc,
                                                 os.path.join(sub, "attribution"), timeout)
            # "missed" needs a resolved difference, not a claimable one: a ratio
            # that says bustc is above rustc was measured, and calling it
            # "unmeasured" hides the one result a reader most needs to see.
            row["ten_x"] = _bar(row["own_ratio"])
            row["tree_ten_x"] = _bar(row["ratio"])
        else:
            row["ratio"] = None
            row["ten_x"] = "unmeasurable"
        if alt is not None:
            row["alt"] = alt_reading(a_runs, row, alt)
        rows.append(row)
        if aa and row["status"] == "measured" and _aa_affordable(row):
            row["aa"] = self_control(entry, bustc, reps, warmup,
                                     os.path.join(out_dir, "aa"), timeout, budget, deadline)
        if outcome == "budget":
            break
    return rows


def alt_reading(runs, row, reference):
    """The same rung against the second reference compiler, named and never substituted.

    The canonical `ratio` and `own_ratio` stay exactly where they were -- every reader
    of a row (`check_bar`, `pr_memory_comment`, the scaling fit, the verdict) keeps its
    meaning -- and this block rides beside them so a reader can see what the denominator
    is worth. It records the reference's own `-vV` and md5, its arm, and the two ratios
    paired against the **canonical** `bustc` series, which is what makes them
    comparable with the canonical figures.

    Three ways it has no number, and each says which: the reference did not resolve, the
    row did not measure against the canonical one (so there is no `bustc` series to pair
    with), or the alt arm ran and did not produce two measured reps. None of them touch
    the row: a second reference that would not start cannot unsay a measurement taken
    against the first.
    """
    ref = {k: reference.get(k) for k in ("spec", "path", "version", "vV", "md5", "sysroot")}
    out = {"reference": ref, "ratio": None, "own_ratio": None}
    if not reference.get("resolved") or not reference.get("path"):
        out["refused"] = (reference.get("refused")
                          or "the second reference compiler did not resolve")
        return out
    if row.get("status") != "measured":
        out["refused"] = ("the row did not measure against the canonical reference, so there "
                          "is no `bustc` series to pair this one with")
        return out
    stopped = [r for r in runs if r.get("timed_out") or r.get("exit") not in (0, None)]
    measured = [r for r in runs if not r.get("warm")]
    if stopped or len(measured) < 2:
        stop = refusal_of(runs) if stopped else {}
        out["refused"] = (stop.get("first_error") or stop.get("signal")
                          or "%s produced %d measured rep(s); a paired ratio needs two"
                          % (reference_name(reference) or "the alt reference", len(measured)))
        out["exit"] = stop.get("exit")
        return out
    arm = _arm_summary(runs)
    out["arms"] = {"rustc": arm}
    arms = {"rustc": arm, "bustc": row["arms"]["bustc"]}
    out["ratio"] = _ratio_if_measured(arms, row.get("basis") or "tree")
    out["own_ratio"] = _ratio_if_measured(arms, "page")
    out["own_ratio_hwm"] = _ratio_if_measured(arms, "process")
    out["ten_x"] = _bar(out["own_ratio"])
    return out


def _ratio_if_measured(arms, basis):
    """A ratio over one basis, or None when an arm has no series for it.

    The two arms' summaries are built by the sweep and carry every basis; a row built by
    hand (a test, a merged artifact) may carry one. A basis with no series is a reading
    this row does not have, which is None and a missing column, never a KeyError.
    """
    key = {"tree": "tree_peak_kb", "process": "process_peak_kb",
           "page": "process_rss_observed"}[basis]
    if not all(arms[arm].get(key) for arm in ("rustc", "bustc")):
        return None
    return ratio_of(*_peaks(arms, basis))


def _bar(ratio):
    """`met` / `missed` / `unmeasured` for one ratio, and never a zero for silence.

    "missed" needs a resolved difference, not a claimable one: a ratio that says
    bustc is above rustc was measured, and calling it "unmeasured" hides the one
    result a reader most needs to see.
    """
    if not ratio:
        return "unmeasurable"
    resolved = ratio.get("resolved", ratio.get("claimable"))
    return ("met" if ratio.get("claimable") and ratio["value"] >= BAR
            else "missed" if resolved else "unmeasured")


def _tree_basis(arms):
    """True when every measured rep of both arms has a sampled tree peak."""
    for name in ("rustc", "bustc"):
        tree = arms[name]["tree_peak_kb"]
        if not tree or not all(tree):
            return False
    return True


def _peaks(arms, basis):
    """The per-rep series a ratio is paired over, for one basis.

    `page` is `smaps_rollup`'s Rss, the pages the process has resident -- the basis
    the bar is judged on. `process` is `VmHWM`, the kernel's water mark, published
    beside it. The page series is every rep that produced a reading, all of them: a rep
    that read a few MB under the peak is a sample, and `gate` refuses a run in which one
    produced no reading at all. An artifact measured before `page` existed has no series
    for it, and falls back rather than publishing a ratio over an absence.
    """
    key = {"tree": "tree_peak_kb", "process": "process_peak_kb", "page": "process_rss_observed"}[basis]
    if basis == "page" and not any(arms[arm].get(key) for arm in ("rustc", "bustc")):
        key = "process_peak_kb"
    return arms["rustc"][key], arms["bustc"][key]


def _fit(points, basis=None):
    """peak_kb = intercept + slope_kb_per_klines * lines/1000, and its held-out error.

    The residual is the part that matters: a slope that cannot reproduce the
    largest rung it was not trained on is a fit, and the block says so. `basis`
    names the column the points came from, because two fits over the same rungs
    -- one arm's own `VmHWM` and the whole tree's sampled peak -- are two
    different numbers and a reader has to know which one a slope is.
    """
    pts = [(float(lines), float(peak)) for lines, peak in points if lines and peak]
    refused = None if len(pts) >= 3 else "three rungs are the least a line can be fitted to"
    if refused:
        return {"model": None, "rungs": [int(p[0]) for p in pts], "basis": basis,
                "refused": refused}
    xs = [p[0] / 1000.0 for p in pts]
    ys = [p[1] for p in pts]
    n = len(xs)
    mx, my = sum(xs) / n, sum(ys) / n
    denom = sum((x - mx) ** 2 for x in xs)
    if denom == 0:
        return {"model": None, "rungs": [int(p[0]) for p in pts], "basis": basis,
                "refused": "every rung has the same line count"}
    slope = sum((x - mx) * (y - my) for x, y in zip(xs, ys)) / denom
    out = {"model": "peak_kb = intercept_kb + slope_kb_per_klines * lines_klines",
           "basis": basis,
           "slope_kb_per_klines": round(slope, 2),
           "intercept_kb": round(my - slope * mx, 1),
           "rungs": [int(p[0]) for p in pts]}
    train, held = pts[:-1], pts[-1]
    sub = _fit(train) if len(train) >= 3 else None
    if sub and sub.get("slope_kb_per_klines") is not None:
        predicted = sub["intercept_kb"] + sub["slope_kb_per_klines"] * (held[0] / 1000.0)
        out["held_out"] = {"lines": int(held[0]), "measured_kb": round(held[1], 1),
                           "predicted_kb": round(predicted, 1),
                           "residual_pct": round((predicted - held[1]) / held[1] * 100.0, 2),
                           "trained_on": [int(p[0]) for p in train]}
    # The marginal slope between the two ends, which needs no model at all.
    if len(pts) >= 2:
        (x0, y0), (x1, y1) = pts[0], pts[-1]
        out["marginal_kb_per_klines"] = round((y1 - y0) / ((x1 - x0) / 1000.0), 2)
    return out


def _measured_rungs(rows):
    """Every rung that measured both arms, whatever its paired ratio says.

    A slope and a ratio are different claims. The ratio asks whether the
    difference between the two arms at one size clears the floor; the slope asks
    how one arm's own peak grows against size. A rung whose difference sits
    inside the floor, or goes against bustc, still says exactly where that arm's
    peak was -- so it belongs in the fit, labelled by its ratio, and a run whose
    honest whole-tree peaks put bustc above rustc must still publish its slopes.
    """
    kept = []
    for row in rows:
        if row["status"] != "measured":
            continue
        if row.get("kind") == "crate":
            # A real crate is one crate at its own size, not a point on a generated
            # ladder: it carries whatever its own source does, and a fit through it and
            # a fixture would be a slope between two shapes. It is a row, not a rung.
            continue
        arms = row["arms"]
        if not (arms["rustc"].get("median_kb") and arms["bustc"].get("median_kb")):
            continue
        kept.append(row)
    return sorted(kept, key=lambda r: r["lines"])


def _page_reps(peaks):
    """Every rep's page reading, the reps that produced none, and how far the rest sat from the peak.

    The ratio this feeds is paired rep i to rep i, so **every** rep that produced a
    reading belongs in it. It used to keep only the reps within two scaled MADs of the
    arm's best and hand the survivors to `ratio_of`, and on a 2-vCPU box that band threw
    away 4 of 5 `rustc` reps at `tier:10k` (222,996 / 223,116 / 221,604 / 227,708 /
    217,632 kB against a 4,128 kB band), leaving `own_ratio` refusing for "fewer than two
    paired reps" while a whole sweep's memory row read `unmeasured`. That is the sampler
    choosing the sample: the run-to-run spread the band screened for is exactly the noise
    the paired ratio is built to absorb, and the peer arm is measured in the same rounds.

    A rep with **no** reading is a different thing and is not a sample at all: `missing`
    counts those, and `gate` fails the run on one rather than taking the ratio over the
    reps that happened to land. `low` is a description of the spread -- reps more than a
    band under the best -- and is never subtracted from the series.
    """
    readonly = [v for v in peaks if v]
    missing = len(peaks) - len(readonly)
    if not readonly:
        return {"process_rss_observed": [], "process_rss_missing_reps": missing,
                "process_rss_peak_kb": None, "process_rss_low_reps": [],
                "process_rss_band_kb": None}
    best = max(readonly)
    # A floor under the band, because two scaled MADs of a tightly clustered arm is
    # smaller than the between-rep difference: a 1.6 MB near-tie is not a miss.
    band = max(512.0, 2 * _mad_scaled(readonly))
    return {"process_rss_observed": readonly,
            "process_rss_missing_reps": missing,
            "process_rss_peak_kb": best,
            "process_rss_low_reps": [v for v in readonly if v < best - band],
            "process_rss_band_kb": round(band, 1)}


def _classes_at_median(kept):
    """The mapping classes of the rep whose page peak is the arm's median."""
    rows = [r for r in kept if r.get("process_rss_kb") and r.get("process_rss_classes")]
    if not rows:
        return None
    rows.sort(key=lambda r: r["process_rss_kb"])
    return rows[len(rows) // 2]["process_rss_classes"]


def _image_at_median(kept):
    """The blocks-entered row of the rep whose page peak is the arm's median."""
    rows = [r for r in kept if r.get("process_rss_kb") and r.get("process_image")]
    if not rows:
        return None
    rows.sort(key=lambda r: r["process_rss_kb"])
    return rows[len(rows) // 2]["process_image"]


def _peak_evidence_at_median(kept):
    """Blocks and faults of the rep whose page peak is the arm's median."""
    rows = [r for r in kept if r.get("process_rss_kb")]
    if not rows:
        return None
    rows.sort(key=lambda r: r["process_rss_kb"])
    mid = rows[len(rows) // 2]
    return {"image": mid.get("process_image"), "faults": mid.get("process_peak_faults"),
            "minflt_exit": mid.get("process_minflt")}


def _process_median_kb(arm):
    """The arm's own `VmHWM` median, kB: one exact high-water per process."""
    return _median(arm.get("process_peak_kb") or [])


def _page_median_kb(arm):
    """The arm's page-table resident peak, kB: `smaps_rollup`'s Rss at its highest.

    This is the basis the bar is judged on. An artifact measured before it existed has
    no series, and falls back to the water mark rather than rendering an absence as a
    number -- the row says which one it carries either way.
    """
    return _median(arm.get("process_rss_kb") or []) or _process_median_kb(arm)


def scaling(rows):
    """Ratio against size, and how much each arm's peak grows per 1k lines.

    Two fits, and neither is substituted for the other. `fits` is each arm's own
    `VmHWM`, the compiler's own high-water: exact, monotone, and blind to whether
    a child happened to be alive during a poll. `tree_fits` is the whole-tree
    sampled peak, which now that the sampler walks every thread's children
    includes the backend `bustc` spawns. The series keeps the tree peaks the
    ratios are taken on, and each row carries its ratio and whether that ratio
    cleared the noise floor, so an unclaimable ratio is a labelled row rather
    than a reason to publish no slope at all.
    """
    measured = _measured_rungs(rows)
    if len(measured) < 3:
        return {"rungs": len(measured),
                "refused": "fewer than three measured rungs: a slope and its held-out "
                           "residual need three"}
    series = []
    for row in measured:
        attribution = row.get("attribution") or {}
        ratio = row.get("ratio") or {}
        series.append({
            "input": row["input"], "lines": row["lines"],
            "basis": row.get("basis"),
            "ratio": ratio.get("value"),
            "ratio_claimable": bool(ratio.get("claimable")),
            "ratio_resolved": bool(ratio.get("resolved", ratio.get("claimable"))),
            "ratio_refused": ratio.get("refused"),
            "rustc_kb": row["arms"]["rustc"]["median_kb"],
            "bustc_kb": row["arms"]["bustc"]["median_kb"],
            "rustc_process_kb": _page_median_kb(row["arms"]["rustc"]),
            "bustc_process_kb": _page_median_kb(row["arms"]["bustc"]),
            # The tree peak minus the compiler's own peak: memory resident in the
            # processes the compiler runs. It is why the two fits differ, and why
            # a whole-tree ratio can sit against bustc while its own peak is far
            # below rustc's.
            "bustc_children_kb": max(0, row["arms"]["bustc"]["median_kb"]
                                     - _process_median_kb(row["arms"]["bustc"])),
            "rustc_children_kb": max(0, row["arms"]["rustc"]["median_kb"]
                                     - _process_median_kb(row["arms"]["rustc"])),
            "peak_phase": attribution.get("peak_phase"),
            "arenas_bytes_total": attribution.get("arenas_bytes_total"),
            "arenas_share_of_peak": attribution.get("arenas_share_of_peak"),
        })
    bustc_process = _fit([(s["lines"], s["bustc_process_kb"]) for s in series],
                         basis="process_peak_kb (VmHWM)")
    rustc_process = _fit([(s["lines"], s["rustc_process_kb"]) for s in series],
                         basis="process_peak_kb (VmHWM)")
    bustc_tree = _fit([(s["lines"], s["bustc_kb"]) for s in series],
                      basis="tree_peak_kb (whole tree, 10 ms)")
    rustc_tree = _fit([(s["lines"], s["rustc_kb"]) for s in series],
                      basis="tree_peak_kb (whole tree, 10 ms)")
    ratios = [s["ratio"] for s in series]
    out = {
        "rungs": len(measured),
        "series": series,
        "fits": {"bustc": bustc_process, "rustc": rustc_process},
        "tree_fits": {"bustc": bustc_tree, "rustc": rustc_tree},
        "claimable_ratios": len([s for s in series if s["ratio_claimable"]]),
        "resolved_ratios": len([s for s in series if s["ratio_resolved"]]),
        "ratio_first": ratios[0], "ratio_last": ratios[-1],
    }
    if all(r is not None for r in ratios):
        out["direction"] = ("falls" if ratios[-1] < ratios[0] else
                            "holds" if abs(ratios[-1] - ratios[0]) < 0.05 * ratios[0]
                            else "rises")
    b_marg = bustc_process.get("marginal_kb_per_klines")
    r_marg = rustc_process.get("marginal_kb_per_klines")
    if b_marg and r_marg:
        out["marginal_ratio"] = round(b_marg / r_marg, 2)
        out["verdict"] = (
            "%d of %d rungs cleared the noise floor (%s to %s on the whole-tree peaks): "
            "bustc's own peak grows %.0f kB per 1k lines against rustc's %.0f over %d rungs, "
            "so its marginal memory per line is %.2fx rustc's"
            % (out["claimable_ratios"], len(series),
               "-" if ratios[0] is None else "%.2fx" % ratios[0],
               "-" if ratios[-1] is None else "%.2fx" % ratios[-1],
               b_marg, r_marg, len(series), out["marginal_ratio"]))
    return out


def gate(rows):
    """Every input measured, refused with a diagnostic, or stopped at a named wall."""
    problems = []
    if not rows:
        return ["no input resolved: nothing was measured"]
    for row in rows:
        tag = row["input"]
        if row["status"] == "failed":
            problems.append("%s: rustc did not compile the input, so there is no "
                            "reference side to measure against: %s"
                            % (tag, (row["arms"]["bustc"]["exits"])))
        elif row["status"] == "budget":
            problems.append("%s: the wall budget ran out before this input finished" % tag)
        elif row["status"] == "timeout":
            # A named stop, not silence: this harness killed the compile at its
            # wall and recorded the wall and the peak it had reached. That is a
            # diagnostic ("the rung is too slow for this wall"), and the run says
            # so -- but a timeout row that arrived without a wall to name is the
            # instrument losing the fact it exists to record.
            if not (row.get("timeout") or {}).get("wall_ms"):
                problems.append("%s: reported as a timeout with no wall recorded" % tag)
        elif row["status"] == "refused":
            stop = row["refused"]
            if not stop.get("first_error"):
                if stop.get("signal") in OUTSIDE_KILLS:
                    # The kernel's word is a diagnostic: something outside this
                    # harness killed the compile, with no chance to print. The row
                    # names the signal and the peak, which is what a person needs
                    # to tell an OOM kill from a compiler that gave up.
                    pass
                elif stop.get("signal"):
                    problems.append("%s: bustc died on %s (exit %s) at %s MB: a crash is "
                                    "not a refusal%s"
                                    % (tag, stop["signal"], stop.get("exit"),
                                       stop.get("peak_before_refusal_mb"),
                                       (", first stderr line %r" % stop["first_stderr_line"])
                                       if stop.get("first_stderr_line") else ""))
                elif stop.get("first_stderr_line"):
                    problems.append("%s: bustc exited %s without an error line; first "
                                    "stderr line %r: a death with no diagnostic is a "
                                    "failure, not a refusal"
                                    % (tag, stop.get("exit"), stop["first_stderr_line"]))
                else:
                    problems.append("%s: bustc exited %s and printed no diagnostic: a "
                                    "compiler that dies silently neither measured nor "
                                    "refused" % (tag, stop.get("exit")))
        elif row["status"] == "measured":
            for name in ("rustc", "bustc"):
                arm = row["arms"][name]
                # The floor judges the compiler's OWN peak, the child's `VmHWM`
                # readings. Not `peak_kb`: that is the tree peak when there is one
                # and `process_peak_kb` otherwise, and `process_peak_kb` falls back
                # to `ru_maxrss`, whose floor is this harness's resident set at
                # fork. Such a number is always large enough to pass, so it can
                # never show that a compiler ran -- and a row that carries no reading
                # of the child's own peak has nothing a ratio could have been taken
                # from, whatever its exit status says.
                own = [p for p in (arm.get("process_hwm_kb") or []) if p]
                if not own:
                    # The exits are printed beside it because they are the evidence:
                    # a process that exited 0 did run, and was gone before it could
                    # be read -- which is why this says "not a measurement" and not
                    # "did not run".
                    problems.append("%s/%s: none of the %d reps read the compiler's own "
                                    "peak (exits %r), so this row is not a measurement"
                                    % (tag, name, arm.get("reps") or 0, arm.get("exits")))
                elif min(own) < MIN_PEAK_KB:
                    problems.append("%s/%s: the compiler's own peak %r kB is under the %d kB "
                                    "floor: a rep that small was read before it finished "
                                    "starting, so the row has no clean measurement"
                                    % (tag, name, own, MIN_PEAK_KB))
                # The bar is judged on the page-table peak, and that reading is the one a
                # rep can lose: it is taken from a frozen `smaps_rollup` on a rising
                # water mark, and a rep whose read never landed contributes nothing. A
                # ratio over the reps that did land is a ratio over a narrower sample
                # than the run -- and a narrower sample is how a row reads `unmeasured`
                # (or worse, misses) without anyone noticing -- so a lost reading fails
                # the run instead of shrinking it.
                missing = int(arm.get("process_rss_missing_reps") or 0)
                if missing:
                    problems.append("%s/%s: %d of %d reps produced no page reading (the "
                                    "frozen `smaps_rollup` never landed), so the own-basis "
                                    "ratio would be paired over a narrower sample than the "
                                    "run: a rep that was not read is a failed measurement, "
                                    "not a smaller one (page readings %r kB)"
                                    % (tag, name, missing,
                                       arm.get("reps") or len(arm.get("process_rss_observed") or [])
                                       + missing, arm.get("process_rss_observed")))
    return problems


def summary_of(rows):
    measured = [r for r in rows if r["status"] == "measured"]
    # The bar is a compiler bar, so the verdict reads the compiler's own peak and
    # never the tree a linker grew. `tree_ten_x` on each row carries the other one.
    claimable = [r for r in measured if (r.get("own_ratio") or {}).get("claimable")]
    resolved = [r for r in measured if (r.get("own_ratio") or {})
                and r["own_ratio"].get("resolved", r["own_ratio"]["claimable"])]
    refused = [r for r in rows if r["status"] == "refused"]
    timed_out = [r for r in rows if r["status"] == "timeout"]
    met = [r for r in claimable if r["own_ratio"]["value"] >= BAR]
    if claimable and len(met) == len(claimable):
        verdict = "met"
    elif resolved:
        verdict = "missed"
    else:
        verdict = "unmeasurable"
    if not measured:
        detail = ("no input was measured: %d stopped at the input wall and %d were "
                  "refused, so there is no head-to-head ratio to read"
                  % (len(timed_out), len(refused)))
    elif not resolved:
        detail = "no measured ratio cleared the noise floor"
    elif len(met) != len(claimable):
        detail = ("%d of %d resolved rows are in bustc's favour and at or above %gx on the "
                  "compiler's own peak; the rest resolved with bustc's own peak at or above "
                  "rustc's" % (len(met), len(claimable), BAR))
    else:
        detail = ("%d of %d claimable rows at or above %gx on the compiler's own peak"
                  % (len(met), len(claimable), BAR))
    return {
        "inputs": len(rows), "measured": len(measured), "claimable": len(claimable),
        "resolved": len(resolved),
        "refused": len(refused), "timed_out": len(timed_out),
        "failed": len([r for r in rows if r["status"] == "failed"]),
        "bar": BAR,
        "basis": "process",
        "ten_x": verdict,
        "detail": detail,
        "wall_gated": False,
        "time_published": False,
    }


def _scaling_lines(payload):
    """The ratio-against-size block: rows, slopes, and what the extra run saw."""
    s = payload.get("scaling")
    if not s:
        return []
    lines = []
    if s.get("refused"):
        lines += ["", "**scaling**: %s" % s["refused"]]
        return lines
    lines += ["", "#### ratio against size (one shape, language narrowed to what bustc compiles)", "",
              "| lines | ratio | claimable | rustc tree | bustc tree | bustc's own page peak | "
              "children bustc/rustc | peak phase | arenas, share of peak |",
              "|---:|---:|---|---:|---:|---:|---|---|---:|"]
    for row in s["series"]:
        arenas = row.get("arenas_bytes_total")
        share = row.get("arenas_share_of_peak")
        ratio = row.get("ratio")
        claim = ("yes" if row.get("ratio_claimable") else
                 "resolved" if row.get("ratio_resolved") else "inside floor")
        lines.append("| %d | %s | %s | %.1f MB | %.1f MB | %.1f MB | %.1f / %.1f MB | %s | %s |"
                     % (row["lines"], "-" if ratio is None else "%.2fx" % ratio, claim,
                        row["rustc_kb"] / 1000.0, row["bustc_kb"] / 1000.0,
                        (row.get("bustc_process_kb") or 0) / 1000.0,
                        (row.get("bustc_children_kb") or 0) / 1000.0,
                        (row.get("rustc_children_kb") or 0) / 1000.0,
                        row.get("peak_phase") or "-",
                        "-" if not arenas else "%.1f MB, %.0f%%"
                        % (arenas / 1e6, 100.0 * (share or 0))))
    lines.append("")
    lines.append("A ratio marked `resolved` is bigger than the run-to-run floor and goes "
                 "against bustc; only `yes` rows count toward the 10x bar. The slopes below "
                 "are fits over every measured rung, claimable ratio or not.")
    for label, fits in (("own peak (VmHWM)", s.get("fits") or {}),
                        ("whole tree (10 ms sample)", s.get("tree_fits") or {})):
        for arm in ("bustc", "rustc"):
            fit = fits.get(arm) or {}
            if fit.get("slope_kb_per_klines") is None:
                lines += ["", "%s %s: %s" % (label, arm, fit.get("refused") or "no fit")]
                continue
            held = fit.get("held_out") or {}
            lines += ["", "%s %s: %s kB per 1k lines (marginal %s kB), intercept %s kB%s"
                      % (label, arm, fit["slope_kb_per_klines"],
                         fit.get("marginal_kb_per_klines"), fit["intercept_kb"],
                         "; held-out %d-line rung predicted %s kB against %s kB measured "
                         "(%.2f%%)" % (held["lines"], held["predicted_kb"],
                                       held["measured_kb"], held["residual_pct"])
                         if held else "")]
    if s.get("verdict"):
        lines += ["", s["verdict"]]
    return lines


def _stop_line(row):
    """How an arm stopped, in one line: the wall it hit, the signal, or its words.

    Shared by the rendered summary and the text report so the two surfaces cannot
    say different things about one row. A row that ends without a measurement is
    never blank: it names a wall, a signal, or the text the compiler printed.
    """
    if row["status"] == "timeout":
        t = row.get("timeout") or {}
        return ("still compiling at the %d s input wall, killed with nothing printed, "
                "peak before the kill %s MB"
                % (round((t.get("wall_ms") or 0) / 1000.0), t.get("peak_before_timeout_mb")))
    r = row.get("refused") or {}
    peak = r.get("peak_before_refusal_mb")
    if r.get("first_error"):
        return "%s (errors %d, stopped after %s MB, not a peak)" % (
            r["first_error"], r.get("errors", 0), peak)
    if r.get("signal"):
        return ("%s (exit %s) after %.0f s and %s MB, nothing printed%s"
                % (r["signal"], r.get("exit"), (r.get("wall_ms") or 0) / 1000.0, peak,
                   "; first stderr line %r" % r["first_stderr_line"]
                   if r.get("first_stderr_line") else ""))
    if r.get("first_stderr_line"):
        return "exit %s with no error line; first stderr line %r (stopped after %s MB)" % (
            r.get("exit"), r["first_stderr_line"], peak)
    return "no diagnostic (exit %s, errors 0, stopped after %s MB, not a peak)" % (
        r.get("exit"), peak)


def render(payload):
    s = payload.get("summary") or {}
    rows = payload.get("rows") or []
    lines = ["### head to head: bustc against rustc, peak memory", ""]
    noise = (payload.get("host") or {}).get("noise") or {}
    lines.append("host %s, noise.level `%s`, can_claim_differences `%s`, reps %s "
                 "(+%s warmup), one argv both arms."
                 % ((payload.get("host") or {}).get("hostname"),
                    noise.get("level"),
                    "true" if noise.get("can_claim_differences") else "false",
                    payload.get("reps"), payload.get("warmup")))
    # A ratio is a claim against a binary and a reference. The block said neither, so
    # the same tree read two different numbers on two hosts with nothing in the table to
    # say which compiler produced each -- the md5 is the identity every report quotes,
    # and the rustc version is what an own ratio is a multiple of.
    host = payload.get("host") or {}
    if host.get("transparent_hugepage") or host.get("page_probe_kb"):
        huge = host.get("transparent_hugepage") or {}
        lines.append("")
        lines.append("kernel %s, transparent_hugepage `%s` (`defrag` `%s`), a fixed 4 MiB "
                     "allocation costs %s kB of RSS."
                     % (host.get("kernel") or "unrecorded",
                        huge.get("enabled") or "unexposed", huge.get("defrag") or "unexposed",
                        host.get("page_probe_kb") if host.get("page_probe_kb") is not None
                        else "-"))
    # The number discipline half of the 10x block, printed with the row rather than
    # argued beside it: two hosts measured `hello` at 9.77x and 10.70x on the same
    # tree within an hour, and neither was wrong -- they were different claims. A
    # row that does not say which class it belongs to invites the comparison that
    # produces a false P0, in either direction.
    lines.append("")
    lines.append("**a ratio is a claim about this host class, this reference and this "
                 "binary** -- %s threads of %s, and the rustc peak printed beside it in the "
                 "table is the other half of every ratio here. A ratio from another host "
                 "class is a different claim, not a competing measurement of this one."
                 % (host.get("threads") or "unrecorded", host.get("cpu") or "an unrecorded CPU"))
    bustc_arm = payload.get("bustc") or {}
    if bustc_arm.get("md5") or bustc_arm.get("path"):
        lines.append("")
        lines.append("bustc `%s` at %s; reference %s."
                     % (bustc_arm.get("md5") or "-", bustc_arm.get("path") or "-",
                        ((payload.get("rustc") or {}).get("vV") or "an unrecorded rustc")
                        .splitlines()[0].strip() if (payload.get("rustc") or {}).get("vV")
                        else "an unrecorded rustc"))
    # A ratio is a claim against one binary. The bar's denominator is the graded pin, and
    # the gate toolchain's reading of the same row is worth up to 15% of it at the larger
    # rungs -- so both are named here, with the versions on their faces.
    reference = payload.get("reference") or {}
    canon_ref, alt_ref = reference.get("canonical") or {}, reference.get("alt") or {}
    canon_name = reference_name(canon_ref) or reference_name(payload.get("rustc")) or "rustc"
    # Named from the binary that was resolved, never from the default: a sweep that ran
    # another gate toolchain, or asked for none, must not be labelled with this one.
    alt_name = reference_name(alt_ref) or "the gate toolchain"
    if reference or alt_ref:
        lines.append("the bar's denominator is **%s** (the graded pin); **%s** is published "
                     "beside every ratio as the gate toolchain's reading of the same row, and "
                     "measures one reference arm per rep more than the canonical sweep."
                     % (canon_name, alt_name))
    lines.append("")
    # The cells a reader judges must be the quantity the ratio beside them was taken
    # from. This header used to say `rustc peak | bustc peak` while both cells carried
    # the whole-tree median, so an own ratio sat beside two tree numbers and a bystander
    # deciding whether a row straddled the bar read a range that did not bracket the
    # figure next to it. Both bases are printed now, each under its own name.
    lines.append("| input | lines | rustc own (page, VmHWM) | bustc own (page, VmHWM) "
                 "| ratio (own), %s | spread of paired ratios | bustc text blocks, faults "
                 "| tree ratio | tree rustc, bustc | status | ratio (own), %s |"
                 % (canon_name, alt_name))
    lines.append("|---|---:|---:|---:|---:|---|---:|---:|---:|---|---:|")
    for row in rows:
        own_basis = row.get("own_ratio") is not None
        rustc_arm, bustc_arm = row["arms"]["rustc"], row["arms"]["bustc"]
        partial = bustc_arm.get("partial")
        def own_cell(arm):
            page = arm.get("process_rss_median_mb")
            hwm = arm.get("process_median_mb")
            if page is None and hwm is None:
                return "-"
            if page is None:
                return "%.1f MB" % hwm
            return "%.1f MB / %s" % (page, "-" if hwm is None else "%.1f MB" % hwm)

        rr = own_cell(rustc_arm) if own_basis else rustc_arm.get("median_mb")
        bb = None if partial else (own_cell(bustc_arm) if own_basis else bustc_arm.get("median_mb"))
        rt = rustc_arm.get("median_mb")
        bt = None if partial else bustc_arm.get("median_mb")
        ratio = (row.get("own_ratio") or row.get("ratio") or {}).get("value")
        rng = (row.get("own_ratio") or row.get("ratio") or {}).get("range")
        tree = (row.get("ratio") or {}).get("value")
        status = row["status"]
        if status in ("refused", "timeout"):
            status = ("%s: %s" % (status, _stop_line(row))).replace("|", "/")
            status = status[:100] + "..." if len(status) > 100 else status
        elif ratio is None:
            status = "unmeasured"
        tree_cells = "%s, %s" % ("-" if not rt else "%.1f MB" % rt, "-" if not bt else "%.1f MB" % bt)
        lines.append("| %s | %d | %s | %s | %s | %s | %s | %s | %s | %s | %s |"
                     % (row["input"], row["lines"],
                        "-" if rr is None else (rr if isinstance(rr, str) else "%.1f MB" % rr),
                        "-" if bb is None else (bb if isinstance(bb, str) else "%.1f MB" % bb),
                        "-" if not ratio else "%.2fx" % ratio,
                        "-" if not rng else "%.2f-%.2f" % tuple(rng),
                        _blocks_cell(bustc_arm) if not partial else "-",
                        "-" if not tree else "%.2fx" % tree,
                        tree_cells,
                        status,
                        _alt_cell(row)))
    lines.extend(_scaling_lines(payload))
    lines.extend(_aa_lines(payload))
    lines.append("")
    if s.get("ten_x"):
        lines.append("**%s**: %s. No time ratio is published: %s."
                     % (s.get("ten_x"), s.get("detail"), time_refusal()["refused"]))
    if payload.get("error") and not rows:
        lines.append("")
        lines.append("**error** %s" % payload["error"])
    lines.append("")
    return "\n".join(lines)


def _alt_cell(row):
    """The same row against the gate toolchain, or why that reading is not there."""
    alt = row.get("alt")
    if alt is None:
        return "-"
    ratio = (alt.get("own_ratio") or {}).get("value")
    if ratio is None:
        return "refused" if alt.get("refused") else "-"
    return "**%.2fx**" % ratio if (alt.get("own_ratio") or {}).get("claimable") else "%.2fx" % ratio


def _blocks_cell(arm):
    """The compiler's own text blocks and the faults that entered them, at the peak.

    Both come from the rep whose page peak is the arm's median, so the pair describes
    one instant. A change's verdict is "it entered N fewer windows", which is a
    statement a ±band on the byte count cannot make.
    """
    ev = arm.get("process_peak_evidence") or {}
    img = ev.get("image") or arm.get("process_image") or {}
    blocks = img.get("own_text_blocks")
    faults = (ev.get("faults") or {}).get("minflt")
    if blocks is None and faults is None:
        return "-"
    return "%s blocks, %s faults" % ("-" if blocks is None else blocks,
                                     "-" if faults is None else int(faults))


def _aa_line(aa):
    """One control, in the terms a delta is argued in: what it read and what it resolves."""
    if aa.get("refused"):
        return "A/A control: not measured -- %s" % aa["refused"]
    line = ("A/A control (same binary twice): %+.1f kB over %d paired reps, floor %.1f kB "
            "-> this session resolves %.1f kB on this rung"
            % (aa["diff_median_kb"], aa["reps"], aa["noise_floor_kb"], aa["resolves_kb"]))
    if not aa.get("holds"):
        line += ("; the host moved one copy against the other by more than its floor, so "
                 "nothing smaller than that reading is attributable")
    return line


def _aa_lines(payload):
    """The A/A block, or [] when the sweep was not asked for a control.

    Printed as its own table rather than folded into the ratio columns: the control is
    not a second measurement of the change, it is the floor under any claim about the
    change, and a reader comparing this row to another host's needs to see it.
    """
    rows = [r for r in (payload.get("rows") or []) if r.get("aa")]
    if not rows:
        return []
    lines = ["", "#### A/A control: the same binary as both arms", "",
             "| input | paired reps | what it read | floor | this session resolves |",
             "|---|---:|---:|---:|---:|"]
    for row in rows:
        aa = row["aa"]
        if aa.get("refused"):
            lines.append("| %s | %s | - | - | %s |"
                         % (row["input"], aa.get("reps") or 0, aa["refused"]))
            continue
        lines.append("| %s | %d | %+.1f kB | %s kB | %s kB%s |"
                     % (row["input"], aa["reps"], aa["diff_median_kb"],
                        aa["noise_floor_kb"], aa["resolves_kb"],
                        "" if aa.get("holds") else " (outside its floor)"))
    lines.append("")
    lines.append("One binary spawned twice per round, alternating which copy goes first, "
                 "paired copy to copy rep to rep. `what it read` is the difference two runs "
                 "of one compiler left; a change smaller than `this session resolves` is the "
                 "instrument on this host, not the change.")
    return lines


def _text(payload):
    out = []
    if payload.get("error") and not payload.get("rows"):
        return "error: %s" % payload["error"]
    for row in payload.get("rows") or []:
        rr, bb = row["arms"]["rustc"], row["arms"]["bustc"]
        own = (row.get("own_ratio") or {}).get("value")
        tree = (row.get("ratio") or {}).get("value")
        alt_ref = (row.get("alt") or {}).get("reference") or {}
        alt_own = ((row.get("alt") or {}).get("own_ratio") or {}).get("value")
        bustc_cell = "-" if bb.get("partial") or not bb.get("median_mb") else "%.1f" % bb["median_mb"]
        cpu = (row.get("cpu_ratio") or {}).get("value")
        wall = (row.get("wall_ratio") or {}).get("value")
        out.append("%-14s %7d lines  rustc %8s MB  bustc %8s MB  own %s  tree %s  "
                   "alt %s  cpu %s  wall %s  %s  %s"
                   % (row["input"], row["lines"],
                      "-" if not rr.get("median_mb") else "%.1f" % rr["median_mb"],
                      bustc_cell, "-" if not own else "%.2fx" % own,
                      "-" if not tree else "%.2fx" % tree,
                      "-" if not alt_own else "%.2fx" % alt_own,
                      "-" if not cpu else "%.2fx" % cpu,
                      "-" if not wall else "%.2fx" % wall, _blocks_cell(bb), row["status"]))
        alt = row.get("alt") or {}
        if alt and alt.get("refused"):
            out.append("               %s: %s"
                       % (reference_name(alt_ref) or "alt reference", alt["refused"]))
        if row["status"] in ("refused", "timeout"):
            out.append("               %s: %s" % (row["status"], _stop_line(row)))
        elif (row.get("own_ratio") or {}).get("refused"):
            out.append("               own ratio refused: %s" % row["own_ratio"]["refused"])
        aa = row.get("aa")
        if aa:
            out.append("               %s" % _aa_line(aa))
        if (row.get("ratio") or {}).get("refused") and (row.get("ratio") or {}).get("resolved"):
            out.append("               tree ratio refused: %s" % row["ratio"]["refused"])
    s = payload.get("summary") or {}
    out.append("%s: %s" % (s.get("ten_x"), s.get("detail")))
    out.append("cpu/wall: not published -- %s" % time_refusal()["refused"])
    scaling = payload.get("scaling")
    if scaling and not scaling.get("refused"):
        out.append("")
        for row in scaling["series"]:
            ratio = row.get("ratio")
            claim = ("claimable" if row.get("ratio_claimable") else
                     "resolved, against bustc" if row.get("ratio_resolved") else
                     "inside the floor")
            out.append("%7d lines  ratio %5s  rustc %7s MB  bustc %7s MB  peak phase %s  arenas %s"
                       % (row["lines"], "-" if ratio is None else "%.2fx" % ratio,
                          "%.1f" % (row["rustc_kb"] / 1000.0),
                          "%.1f" % (row["bustc_kb"] / 1000.0), row.get("peak_phase") or "-",
                          "-" if not row.get("arenas_bytes_total")
                          else "%.1f MB (%.0f%%)" % (row["arenas_bytes_total"] / 1e6,
                                                     100.0 * (row.get("arenas_share_of_peak") or 0))))
            out.append("               ratio %s; rustc's own peak %.1f MB, bustc's %.1f MB"
                       % (claim, (row.get("rustc_process_kb") or 0) / 1000.0,
                          (row.get("bustc_process_kb") or 0) / 1000.0))
        for label, fits in (("own peak", scaling.get("fits") or {}),
                            ("tree", scaling.get("tree_fits") or {})):
            for arm in ("bustc", "rustc"):
                fit = fits.get(arm) or {}
                if fit.get("slope_kb_per_klines") is not None:
                    out.append("%-5s %-9s %s kB per 1k lines (marginal %s), intercept %s kB"
                               % (arm, label, fit["slope_kb_per_klines"],
                                  fit.get("marginal_kb_per_klines"), fit["intercept_kb"]))
        if scaling.get("verdict"):
            out.append(scaling["verdict"])
    elif scaling and scaling.get("refused"):
        out.append("scaling: %s" % scaling["refused"])
    return "\n".join(out)


def main(argv=None):
    ap = argparse.ArgumentParser(prog="head_to_head", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--tiers", default=DEFAULT_TIERS,
                    help="comma-separated tier names from fixtures/tiers.json; empty to skip")
    ap.add_argument("--bins", default=DEFAULT_BINS,
                    help="comma-separated binary rungs, by name (`hello`) or by source path; "
                         "empty to skip")
    ap.add_argument("--portable", default=DEFAULT_PORTABLE,
                    help="comma-separated line counts for portable crates; empty to skip")
    ap.add_argument("--crates", default=DEFAULT_CRATES,
                    help="comma-separated real crates, at their own size, from the pinned "
                         "sources in CRATE_SOURCES (`unicode-ident`); empty to skip")
    ap.add_argument("--reps", type=int, default=3, help="measured reps per arm (default 3)")
    ap.add_argument("--warmup", type=int, default=1, help="warmup reps per arm (default 1)")
    ap.add_argument("--bustc", required=True,
                    help="the compiler under test, by absolute path: there is no default, "
                         "because a silent one published a debug build as the sweep")
    ap.add_argument("--rustc", default=DEFAULT_RUSTC,
                    help="the bar's denominator: the reference compiler every ratio is taken "
                         "against, as a path, a rustup channel (default `%s`, the graded class's "
                         "pin and the compiler the record's published rows were taken on), or a "
                         "name on `PATH`. A channel that is not installed is an error, never a "
                         "silent substitute" % DEFAULT_RUSTC)
    ap.add_argument("--rustc-alt", default=DEFAULT_RUSTC_ALT,
                    help="the second reference compiler, published beside the canonical one as "
                         "`alt` on every row with its own `-vV` and md5 (default `%s`, the "
                         "toolchain `--gate` runs). It is measured in the same rounds, so the "
                         "sweep costs one more rustc run per rep and `bustc` is unchanged; a "
                         "reference that will not resolve or measure is recorded as `refused` "
                         "and never replaces the canonical reading. Empty string skips it"
                         % DEFAULT_RUSTC_ALT)
    # Under `memory/`, which is gitignored: a local run never dirties the tree, and
    # it lands where the CI lane puts it.
    ap.add_argument("--out", default="memory/head-to-head")
    ap.add_argument("--attribution", action="store_true",
                    help="one extra bustc run per rung for BUSTY_PHASE_STAMPS and --print=busty-memory")
    ap.add_argument("--aa", action="store_true",
                    help="the A/A control: the same binary as both arms, paired rep to rep, on "
                         "every rung that measured, so this session says what it can resolve")
    ap.add_argument("--budget-s", type=float, default=1800,
                    help="wall for the whole sweep, seconds (default 1800)")
    # One compile's wall, separate from the sweep's budget. They were one number,
    # so the first rung slow enough to hang spent the whole sweep's wall and every
    # later rung came back `budget`: the 100k tier did exactly that on master.
    ap.add_argument("--input-timeout", type=float, default=None,
                    help="wall for one compiler run, seconds (default: --budget-s)")
    ap.add_argument("--text", action="store_true", help="human-readable lines")
    ap.add_argument("--compact", action="store_true", help="one JSON line")
    args = ap.parse_args(argv)

    out_dir = os.path.join(ROOT, args.out)
    os.makedirs(out_dir, exist_ok=True)

    def finish(payload, code):
        util.write_json(os.path.join(out_dir, "head-to-head.json"), payload)
        with open(os.path.join(out_dir, "summary.md"), "w") as f:
            f.write(render(payload))
        if args.text:
            print(_text(payload))
        elif args.compact:
            print(json.dumps(payload, separators=(",", ":")))
        else:
            json.dump(payload, sys.stdout, indent=2)
            sys.stdout.write("\n")
        sys.exit(code)

    if not os.path.isfile(args.bustc):
        finish({"ok": False, "error": "no bustc at %s: build it with (cd compiler && cargo "
                                      "build -p busty-driver --bin bustc)" % args.bustc,
                "measured": 0}, 4)

    # Both denominators, resolved to one binary each, before anything is measured. The
    # canonical one is the bar's: a sweep that cannot name the compiler its ratios are
    # multiples of publishes nothing, which is the same rule `--bustc` already follows.
    canonical = resolve_rustc(args.rustc)
    if not canonical["resolved"]:
        finish({"ok": False, "measured": 0, "reference": {"canonical": canonical},
                "error": "no reference compiler: the bar's denominator is %s and %s"
                         % (args.rustc, canonical.get("refused") or "it did not resolve")}, 2)
    second = resolve_rustc(args.rustc_alt) if (args.rustc_alt or "").strip() else None

    deadline = time.time() + args.budget_s
    entries = []
    try:
        tiers = [t.strip() for t in (args.tiers or "").split(",") if t.strip()]
        portable = [p.strip() for p in (args.portable or "").split(",") if p.strip()]
        bins = [b.strip() for b in (args.bins or "").split(",") if b.strip()]
        crates = [c.strip() for c in (args.crates or "").split(",") if c.strip()]
        entries += bin_inputs(bins)
        entries += tier_inputs(tiers)
        entries += portable_inputs(portable, out_dir)
        entries += crate_inputs(crates, out_dir)
    except SystemExit as exc:
        if isinstance(exc.code, str):
            finish({"ok": False, "error": exc.code, "measured": 0}, 2)
        raise
    if not entries:
        finish({"ok": False, "error": "no input requested: nothing would be measured",
                "measured": 0}, 2)

    info = host.host_info()
    noise_before = host.noise()
    input_timeout = max(60.0, args.input_timeout if args.input_timeout else args.budget_s)
    rows = measure(entries, os.path.abspath(args.bustc), args.reps, args.warmup, out_dir,
                   timeout=input_timeout, budget=args.budget_s, deadline=deadline,
                   attribute=args.attribution, aa=args.aa, rustc=canonical["path"], alt=second)
    noise_after = host.noise()
    binary = identity.binary_identity(args.bustc, ROOT)
    problems = gate(rows)
    if binary and binary.get("stale"):
        # Kept beside the rows rather than raised: the artifact is still written, so a
        # reader sees the peaks this binary produced and the sentence saying which tree
        # they are not about.
        problems.append(
            "the compiler is older than the tree it is being read as: %s was written %s "
            "and the newest source is %s, so this sweep measured a binary this tree did "
            "not produce. Rebuild, then measure again"
            % (binary.get("path"), binary.get("written"), binary.get("newest_source")))
    if any(row["status"] == "budget" for row in rows):
        finish({"ok": False, "error": "the wall budget ran out", "rows": rows,
                "summary": summary_of(rows), "measured": len(rows)}, 3)

    summary = summary_of(rows)
    payload = {
        "ok": not problems,
        "error": problems[0] if len(problems) == 1 else (problems or None),
        "measured": summary["claimable"],
        # The tree this row is about, beside the binary it measured. Until this existed
        # no memory artifact in this repository named a commit, so a row could be tied
        # to its tree only by the report that quoted it -- which is why the published
        # row could not be cited. `check_bar.py` refuses to publish a row without it.
        **identity.head_record(ROOT),
        # The binary this row is about, and whether the tree holds a source newer than
        # it: `written`, `newest_source` and `stale` come from `harness.core.identity`,
        # the same record the corpus gate names a verdict by. A stale binary is a
        # different compiler, so it is a problem here and a refusal in `check_bar.py`
        # rather than a footnote -- the peak of a binary nobody built from this tree is
        # not a number about this tree.
        "bustc": dict({"path": os.path.abspath(args.bustc),
                       "sha256": _sha256_file(os.path.abspath(args.bustc)),
                       "md5": _md5_file(os.path.abspath(args.bustc)),
                       "profile": profile_of(args.bustc)},
                      **(binary or {})),
        "rustc": _rustc_version(canonical["path"]),
        # Both denominators, each named by the binary it resolved to, its `-vV` and its
        # md5. `rustc` above is the canonical one, kept in the shape every older reader
        # already reads; this block is what says which compiler the ratios are multiples
        # of and what the other one reads.
        "reference": {"canonical": canonical, "alt": second,
                      "rule": "the bar's denominator is the canonical reference; the alt "
                              "reading is published beside it and never replaces it"},
        "host": {"hostname": info.get("hostname"),
                 "cpu": info.get("cpu", {}).get("Model name"),
                 "threads": info.get("threads"),
                 "kernel": info.get("kernel"),
                 "transparent_hugepage": transparent_hugepage(),
                 "page_probe_kb": page_probe_kb(),
                 "noise": {"level": noise_after.get("level"),
                           "can_claim_differences": noise_after.get("claimable"),
                           "flags": noise_after.get("flags"),
                           "load": noise_after.get("load"),
                           "before": {"level": noise_before.get("level"),
                                      "load": noise_before.get("load")}}},
        "instrument": {"peak": "wait4 ru_maxrss (process) and 10 ms tree VmRSS (tree)",
                       "ratio_basis": "tree peak, falling back to ru_maxrss when the tree "
                                      "exited inside one poll interval",
                       "floor": "1.4826 x MAD of the wider arm, carried into ratio space",
                       "pairing": "rep i to rep i, interleaved, order alternates",
                       "aa": ("the same binary as both arms, paired rep to rep, on every rung "
                              "that measured" if args.aa else None)},
        "inputs": entries, "reps": args.reps, "warmup": args.warmup,
        "budget_s": args.budget_s, "input_timeout_s": input_timeout,
        "rows": rows, "summary": summary,
        "scaling": scaling(rows) if args.attribution else None,
        "artifacts": {"json": os.path.join(args.out, "head-to-head.json"),
                      "summary": os.path.join(args.out, "summary.md")},
    }
    finish(payload, 0 if not problems else 2)


def profile_of(path):
    """`debug`, `release`, or None for a binary this repository did not build."""
    match = PROFILE_PATH.search(os.path.abspath(path))
    return match.group(1) if match else None


def _sha256_file(path):
    digest = hashlib.sha256()
    try:
        with open(path, "rb") as f:
            for chunk in iter(lambda: f.read(1 << 20), b""):
                digest.update(chunk)
    except OSError:
        return None
    return digest.hexdigest()


def _md5_file(path):
    """`md5sum` of the measured binary: the identity every crew report quotes."""
    digest = hashlib.md5()
    try:
        with open(path, "rb") as f:
            for chunk in iter(lambda: f.read(1 << 20), b""):
                digest.update(chunk)
    except OSError:
        return None
    return digest.hexdigest()


def _rustc_version(path=None):
    """The toolchain the reference arm resolves to, read from the directory it runs in.

    The arm runs with `cwd=compiler/`, where `rust-toolchain.toml` pins the rustc
    whose `proc_macro` bridge the host speaks, so the version is read there too:
    a version read from another directory would name a toolchain the arm never used.

    `path` is the binary the sweep resolved, and it is read directly when given: with
    two references in play, a version read from whatever `rustc` a directory happened
    to select could name the other one.
    """
    cwd = COMPILER_DIR if os.path.isdir(COMPILER_DIR) else ROOT
    binary = path or "rustc"
    rec = ex.run([binary, "-vV"], cwd=cwd, timeout=60, capture_head=4096)
    sysroot = ex.run([binary, "--print", "sysroot"], cwd=cwd, timeout=60, capture_head=4096)
    return {"exit": rec.get("exit"),
            "vV": (rec.get("stdout_head") or "").strip(),
            "sysroot": (sysroot.get("stdout_head") or "").strip(),
            "cwd": os.path.relpath(cwd, ROOT)}


if __name__ == "__main__":
    main()
