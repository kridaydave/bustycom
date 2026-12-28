# bustycom

bustycom measures the Rust compiler and tries to replace it. `./busty` is the measurement tool: it
takes a plan, runs it without prompting, and leaves each run in its own directory with samples, a host
fingerprint and a noise reading. `experiments/` holds what we have measured about rustc at one million
lines, plus the prototypes built from those answers. `compiler/` holds the replacement, which today
compiles one program.

One program compiles end to end, and it is one program. `compiler/` takes
`fn main() { println!("hello"); }` through `cargo build` with `RUSTC=` naming `bustc`, and the binary
prints hello. Every other construct stops at a coded refusal, by name: BUSTY002, or rustc's own code
where it has one. There is no type inference beyond that shape, no trait selection, no borrow check
over borrows, no monomorphiser and no macro engine. The 10x claim is not made, and will not be made
until the equivalence gate passes on a real compiler: same diagnostics, same object output.

Every number on this page is a row in [docs/claim-ledger.md](docs/claim-ledger.md), which names the
artifact, the commit and the command behind it. Each row here carries its scope on the same line. Three
blocks are exceptions in kind rather than in discipline — tables rather than prose, each re-derived from
its own artifact by its own check, which is a stronger tie than a row about a number. The compiler's
first-slice phase stamps (`compiler/slice/phase-stamps.json`, also ledger §13 rows HS-1 to HS-7, checked
by `scripts/compiler_slice.py --check --mutate`), the language-core phase stamps
(`compiler/slice/phase-stamps-core.json`, same check), and the conformance scoreboard
(`conformance/scoreboard.json`, `./scripts/conformance.py --check` and `--mutate`, plus row by row
against a live run in the `--gate` step `./busty selftest` runs in CI).

## Why memory

`rustc` compiling 1,000,000 generated lines peaks at 8,318.6 to 8,509.6 MB (`ru_maxrss`, kB ÷ 1024,
two `rlib` reps, free Colab CPU runtime, both exit 0;
[experiments/1m-baseline](experiments/1m-baseline)). A 10x goal puts the bar at a tenth of that:
831.9 to 851.0 MB for the whole process at that size (ledger PG-2, arithmetic on those two reps).

Most of the peak is held before a single instruction is emitted. Everything up to the start of
`codegen_crate` is 6,093.5 MB, or 71.75% of the instrumented arm's 8,492.5 MB peak, and 5,787.5 MB is
still resident when codegen begins. The 2,606.4 MB after that boundary is codegen and LLVM (ledger
FR-2, FR-5, measured on one host at 1M). So the question that matters is what the compiler keeps while
it walks over a crate. That is what these experiments measure. Wall time is already being pushed
upstream by rustc's own teams. Peak memory decides whether a million-line crate builds at all on a
machine of a given size.

The harness still measures time, since that is what it was built for. Its numbers are facts about
`rustc`, not results of the rebuild. No experiment page quotes a wall-time result except the
generics-cost page, whose wall ratios are paired and are the only claimable form on that host.

## What we have measured

| Result | Number | Scope and basis |
|---|---:|---|
| The flat store's own process at 1M, folded | **156.0 MiB** | store only: ingest plus a query pass over the 1M tier, `ru_maxrss`, two reps (C2-6) |
| The same store, a path row per node | **201.8 MiB** | store only, same run and basis (C2-6) |
| Store peak ÷ rustc's peak | **53.3-54.6×** (folded), **41.2-42.2×** (path row) | peak against peak, MiB on both sides, denominator 8,318.6 to 8,509.6 MiB; store only, no type checking, no codegen (C2-6, PG-6) |
| Composed pipeline at 1M, both halves in one process | **133.1 MiB** (139.60 MB) with a fresh context per item, **159.2 MiB** (166.97 MB) with one reused context | streaming store plus a real LLVM 23.1.3 feed, device, one rep per arm; the IR is a stand-in built from bundle rows, not compiled Rust (C2-7) |
| Standalone feed against a batch build at 250k | **62.2 vs 325.8 MiB** (5.24×) | real LLVM, one bundle item at a time, device rungs 100k and 250k; no standalone 1M arm (CF-1) |
| rustc's peak on a real crate, blueline dev build | **1,095.1 MiB** tree PSS | a 202-package crate on the device; tree PSS sums Pss over the process tree (DN-4, DN-6) |

