# bustycom

bustycom is a measurement harness for the Rust compiler, and the experiments for replacing it.

`./busty` is the harness: every number this project quotes was taken by it or by the scripts beside
it, and every run leaves a directory of samples, a host fingerprint and a noise reading behind.
`experiments/` is the other half: measurements of what `rustc` costs at one million lines, and
prototypes of a memory-lean compiler that streams a crate through a flat store instead of holding
`rustc`'s trees. The goal is to compile that crate in a tenth of the memory `rustc` takes.

**One program compiles end to end, and it is one program.** `compiler/` now holds a working slice —
parse, expansion, lower, resolve, coherence, type check, MIR, code generation and the link — that
takes `fn main() { println!("hello"); }` from `cargo build` with `RUSTC=` naming it to an executable
that prints `hello`. Every other construct in the language stops at a coded refusal (`BUSTY002`, or
rustc's own code where it has one), by name. There is still no type inference beyond that shape, no
trait selection, no borrow check over borrows, no monomorphiser and no macro engine. **The 10x claim
is therefore not made**, and will not be made until the equivalence gate passes on a real compiler:
same diagnostics, same object output.

Everything below says what is measured, what it costs, what is still open, and how to re-derive each
line. Every number on this page is a row in [docs/claim-ledger.md](docs/claim-ledger.md), which names
the artifact, the commit and the command behind it; each row here carries the same scope. The one
exception is the slice's phase-stamp block, which is rendered from `compiler/slice/phase-stamps.json`
by `scripts/compiler_slice.py` and gated against it in `./busty selftest`.

## Why memory

`rustc` compiling 1,000,000 generated lines peaks at **8,318.6–8,509.6 MB** (`ru_maxrss`, kB ÷ 1024,
two `rlib` reps, free Colab CPU runtime, both exit 0 — [experiments/1m-baseline](experiments/1m-baseline)).
A 10x goal makes the bar a tenth of that: **831.9–851.0 MB** for the whole process at that size
(ledger PG-2, arithmetic on those two reps).

Most of that peak is held before a single instruction is emitted. Everything up to the start of
`codegen_crate` is **6,093.5 MB, 71.75%** of the instrumented arm's **8,492.5 MB** peak, and
**5,787.5 MB** is still resident when codegen begins; the **2,606.4 MB** after that boundary is
codegen and LLVM (ledger FR-2, FR-5 — measured, one host, 1M). So the first question is not how
fast the compiler walks over a crate but what it keeps while it does, which is why the experiments
here attack retained state rather than throughput. Wall time is being pushed upstream by rustc's own
teams; peak memory is what decides whether a million-line crate builds at all on a machine of a given
size, and it is what this repository measures.

The harness still measures time — that is what it was built for — but its numbers are engineering
facts about `rustc`, not a result of the rebuild. No experiment page here quotes a wall-time result
except the generics-cost page, whose wall ratios are paired and explicitly the only claimable form on
its host; every other page records wall time and never claims it.

## What is proven today

| Result | Number | Scope and basis |
|---|---:|---|
| The flat store's own process at 1M, folded | **156.0 MiB** | store only — ingest plus a query pass over the 1M tier, `ru_maxrss`, two reps |
| The same store, a path row per node | **201.8 MiB** | store only, same run and basis |
| Store peak ÷ rustc's peak | **53.3–54.6×** (folded), **41.2–42.2×** (path row) | peak against peak, MiB on both sides; denominator 8,318.6–8,509.6 MiB; store only — no type checking, no codegen |
| Composed front half at 1M | **93.3 MiB** | a prototype: streams one file at a time into the store and a per-item bundle, then reads the bundle back one item at a time; no type check, MIR or codegen; not CI-gated |
| Composed front half ÷ the bar | **8.92–9.12× under** | 831.9 ÷ 93.291 and 851.0 ÷ 93.291, MiB on both sides |
| Codegen feed against the batch build, 250k | **62.2 vs 325.8 MiB** (5.24×) | real LLVM 23.1.3, one bundle item at a time; device rungs 100k and 250k only — no 1M arm exists |

The store rows are [experiments/store-peak](experiments/store-peak); the composed row is
[experiments/target-shape](experiments/target-shape); the feed is
[experiments/codegen-feed](experiments/codegen-feed). None of them is a compiler result.

What the composed prototype does establish is fidelity, and it is checked as digests rather than
prose: the streaming front half writes the same store digest as the audited ingest at every tier,
both modes write one bundle digest, and re-ingesting the bundle compares 181,069 items, 3,261,385 HIR
rows and 104,526 bodies with **0 mismatches** at 1M (ledger TS-4, TS-5, TS-6 — measured).

## The compiler's first slice

The rewrite's first vertical slice is in `compiler/`: a driver that stands where `rustc` stands, and
a pipeline whose phases are the ones [docs/busty-compiler-architecture.md](docs/busty-compiler-architecture.md)
fixes. What it compiles is one shape — `fn main() { println!("hello"); }` — and what it does with
everything else is refuse, by name, with a code. The numbers below are the slice's *instrument*, not
a result: a debug build of a compiler compiling one line is a process floor, and the table exists
so that a phase which starts retaining memory shows up on its own row on the commit that adds it.

<!-- compiler-slice:phase-stamps (rendered from compiler/slice/phase-stamps.json by scripts/compiler_slice.py) -->

### The first slice: `fn main() { println!("hello"); }`, through `RUSTC=`

`cargo build` with `RUSTC` naming `bustyc` compiles this crate, and the executable cargo hard-links
prints `hello` and exits 0. Each row below is the kernel's peak resident set (`VmHWM`) at one phase
boundary, read from `/proc/self/status` by the driver when the build is asked for
`BUSTY_PHASE_STAMPS`: the instrument, on the phase order the design document fixes, from the first
commit that runs a program. At one line these readings are the process floor of a debug build and
are not a budget claim; `VmHWM` is a peak the kernel may lower under reclaim, so the series is
printed beside the run's maximum rather than assumed monotone. The five per-item phases are stamped
at the first item's boundary, because the pass fuses them per item.

| phase | VmHWM (kB) | VmRSS (kB) | defs | hir | bodies |
|---|---:|---:|---:|---:|---:|
| parse | 4816 | 4816 | 0 | 0 | 0 |
| expand | 4816 | 4816 | 0 | 0 | 0 |
| lower | 4816 | 4816 | 1 | 2 | 1 |
| resolve | 4816 | 4816 | 1 | 2 | 1 |
| coherence | 4816 | 4816 | 1 | 2 | 1 |
| typeck | 4816 | 4816 | 1 | 2 | 1 |
| mir | 4816 | 4816 | 1 | 2 | 1 |
| borrowck | 4820 | 4820 | 1 | 2 | 1 |
| mono | 4820 | 4820 | 1 | 2 | 1 |
| codegen | 4948 | 4948 | 1 | 2 | 1 |
| link | 4948 | 4948 | 1 | 2 | 1 |

Peak over the run: **4948 kB**; 11 phases stamped once each, in the driver's order; the module was
assembled by `llc 23.1.3` and the object linked by `cc`. The subject is
`compiler/slice/hello/src/main.rs` at sha256 `0955a8767e80cb2d`. Measured on the device
`poopmachine`, not in CI, and re-derived by `./scripts/compiler_slice.py` from
`compiler/slice/phase-stamps.json` — which a run writes and no one edits, so no figure above is
typed.

<!-- /compiler-slice:phase-stamps -->

<!-- compiler-core:phase-stamps (rendered from compiler/slice/phase-stamps-core.json by scripts/compiler_slice.py) -->

### The language core: parameters, returns, locals, arithmetic, calls, control flow

```text
gcd(48, 18) = 6
collatz(27) = 111
fib(15) = 610
float identity holds
```

The same interface on a program that is no longer one shape: the block above is what this crate
prints and 0 is what it exits, through `cargo build` with `RUSTC` naming `bustyc`. It computes a
greatest common divisor with a `while` whose condition is a comparison and whose body carries a `%`,
a Collatz chain with a `loop`, an `if`/`else` and a `break`, a Fibonacci number by recursion with an
early `return`, and it branches on a float comparison — the constructs the language core adds, in
the shapes a reader writes them. Every row is the same instrument as the first slice's: `VmHWM` at
one phase boundary, from `/proc/self/status`, with the store's own counts beside it, so a phase that
starts retaining more than its budget shows on its row rather than a year later in a profile. These
are still process-floor readings of a debug build of a few dozen lines and are not a budget claim.

| phase | VmHWM (kB) | VmRSS (kB) | defs | hir | bodies |
|---|---:|---:|---:|---:|---:|
| parse | 5004 | 5004 | 0 | 0 | 0 |
| expand | 5004 | 5004 | 0 | 0 | 0 |
| lower | 5004 | 5004 | 4 | 19 | 4 |
| resolve | 5004 | 5004 | 4 | 19 | 4 |
| coherence | 5004 | 5004 | 4 | 19 | 4 |
| typeck | 5004 | 5004 | 4 | 19 | 4 |
| mir | 5004 | 5004 | 4 | 19 | 4 |
| borrowck | 5004 | 5004 | 4 | 19 | 4 |
| mono | 5004 | 5004 | 4 | 19 | 4 |
| codegen | 5132 | 5132 | 4 | 19 | 4 |
| link | 5132 | 5132 | 4 | 19 | 4 |

Peak over the run: **5132 kB**; 11 phases stamped once each, in the driver's order; the module was
assembled by `llc 23.1.3` and the object linked by `cc`. The subject is
`compiler/slice/core/src/main.rs` at sha256 `74bfc97fa234cf63`. Measured on the device
`poopmachine`, not in CI, and re-derived by `./scripts/compiler_slice.py` from
`compiler/slice/phase-stamps-core.json` — which a run writes and no one edits, so no figure above is
typed.

<!-- /compiler-core:phase-stamps -->

## What rustc holds, window by window

These are measurements of `rustc`, made so a rewrite can be told which structure it has to avoid
keeping. They are not results of the rebuild.

| Window at 1,000,000 lines | MB | Note |
|---|---:|---|
| Everything before `codegen_crate` | **6,093.5** | 71.75% of the 8,492.5 MB instrumented arm peak (FR-2) |
| Expanded AST: `parse_crate` end to `macro_expand_crate` end | **1,424.2** | measured total; three of its six 1M composition rows are extrapolations and say so (AW-1, AW-12) |
| Type checking | **659.4** | `coherence_checking` is 42.0% of it (PI-1, TW-2) |
| Monomorphisation collector graph walk | **994.43** | 16.3% of the 6,093.5 MB peak (MW-1) |
| MIR borrow checking | **2,018.7** | 33.1% of the 6,093.5 MB peak (MS-1) |
| `codegen_crate` start to the process peak | **2,606.4** | measured increment (FR-5); the phase's own increment is 2.06–3.57 GB depending on the instrument (CG-5) |

Each window has its own directory — [ast-window](experiments/ast-window),
[typeck-window](experiments/typeck-window), [mono-window](experiments/mono-window),
[mir-split](experiments/mir-split), [codegen-1m](experiments/codegen-1m) — and the map they are cut
from is [frontend-1m](experiments/frontend-1m). Inside the codegen window, the codegen-unit split's
own duplication is **53.1%** of the one-worker IR increment — 1,955.8 MB of 3,685.5 MB (CG-2).

## What the rebuild is

- **A flat store** ([experiments/flat-store](experiments/flat-store)): every tree in typed arenas
  addressed by 32-bit ids, one structural interner per table, spans that carry their own width,
  mark-based truncation between phases, and a byte counter per arena. No allocator profiler needed:
  the counters answer the budget question on any host.
- **A streaming front half** ([experiments/target-shape](experiments/target-shape)): read the tier
  file by file, write the store and a per-item bundle, and never hold the crate in `rustc`'s shape.
  The read pass that follows stands in for the codegen feed.
- **A per-item codegen feed** ([experiments/codegen-feed](experiments/codegen-feed)): hand LLVM one
  bundle item at a time in a fresh context so the module, not the crate, bounds the peak. The bundle
  format itself is prototyped in [experiments/flat-bundle](experiments/flat-bundle).
- **Per-item type checking and a per-item feed for monomorphisation**: design notes, not code.
  [docs/typeck-per-item.md](docs/typeck-per-item.md) works out what a checker that finishes one item
  at a time must still keep crate-wide; [docs/mono-per-item.md](docs/mono-per-item.md) does the same
  for the instance set.
- **An architecture and a workspace** ([docs/busty-compiler-architecture.md](docs/busty-compiler-architecture.md),
  [compiler/](compiler)): the phase order (parse, expand, lower, register, coherence, then a per-item
  pass of check, MIR, borrowck, instantiate and codegen), which phases may hold crate-wide state and
  which may not, the rustc CLI contract a drop-in `RUSTC` has to honour, and the resident bytes each
  phase is allowed at one million lines. The workspace compiles and runs the phase order end to end;
  the one path with semantics behind it is the slice above, and every other construct is refused with a
  code rather than passed.
- **An equivalence gate** ([experiments/equiv](experiments/equiv)): `scripts/equiv.py` compares a
  candidate compiler against a reference on object output and diagnostics, and refuses a difference
  that `known-differences.json` does not name. Today it has only ever compared `rustc` to `rustc` or
  to nightly — its null test returns **12 cases identical** (ledger EQ-1) — because the second
  compiler does not exist yet. This gate is what the 10x claim waits on.

The dialect has a price that is also measured: if generics stop being monomorphised and are passed as
dictionaries instead, one synthetic shape shows **1.48×** for dictionary passing and **1.54×** for
`dyn` against monomorphisation on its full pipeline ([experiments/generics-cost](experiments/generics-cost);
wall time, paired, on a busy host where the ratios are the only claimable form — GC-1).

## What is not proven

- **One program end to end, and nothing beyond it.** The slice above type-checks one body shape and
  emits an object for it, and it emits nothing for anything else: no trait selection, no borrow check
  over an actual borrow, no monomorphisation, no macro engine. The composed prototype beside it is a
  front half with a stand-in backend, and it says so three times on its own page.
- **No 10x claim.** The only numbers under the bar are store-only (53.3–54.6× folded, no type
  checking) and the composed front half (8.92–9.12× under, no type checking, no MIR, no codegen). Add
  a type checker and a feed and neither survives as a claim until the equivalence gate passes.
- **The feed has a 1M arm, composed but not standalone.** `experiments/pipeline` runs the per-item
  feed over a 1M bundle in the same process as the streaming store: 181,069 items, one object per
  item, and every object's sha256 equal to `codegen-feed`'s on the same bundle. What is still missing
  is a standalone arm — `codegen-feed`'s own largest rung is 250k, 62.2 MiB against a batch peak of
  325.8 MiB (CF-1, CF-5), and its two-point slope is a fit, not a prediction (CF-2).
- **The 1M budget is measured, and it closes on the arm the design specifies.** Composed in one
  process at 1M the pipeline reads **166.97 MB** with one reused LLVM context and **139.60 MB** with a
  fresh context per item, against the 150 MB internal target — **16.97 MB over and 10.40 MB under**.
  The reused-context arm is not the design, since it holds LLVM's per-module context table. On the
  fresh-context arm the target is met, and the store is the term that decided it: **ingest+lower alone is 106.06 MB**
  and the store's own arenas are 71.06 MB of the 150, with the HIR node packed from 16 B to 12 B
  worth 13.05 MB (PI-8 to PI-10, `experiments/pipeline/results/pipeline.json`).
- **The monomorphisation floor is not removed by a per-item feed.** A per-item pipeline removes
  543.34 MB of the 994.43 MB window (54.6%); the other **451.09 MB (45.4%)** is still created and kept,
  and is only paid one item's body at a time rather than every item's at once (MW-5, MW-12 to MW-15).
- **Crate-wide state is priced by judgement, not measurement, in places.** What a per-item type
  checker must retain for coherence is a **3.3–9.1 MB** layout estimate with a ±2× band at 1M
  (PI-6, judgement), and the per-node `TypeckResults` cost is **not resolvable** at the rung that was
  measured — the delta sits inside its own rep spread (TW-8).
- **One host shape.** The 1M rungs that do not fit this device ran on a free Colab CPU runtime; the
  CI runner declines the 1M tier at its 5,500 MB ceiling (PG-8). A 1M number is a reading of that
  host, not a portable constant.

## The 150 MB target, and the bar

The experiments grade their storage against a **150 MB internal target** (ledger FS-20). It is a
target the programme carries, not the bar: the bar is the **831.9–851.0 MB** tenth of rustc's measured
1M peak. At 1M the composed front half alone is **65.2%** of the 150 MB target (TS-8, decimal MB on
both sides), which is why the remaining feed budget above is the open question rather than a
comfortable margin.

## The harness

`./busty` is the measurement tool an agent drives. JSON on stdout, no prompts, every run its own
directory and never overwritten. Built-in plans: `quick`, `generated`, `compile`, `runtime`, `cargo`,
`tools`, `numbers`, `costs`, `costs-10x`, `codegen`, `codegen-split`, `meta`, `bench`, `full`; any JSON
plan file works. Exit codes: **0** plan finished, **2** bad input, **3** budget exhausted. A run with
failed cases still exits 0 and records which cases failed and why.

```bash
./busty doctor --json                         # host, toolchain, load: can a delta be claimed
./busty run --plan compile --budget-s 900     # unattended; exit 3 if the budget ran out
./busty stats latest --group hello --text     # medians, CI, drift, verdicts vs the base variant
./busty baseline save latest --as main        # then: run --baseline main
./busty compare <run-a> <run-b> --json        # regressions / improvements / unchanged
./busty selftest --json                       # the harness checks itself: 312 tests, exit 2 if broken
```

A verdict is `faster`, `slower`, `no_measurable_difference` or `inconclusive`, from a bootstrapped 95%
interval on the difference of medians (paired when reps interleave). Noise travels with every number: a
busy host makes unpaired deltas meaningless, and `noise_floor_abs` bounds what may be claimed. The full
contract is [skills/busty-profile/SKILL.md](skills/busty-profile/SKILL.md) and [AGENTS.md](AGENTS.md).

## Reproduce anything on the page

Each experiment directory that publishes a rendered block carries a checker that re-derives the page
from its own artifact, and most carry a `reproduce.sh` that re-measures it. The checks are the cheap
way in — they need no build and no measurement:

```bash
./busty selftest --json                    # 312 tests, including most experiments' re-derivation
python3 scripts/check_ratios.py --text     # every ratio on the store pages
python3 scripts/check_claims.py \
    --artifact harness/tests/fixtures/claims/real-source.json \
    --tier-artifact harness/tests/fixtures/claims/real-source.json   # the flat-store block
python3 scripts/check_codegen_claims.py    # the codegen window table
python3 scripts/check_1m_baseline.py --mutate --json                 # the 1M baseline page
python3 experiments/target-shape/scripts/check_render.py --mutate --text  # the composed shape
```

Each of those exits 0 and reports `ok`; the two `--mutate` checks flip published numbers in turn and
fail if the page does not move. To re-measure rather than re-read:

```bash
./scripts/gen_fixture.py --tier 100k       # the deterministic tier crate (gitignored)
./scripts/memory_tiers.py --out memory     # generate, measure and gate the memory tiers
./scripts/equiv.py --reference "$(rustc --print sysroot)/bin/rustc" --suite object,diag
cd experiments/flat-store && cargo test --offline    # 87 passed, 1 ignored: arenas and ingest
cd experiments/codegen-feed && ./reproduce.sh        # the feed and the batch arm, two rungs
```

The 1M rungs are not in that list: they need more memory than this device has, which is why they were
taken on a Colab runtime and why the CI gate declines the tier rather than guessing. Each experiment's
page names the host and the rung it was measured on.

## Where every number lives

[docs/claim-ledger.md](docs/claim-ledger.md) is the manifest: every number stated anywhere in this
repository, mapped to the artifact behind it and graded **measured**, **extrapolated** or
**unverified**, with the command that re-derives it. If a number is not in the ledger, this page does
not quote it.

[results/report.md](results/report.md) (and the [HTML version](results/report.html)) is the original
measurement study — `rustc` 1.97.1, cargo, clippy, rustdoc and rustfmt on one laptop, 354 samples,
67 measured groups. It is history now, not the headline; the ledger's §2–§3 still hold its rows.

## Layout

```text
busty              the CLI (JSON on stdout, no prompts)
harness/           CLI and core: exec, stats, store, plan, runner, report
bench/             rustc inputs: hello, mid, app, and the generated memory tiers (gitignored)
fixtures/tiers.json    memory tiers: line counts, seed, fanout, ceiling
experiments/       the rebuild's measurements, one directory per question
compiler/          the compiler's workspace: crates, empty phases, phase interfaces
docs/              claim ledger, per-item design notes, the plan's repo-side notes
scripts/           measurement drivers, the fixture generator, and the block checkers
results/           the original study: raw CSV, summaries, report.md and report.html
```

Timing uses `perf_counter_ns`; CPU and max RSS come from `wait4`; cargo runs also poll the process
tree for a tree-wide peak. Each sample row carries three peaks and they are not the same number:
`maxrss_kb` is the exact per-process high-water mark, `tree_rss_kb` sums `VmRSS` over the tree and
overstates a parallel build, and `tree_pss_kb` sums `Pss` so shared pages are split by mapping.
