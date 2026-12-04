# bustycom

**rustc numbers.** Machine-specific measurements of the Rust compiler and the workflows around it:
`rustc`, `cargo`, `clippy`, `rustdoc`, `rustfmt`, incremental builds, diagnostics,
and the runtime of the produced binary.

**[Read the full report](results/report.md)** · [HTML version](results/report.html)

Measured on an Intel i3-1005G1 (2 cores / 4 threads, powersave governor),
rustc 1.97.1, LLVM 22.1.6, Linux 7.2.15. The host was busy with unrelated
desktop work, so treat small differences as noise and compare ratios rather
than absolute milliseconds.

## Headline

| Metric | Result |
|---|---:|
| `rustc --version` | 20.7 ms |
| Hello world, default | 60.8 ms · 4.35 MB binary |
| Hello world, stripped | 343 KB binary |
| Medium crate, default | 487.5 ms · 1.98 MB rlib |
| `cargo check`, cold | 9.74 s |
| `cargo build`, cold | 13.21 s |
| `cargo build --release`, cold | 30.22 s |
| Incremental build after one comment | 411 ms |
| `cargo clippy --all-targets`, warm | 654 ms |
| `cargo doc --no-deps`, warm | 3.82 s |
| `cargo test --no-run`, warm | 6.41 s |
| 80M-iteration workload, `-O` | 262 ms |

The full report has 67 measured groups: compile-flag matrices, peak RSS,
artifact sizes, all 598 `-Z time-passes` records, 778 type layouts, per-crate
cargo timings, and 354 raw samples.

## Agent harness

`./busty` is the measurement tool an agent drives. JSON on stdout, no prompts,
every run its own directory. Built-ins: `quick`, `generated`, `compile`,
`runtime`, `cargo`, `tools`, `numbers`, `costs`, `bench`, `full`; any JSON plan file works.

```bash
./busty doctor --json                         # host, toolchain, load: can a delta be claimed
./busty run --plan compile --budget-s 900     # unattended; exit 3 if the budget ran out
./busty stats latest --group hello --text     # medians, CI, drift, verdicts vs the base variant
./busty baseline save latest --as main        # then: run --baseline main
./busty compare <run-a> <run-b> --json        # regressions / improvements / unchanged
python3 -m unittest discover -s harness/tests # the harness checks itself
```

A verdict is `faster`, `slower`, or `no_measurable_difference`, from a
bootstrapped 95% interval on the difference of medians (paired when reps
interleave). Noise flags travel with the number: a busy host makes unpaired
deltas meaningless. The full contract is in `skills/busty-profile/SKILL.md`
and `AGENTS.md`.

## Memory fixture

A 10x memory target is a tenth of a measured peak, and a tenth of every hello
and mid peak we have measured (67.7-206.6 MB) is below rustc's own process floor
(30.4 MB for `rustc --version`, 36% of the default hello peak and 17% of mid's).
Equivalently, 10 x the floor is 304 MB, larger than all of them, so a 10x claim
on those inputs would be a number inside the floor. That does not extend to
`cargo build --timings` at 308.4 MB, just past 10 x floor.

`fixtures/tiers.json` names line counts that can express it — 10k, 100k,
500k, and 1m only if the runner can hold it — and `scripts/gen_fixture.py` emits
each one, byte for byte the same for the same seed: many distinct monomorphised
types, generic-heavy code, trait bounds and impls, a fanout-8 module tree, and
`#[inline(always)]` functions called across module lines. Generated source is
gitignored; only the generator and the tier definitions are committed.

```bash
./scripts/gen_fixture.py --tier 100k     # bench/fixture/100k/src/lib.rs
./scripts/gen_fixture.py --list          # tiers, seed, fanout
./busty plan costs-10x --text           # one case per tier: peak RSS, PSS, bytes;
                                        # plus one pool at 1/2/4 codegen workers on
                                        # 100k, and the 500k whole-tree RSS series
./scripts/memory_tiers.py --out memory   # CI: generate, measure, gate, stop at the ceiling
./busty plan codegen --text              # per-pass boundaries, and the CGU cap sweep
./scripts/codegen_peak.py --out codegen  # CI: where the codegen peak sits, by pass and by CGU
```

The `codegen` job runs the second and prints, per case, the `-Ztime-passes` row
the peak lands on (`codegen_crate`/`codegen_to_LLVM_IR`) beside the `total` row
that must never be read as a peak, and the peak RSS at `-Ccodegen-units` 1, 16,
64 and 256 with the count of codegen-unit objects each cap actually produced. A
sweep whose object count does not move fails the job: it would price a cap it
never applied.

The `memory` job in `.github/workflows/busty.yml` runs that last command and
gates on `maxrss_kb`, `tree_pss_kb` and `sizes` bytes only. Wall time is
recorded and never gated, because a shared runner cannot claim it; a larger tier
is declined, with the measured reason, when the measured slope says its peak
will not fit in the runner's memory.

## Reproduce

```bash
./scripts/run.sh
```

The runner writes `results/raw.csv`, `results/summary.csv`, phase data, and
regenerates `results/report.md` and `results/report.html`. It builds a small
dependency-bearing app (`anyhow`, `regex`, `serde`, `serde_json`) and uses
nightly only for `-Z time-passes` and frontend-thread measurements.

## Layout

```text
bench/hello/      one-line rustc input
bench/mid/        dependency-free crate with generics, traits, maps, formatting
bench/app/        small Cargo app with real dependencies
bench/fixture/    generated memory tiers (gitignored)
fixtures/tiers.json      memory tiers: line counts, seed, fanout, ceiling
scripts/bench.py  measurement harness
scripts/report.py report generator
scripts/gen_fixture.py   deterministic crate generator
scripts/memory_tiers.py  generate, measure, and gate the memory tiers
scripts/codegen_peak.py  where the codegen peak sits, and whether the CGU cap moves it
results/          raw CSV, summaries, phase data, Markdown + HTML reports
```

Timing uses `perf_counter_ns`; CPU and max RSS come from `wait4`; cargo runs
also poll the process tree for a tree-wide peak RSS. See the report for caveats.

Each row carries the per-process peak and two tree peaks, and they are not the same
number: `maxrss_kb` is the exact per-process high-water mark from `wait4`, `tree_rss_kb`
sums `VmRSS` over the process tree (shared pages counted once per process, so it overstates
a parallel build), and `tree_pss_kb` sums `Pss` from `smaps_rollup` (shared pages split by
mapping). `env` echoes the `-C`/`-Z` flags the case set; `sizes` and `incremental` record
artifact and cache bytes.