MiB is kB ÷ 1024. MB is 10^6 bytes, and the rows that need both say which is which. The store's
`process peak` numbers are not arena counters; the arenas are a smaller number, printed beside them on
[experiments/store-peak](experiments/store-peak).

The pipeline passes its own equivalence checks, and they are digests rather than prose. At every rung
it writes the same store digest and the same bundle digest as [experiments/target-shape](experiments/target-shape),
it re-ingests every row with 0 mismatches, and its object hashes equal
[experiments/codegen-feed](experiments/codegen-feed)'s on the same bundle. The pipeline page prints
every digest. That establishes fidelity of the prototype. It says nothing about compiled Rust, because
the prototype does not compile Rust.

## The compiler's first slice

The first vertical slice is in `compiler/`. It stands where `rustc` stands, and its phases are the ones
[docs/busty-compiler-architecture.md](docs/busty-compiler-architecture.md) fixes. The numbers below are
the slice's instrument, not a budget claim: at one line, every row is the process floor of a debug
build, and the table exists so a phase that starts retaining memory shows up on its own row on the
commit that adds it.

<!-- compiler-slice:phase-stamps (rendered from compiler/slice/phase-stamps.json by scripts/compiler_slice.py) -->

### The first slice: `fn main() { println!("hello"); }`, through `RUSTC=`

`cargo build` with `RUSTC` naming `bustc` compiles this crate, and the executable cargo hard-links
prints `hello` and exits 0. Each row below is the kernel's peak resident set (`VmHWM`) at one phase
boundary, read from `/proc/self/status` by the driver when the build is asked for
`BUSTY_PHASE_STAMPS`: the instrument, on the phase order the design document fixes, from the first
commit that runs a program. At one line these readings are the process floor of a debug build and
are not a budget claim; `VmHWM` is a peak the kernel may lower under reclaim, so the series is
printed beside the run's maximum rather than assumed monotone. The five per-item phases are stamped
at the first item's boundary, because the pass fuses them per item.

| phase | VmHWM (kB) | VmRSS (kB) | defs | hir | bodies |
|---|---:|---:|---:|---:|---:|
| parse | 8724 | 8724 | 0 | 0 | 0 |
| expand | 8788 | 8788 | 0 | 0 | 0 |
| lower | 8788 | 8788 | 1 | 2 | 1 |
| resolve | 8992 | 8992 | 1 | 2 | 1 |
| coherence | 9312 | 9312 | 1 | 2 | 1 |
| typeck | 9632 | 9632 | 1 | 2 | 1 |
| mir | 9760 | 9760 | 1 | 2 | 1 |
| borrowck | 9760 | 9760 | 1 | 2 | 1 |
| mono | 9760 | 9760 | 1 | 2 | 1 |
| codegen | 10208 | 10208 | 1 | 2 | 1 |
| link | 10208 | 10208 | 1 | 2 | 1 |

The defs, hir and bodies columns are the store rows of the program itself: the synthesised `std`
prelude is spliced into the crate root before lowering and sits in the same store, so its rows are
set aside rather than counted here (the artifact keeps the library's share as `prelude_rows`).

Peak over the run: **10208 kB**; 11 phases stamped once each, in the driver's order; the module was
assembled by `llc 23.1.3` and the object linked by `cc`. The subject is
`compiler/slice/hello/src/main.rs` at sha256 `0955a8767e80cb2d`. Measured on the device
`poopmachine`, not in CI, and re-derived by `./scripts/compiler_slice.py` from
`compiler/slice/phase-stamps.json`. A run writes that file and `--check` re-derives every figure
above from it, so no figure here is typed.

<!-- /compiler-slice:phase-stamps -->

<!-- compiler-core:phase-stamps (rendered from compiler/slice/phase-stamps-core.json by scripts/compiler_slice.py) -->

### The language core: structs, enums, `match`, inherent methods, on the arithmetic core

```text
gcd(48, 18) = 6
pair.gcd() = 6
flipped = 18 48
scaled = 96 36
meter = 7
steps walked = 3
collatz(27) = 111
fib(15) = 610
float identity holds
```

The same interface on a program that is no longer one shape: the block above is what this crate
prints and 0 is what it exits, through `cargo build` with `RUSTC` naming `bustc`. It declares a
named-field struct with an `impl` block whose methods take `&self`, `&mut self` and no receiver, a
tuple struct read by index, and an enum whose `match` binds a payload and takes its other arm from
`_`; and on that it still computes a greatest common divisor with a `while`, a Collatz chain with a
`loop`, a Fibonacci number by recursion with an early `return`, and branches on a float comparison.
Every row is the same instrument as the first slice's: `VmHWM` at one phase boundary, from
`/proc/self/status`, with the store's counts beside it, so a phase that starts retaining more than
its budget shows on its row rather than a year later in a profile. These are still process-floor
readings of a debug build of a few dozen lines and are not a budget claim.

| phase | VmHWM (kB) | VmRSS (kB) | defs | hir | bodies |
|---|---:|---:|---:|---:|---:|
| parse | 8760 | 8760 | 0 | 0 | 0 |
| expand | 8824 | 8824 | 0 | 0 | 0 |
| lower | 8888 | 8888 | 12 | 44 | 8 |
| resolve | 9092 | 9092 | 12 | 44 | 8 |
| coherence | 9412 | 9412 | 12 | 44 | 8 |
| typeck | 9796 | 9796 | 12 | 44 | 8 |
| mir | 9924 | 9924 | 12 | 44 | 8 |
| borrowck | 9924 | 9924 | 12 | 44 | 8 |
| mono | 9924 | 9924 | 12 | 44 | 8 |
| codegen | 10244 | 10244 | 12 | 44 | 8 |
| link | 10540 | 10540 | 12 | 44 | 8 |

The defs, hir and bodies columns are the store rows of the program itself: the synthesised `std`
prelude is spliced into the crate root before lowering and sits in the same store, so its rows are
set aside rather than counted here (the artifact keeps the library's share as `prelude_rows`).

Peak over the run: **10540 kB**; 11 phases stamped once each, in the driver's order; the module was
assembled by `llc 23.1.3` and the object linked by `cc`. The subject is
`compiler/slice/core/src/main.rs` at sha256 `52e70a6fb063c35b`. Measured on the device
`poopmachine`, not in CI, and re-derived by `./scripts/compiler_slice.py` from
`compiler/slice/phase-stamps-core.json`. A run writes that file and `--check` re-derives every
figure above from it, so no figure here is typed.

<!-- /compiler-core:phase-stamps -->

The budget those rows are measured against is on the architecture page, not here. It allots resident
bytes per phase at one million lines and says which rows are measured and which are judgement.

## Conformance: busty against rustc

<!-- conformance:scoreboard (rendered from conformance/scoreboard.json by scripts/conformance.py) -->

### Conformance: does busty produce the program rustc does?

Each case is one crate, built twice — once with the system rustc and once with `bustc` behind
`RUSTC=` — and the two executables are run and compared byte for byte on stdout and on the status
each exits or is killed with. A case that busty refuses under `BUSTY002`, the code for a surface not
implemented yet, is counted `refused`: a result, not a failure. A `pass` case that busty compiles
into a different program, crashes on, or refuses under any other code — `BUSTY001` and a compiler
error code included — is `failed`, a bug; an `error` case is the one place a refusal is a pass,
because rejection is what it asks for. Of 2997 cases, 2913 pass, 84 are refusals and 0 fail. The
2913 passes are of two kinds: 2287 are programs that wrote the bytes rustc's binary wrote, and 626
are invalid programs both compilers refused with the same code — a refusal is never counted as a
pass of a program that must run. The floor is a minimum of 2913 cases passing of 2997 cases in the
corpus, and this run sits 0 pass and 0 cases above those rungs; the corpus cannot shrink, and the
scheduled writer raises the rungs to what master measures, so a branch that adds a case states no
count and edits no line of the floor.

| category | cases | passed | refused | failed |
|---|---:|---:|---:|---:|
| arrays | 53 | 51 | 2 | 0 |
| borrow | 48 | 48 | 0 | 0 |
| box | 12 | 12 | 0 | 0 |
| bytes | 14 | 14 | 0 | 0 |
| collections | 97 | 93 | 4 | 0 |
| crate | 327 | 315 | 12 | 0 |
| errors | 358 | 344 | 14 | 0 |
| expr | 656 | 646 | 10 | 0 |
| ffi | 18 | 16 | 2 | 0 |
| fmt | 126 | 121 | 5 | 0 |
| items | 750 | 726 | 24 | 0 |
| macros | 87 | 84 | 3 | 0 |
| net | 1 | 1 | 0 | 0 |
| option | 33 | 32 | 1 | 0 |
| path | 20 | 20 | 0 | 0 |
| pattern | 47 | 46 | 1 | 0 |
| proc_macro | 7 | 7 | 0 | 0 |
| process | 6 | 6 | 0 | 0 |
| ptr | 10 | 10 | 0 | 0 |
| slice | 31 | 31 | 0 | 0 |
| str | 77 | 76 | 1 | 0 |
| string | 60 | 60 | 0 | 0 |
| thread | 3 | 3 | 0 | 0 |
| unions | 4 | 4 | 0 | 0 |
| unsafe | 58 | 58 | 0 | 0 |
| vec | 94 | 89 | 5 | 0 |
| **total** | **2997** | **2913** | **84** | **0** |

The corpus is `conformance/corpus` at sha256 `7a22a4051974e699`, 2997 cases — one file each, or a
directory of files for a crate with modules: a header naming the behaviour the case demands, then
the source. This scoreboard was written with `bustc` (which answers `rustc 1.99.0 (busty compiler
0.1.0)`) against `rustc 1.100.1 (20ddd0171 2026-11-25)`; the gate re-derives every case against
whichever rustc it runs on and names a different reference in its own output rather than trusting
the one recorded here. Re-derived by `./scripts/conformance.py` from `conformance/scoreboard.json` —
which a run writes and `--check` re-derives every figure above from, so no figure here is typed.

<!-- /conformance:scoreboard -->

## Where the numbers come from

Every table on this page is rendered from a committed artifact by the scheduled
writer (the `derive` workflow, `.github/workflows/derive.yml`), which is the only process that writes
them: a branch changes the corpus and states no count. `docs/derived-artifacts.md` is
the decision record — what is generated, who writes it, and the merge policy that
keeps two concurrent branches from conflicting over a number neither of them changed.

## What rustc holds, window by window

These are measurements of `rustc`, made so a rewrite knows which structure it has to avoid keeping.
They are not results of the rebuild.

| Window at 1,000,000 lines | MB | Note |
|---|---:|---|
| Everything before `codegen_crate` | 6,093.5 | 71.75% of the 8,492.5 MB instrumented arm peak (FR-2) |
| Expanded AST: `parse_crate` end to `macro_expand_crate` end | 1,424.2 | measured total; three of its six 1M composition rows are extrapolations and say so (AW-1, AW-12) |
| Type checking | 659.4 | `coherence_checking` is 42.0% of it (PI-1, TW-2) |
| Monomorphisation collector graph walk | 994.43 | 16.3% of the 6,093.5 MB peak (MW-1) |
| MIR borrow checking | 2,018.7 | 33.1% of the 6,093.5 MB peak (MS-1) |
| `codegen_crate` start to the process peak | 2,606.4 | measured increment (FR-5); the phase's own increment is 2.06 to 3.57 GB depending on the instrument (CG-5) |

Each window has its own directory: [ast-window](experiments/ast-window),
[typeck-window](experiments/typeck-window), [mono-window](experiments/mono-window),
[mir-split](experiments/mir-split) and [codegen-1m](experiments/codegen-1m). The map they are cut from
is [frontend-1m](experiments/frontend-1m). Inside the codegen window, the codegen-unit split's own
duplication is 53.1% of the one-worker IR increment, 1,955.8 MB of 3,685.5 MB (CG-2).

## The half a backend swap cannot reach

A competitor already ships the smaller half of this: [Forge](https://github.com/0xtlt/forge) replaces
rustc's codegen backend and keeps rustc's front end, which is the half that holds most of the peak.
We measured it on our own ladder instead of their benchmarks — [experiments/forge](experiments/forge),
both arms on one rustc, the denominator's instrument unchanged — and two readings of each arm say the
same thing: a backend makes codegen cheaper and does not move what the front end already holds. That
front half is what this rebuild exists to remove.

## What the rebuild is

- **The store** ([experiments/flat-store](experiments/flat-store)). Every tree in typed arenas
  addressed by 32-bit ids, one structural interner per table, spans that carry their own width,
  mark-based truncation between phases, and a byte counter per arena. The counters answer the budget
  question on any host, with no allocator profiler.
- **The streaming front half, and the join** ([experiments/target-shape](experiments/target-shape),
  [experiments/pipeline](experiments/pipeline)). Read the tier file by file, write the store and a
  per-item bundle, then read the bundle back one item at a time. The pipeline page runs that half and
  the feed in one process over one crate, which is the configuration the memory target is about.
- **The per-item codegen feed** ([experiments/codegen-feed](experiments/codegen-feed)). Hand LLVM one
  bundle item at a time so the module, not the crate, bounds the peak. The bundle format itself is
  prototyped in [experiments/flat-bundle](experiments/flat-bundle).
- **Per-item type checking and monomorphisation** ([docs/typeck-per-item.md](docs/typeck-per-item.md),
  [docs/mono-per-item.md](docs/mono-per-item.md)). Design notes, not code. The first works out what a
  checker that finishes one item at a time must still keep crate-wide. The second does the same for
  the instance set.
- **The architecture and the workspace**
  ([docs/busty-compiler-architecture.md](docs/busty-compiler-architecture.md), [compiler/](compiler)).
  The phase order, which phases may hold crate-wide state and which may not, the rustc CLI contract a
  drop-in `RUSTC` has to honour, and the resident bytes each phase is allowed at one million lines.
  The workspace runs the phase order end to end. One path has semantics behind it, and every other
  construct is refused with a code rather than passed.
- **The equivalence gate** ([experiments/equiv](experiments/equiv)). `scripts/equiv.py` compares a
  candidate compiler against a reference on object output and diagnostics, and refuses a difference
  that `known-differences.json` does not name. So far it has only compared `rustc` to `rustc` or to
  nightly, with its null test at 12 cases identical (EQ-1). The slice is the first candidate that has
  to face it, and this gate is what the 10x claim waits on.
- **The compatibility inventory** ([experiments/compat-inventory](experiments/compat-inventory),
  [docs/compat-inventory.md](docs/compat-inventory.md)). A census of what a compiler must implement,
  taken over the locked tree of a real project: crates, features, derives, bounds and build-script
  work, counted from the files rustc opened.
- **The denominator** ([experiments/denominator](experiments/denominator)). rustc's peak measured
  across rungs with one instrument, and on a real crate, so the bar is a curve and not a single point.

The dialect has a price we have also measured. If generics stop being monomorphised and are passed as
dictionaries instead, one synthetic shape shows 1.48× for dictionary passing and 1.54× for `dyn`
against monomorphisation on its full pipeline ([experiments/generics-cost](experiments/generics-cost);
wall time, paired, on a busy host where the ratios are the only claimable form, GC-1).

## What is not proven

- **One program end to end, and nothing beyond it.** The slice type-checks one body shape and emits an
  object for it. It emits nothing for anything else: no trait selection, no borrow check over an
  actual borrow, no monomorphisation, no macro engine.
- **No 10x claim.** The only numbers under the bar are store-only (53.3-54.6× folded, no type
  checking) and the composed pipeline, and the pipeline does not compile Rust. It ingests, lowers and
  feeds a 1M-line tier and drives LLVM once per item, but its IR is a stand-in built from bundle rows,
  so its 133.1 MiB is the memory of that prototype. Neither number becomes a compiler claim until the
  equivalence gate passes on real code.
- **The feed has no standalone 1M arm.** `experiments/pipeline` runs it at 1M inside the composed
  process, with every object hash equal to the feed's own. On its own, `codegen-feed` stops at 250k:
  62.2 MiB against a batch peak of 325.8 MiB (CF-1, CF-5), and its two-point slope is a fit, not a
  prediction (CF-2).
- **The 150 MB target splits by arm.** Composed at 1M the pipeline reads **166.97 MB** with one reused
  LLVM context and **139.60 MB** with a fresh context per item, which is **16.97 MB over and 10.40 MB under**
  the target. The reused-context arm is not the design, since it holds LLVM's per-module context
  table. The store is the term that decides it. ingest+lower alone is 106.06 MB, the store's arenas
  are 71.06 MB of the 150, and packing the HIR node from 16 B to 12 B was worth 13.05 MB (C2-7, C2-9,
  PI-8).
- **The monomorphisation floor is not removed by a per-item feed.** A per-item pipeline removes
  543.34 MB of the 994.43 MB window (54.6%). The other 451.09 MB (45.4%) is still created and kept,
  and is only paid one item's body at a time rather than every item's at once (MW-5, MW-12 to MW-15).
- **Some crate-wide state is priced by judgement.** What a per-item type checker must retain for
  coherence is a 3.3 to 9.1 MB layout estimate with a ±2× band at 1M (PI-6, judgement), and the
  per-node `TypeckResults` cost is not resolvable at the rung that was measured, because the delta
  sits inside its own rep spread (TW-8).
- **Hosts differ.** The pipeline's 1M rung ran on this device, one rep per arm. The front-end map's 1M
  rung ran on a free Colab CPU runtime, and the CI runner declines the 1M tier at its 5,500 MB ceiling
  (PG-8). A 1M number belongs to the host that produced it.

## The 150 MB target and the bar

The experiments grade storage against a 150 MB internal target (FS-20). It is a target the programme
carries, not the bar. The bar is 831.9 to 851.0 MB, a tenth of rustc's measured 1M peak (PG-2). Both
pipeline arms sit well under the bar. The target is the stricter test, and it is the one the
fresh-context arm passes.

## The harness

`./busty` is the measurement tool an agent drives. JSON on stdout, no prompts, every run its own
directory and never overwritten. Built-in plans: `quick`, `generated`, `compile`, `runtime`, `cargo`,
`tools`, `numbers`, `costs`, `costs-10x`, `codegen`, `codegen-split`, `meta`, `bench`, `full`. Any JSON
plan file works. Exit codes: 0 when the plan finished, 2 on bad input, 3 when the budget ran out. A run
with failed cases still exits 0 and records which cases failed and why.

```bash
./busty doctor --json                         # host, toolchain, load: can a delta be claimed
./busty run --plan compile --budget-s 900     # unattended; exit 3 if the budget ran out
./busty stats latest --group hello --text     # medians, CI, drift, verdicts vs the base variant
./busty baseline save latest --as main        # then: run --baseline main
./busty compare <run-a> <run-b> --json        # regressions / improvements / unchanged
./busty selftest --json                       # the harness checks itself, exit 2 if broken
```

A verdict is `faster`, `slower`, `no_measurable_difference` or `inconclusive`, from a bootstrapped 95%
interval on the difference of medians, paired when reps interleave. Noise travels with every number. A
busy host makes unpaired deltas meaningless, and `noise_floor_abs` bounds what may be claimed. The full
contract is [skills/busty-profile/SKILL.md](skills/busty-profile/SKILL.md) and [AGENTS.md](AGENTS.md).

## Reproduce anything on the page

Each experiment directory that publishes a rendered block carries a checker that re-derives the page
from its own artifact, and most carry a `reproduce.sh` that re-measures it. The checks need no build and
no measurement.

```bash
./busty selftest --json                        # runs most experiments' re-derivation
python3 scripts/check_ratios.py --text         # every ratio on the store pages
python3 scripts/check_claims.py \
    --artifact harness/tests/fixtures/claims/real-source.json \
    --tier-artifact harness/tests/fixtures/claims/real-source.json   # the flat-store block
python3 experiments/pipeline/scripts/check_render.py --mutate        # the joined pipeline
python3 experiments/denominator/scripts/measure.py check             # the denominator page
python3 scripts/compiler_slice.py --check                            # the slice's phase stamps
python3 scripts/check_compiler_budget.py --mutate                    # the architecture budget
python3 scripts/check_compat_claims.py --mutate                      # the compatibility inventory
python3 scripts/check_1m_baseline.py --mutate --json                 # the 1M baseline page
python3 experiments/forge/scripts/forge_measure.py check             # the backend-swap comparison
./scripts/conformance.py --check --text        # the conformance block, from its artifact
./scripts/conformance.py --mutate --text       # every integer in that block, flipped one at a time
```

Each of those exits 0 and reports `ok`. The `--mutate` checks flip published numbers one at a time and
fail if the page does not move. To re-measure rather than re-read:

```bash
./scripts/gen_fixture.py --tier 100k       # the deterministic tier crate (gitignored)
./scripts/memory_tiers.py --out memory     # generate, measure and gate the memory tiers
./scripts/equiv.py --reference "$(rustc --print sysroot)/bin/rustc" --suite object,diag
cd experiments/flat-store && cargo test --offline    # 87 passed, 1 ignored: arenas and ingest
cd experiments/pipeline && ./reproduce.sh            # the two halves joined, one process
cd experiments/codegen-feed && ./reproduce.sh        # the feed and the batch arm, two rungs
```

The 1M rungs are not in that list, because most of them need more memory than this device has. The
front-end map's 1M rung ran on a Colab runtime, and the CI gate declines the tier rather than guessing.
Each experiment's page names the host and the rung it was measured on.

## Where the numbers live

[docs/claim-ledger.md](docs/claim-ledger.md) is the manifest. Every number stated anywhere in this
repository is mapped to the artifact behind it and graded measured, extrapolated or unverified, with
the command that re-derives it. If a number is not in the ledger, this page does not quote it.

Of those three, the conformance scoreboard is the one that states a result rather than a cost: it is a
rendering of `conformance/scoreboard.json`, re-derived character for character by `./scripts/conformance.py
--check` and flipped one integer at a time by `--mutate`, and its rows are the artifact, so the block and
the file behind it cannot disagree without the check failing.

[results/report.md](results/report.md) and its [HTML version](results/report.html) are the original
measurement study: `rustc` 1.97.1, cargo, clippy, rustdoc and rustfmt on one laptop, 354 samples, 67
measured groups. It is history now. The ledger's sections 2 and 3 still hold its rows.

## Layout

```text
busty              the CLI (JSON on stdout, no prompts)
harness/           CLI and core: exec, stats, store, plan, runner, report
bench/             rustc inputs: hello, mid, app, and the generated memory tiers (gitignored)
fixtures/tiers.json    memory tiers: line counts, seed, fanout, ceiling
compiler/          the compiler's workspace: crates, the phase interfaces, and the hello slice
experiments/       one directory per question the rebuild had to answer
docs/              claim ledger, architecture, per-item design notes, compatibility inventory
scripts/           measurement drivers, the fixture generator, and the block checkers
results/           the original study: raw CSV, summaries, report.md and report.html
```

Timing uses `perf_counter_ns`. CPU and max RSS come from `wait4`, and cargo runs also poll the process
tree for a tree-wide peak. Each sample row carries three peaks, and they are not the same number:
`maxrss_kb` is the exact per-process high-water mark, `tree_rss_kb` sums `VmRSS` over the tree and
overstates a parallel build, and `tree_pss_kb` sums `Pss` so shared pages are split by mapping.
