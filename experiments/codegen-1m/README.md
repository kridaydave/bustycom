# codegen-1m — what the ~2.4 GB inside `codegen_crate` is made of

The plan's 1M baseline puts **5,971.1 → 8,031.6 MB** between
`monomorphization_collector_graph_walk` and `codegen_to_LLVM_IR`: about **2.4 GB
built inside one pass**, against a 10× budget of 832-851 MB for the whole process.
Every structural decision after that measurement — an out-of-process codegen pool,
a per-item feed to LLVM, a smaller codegen-unit split — was a guess about what that
number is. This directory is the measurement that opens it.

One artifact per invocation answers three questions from measured rows and nothing
else:

- **Split** — the increment divided by the pass windows that hold it, with LLVM's
  payload bounded below by the bitcode the same build wrote.
- **Shape** — whether the peak is one codegen unit's build or N of them summed,
  measured by the same crate at 1, 16, 64 and 256 units and at 1 and 4 workers.
- **Scaling** — the same two numbers at every rung measured, so "flat per worker"
  and "grows with the crate" are distinguishable.

## The instrument

`harness/core/runner.py`'s `codegen_split` probe, driven by
`scripts/codegen_split.py`. A case compiles one rung with:

- `-Ztime-passes -Ztime-passes-format=json`, **the whole table kept as its own
  artifact** (no capture window — the M6 defect was a 4 MB capture that dropped the
  one row the measurement existed to find);
- every `time:` row **stamped as it arrives** on a pipe, so each row becomes a
  window `[end - duration, end]` on the same clock as the sampler;
- the existing **10 ms whole-tree RSS/PSS sampler** over the rustc process tree.

The probe reads the highest sample inside each codegen row's window, so a peak is
attributed to a sub-phase and to a worker count rather than to a gap between two
boundary readings. `codegen_row_present` fails a case whose table has no
`codegen_crate` row; the driver fails if any arm's artifact lacks it, and fails on
a rung that produced no arm at all, so an empty plan can never read as a pass.

Two facts about rustc 1.96.1 that shaped the instrument, both measured:

- `-Ztime-passes` emits **no** `LLVM_module_optimize`, `LLVM_module_codegen` or
  `optimize` rows (57 activities, enumerated in the artifact's
  `rows_expected`). The codegen children that exist are `codegen_to_LLVM_IR`,
  `LLVM_passes`, `join_worker_thread`, `finish_ongoing_codegen` and `link_binary`.
- measureme's `summarize` is not in the crates.io registry for this toolchain
  (`measureme` 12 ships no binary), so the self-profile query table is taken only on
  a host that has the git build of it, and only at ≤500k where the profiler fits
  beside the build. The artifact carries `query_table.present: false` with the
  reason on every rung that has no profile, never an empty table that reads like
  "no codegen query ran".

## The published block

Rendered from the evidence artifacts by `scripts/codegen_split.py` and re-derived,
character for character, by `scripts/check_codegen_claims.py`, which runs in CI. A
number below that the artifacts do not carry fails the job.

<!-- codegen-split:claims (rendered from the evidence artifacts by scripts/codegen_split.py; re-derived and compared by scripts/check_codegen_claims.py) -->
| rung | lines | frontend at codegen start | codegen increment | IR build | CGU-split share of it | peak | per worker |
|---|---:|---:|---:|---:|---:|---:|---:|
| 100k | 100,000 | 725.8 MB | 362.9 MB | 1088.7 MB | 227.2 MB (59.3%) | 1123.6 MB | unclaimable |
| 500k | 500,000 | 3106.8 MB | 1881.0 MB | 4987.8 MB | 1055.7 MB (55.6%) | 4996.5 MB | unclaimable |
| 1m | 1,000,000 | 6043.6 MB | 3574.6 MB | 9618.3 MB | 1955.8 MB (53.1%) | 9655.2 MB | unclaimable |
<!-- /codegen-split:claims -->

## What the rows mean

- **frontend at codegen start** — `codegen_crate`'s `rss_start`: everything the
  process already holds when codegen begins. C1's row, and no codegen work touches it.
- **codegen increment** — `codegen_to_LLVM_IR.rss_end - codegen_crate.rss_start`:
  what the phase builds. `-Ztime-passes` reports a pass's RSS when it ends, and this
  row's end is the instant every module has been built.
- **IR build** — `codegen_to_LLVM_IR.rss_end` itself, the level the built modules
  leave resident.
- **CGU-split share** — the same crate and worker count at `-Ccodegen-units=1`
  against 16. One module holds the whole crate; sixteen hold sixteen modules, each
  with its own copies of the shared generics and its own LLVM state. The difference
  is addressable by policy, and it is not LLVM's payload.
- **peak** — `ru_maxrss` from `wait4`, exact, median of three interleaved reps on
  the arms the per-worker number rests on.
- **per worker** — `(P4 - P1) / 3`, printed as `unclaimable` when it sits inside
  the spread between identical builds of the default arm, which is the M6 rule.

## What it does not show

- No wall-time claim. Every host here is shared; RSS and bytes only.
- The 1M rung is not self-profiled: the profile's own overhead does not fit beside
  an 8.5 GB build on a 13 GB runtime. The query table stops at 500k and the row
  says so.
- The per-item-feed ceiling is not measured here. What is measured is the CGU
  duplication and the single-module payload; a feed that holds less than one crate
  is a different instrument, and this report does not price it.

## Reproduce

```sh
./experiments/codegen-1m/reproduce.sh          # every rung, ~2 h on 2 cores
TIERS=1m ./experiments/codegen-1m/reproduce.sh # the headline rung, ~13 GB RSS
```

`reproduce.sh` checks each rung's tree digest against
`evidence/fingerprints.json` and exits 2 on a mismatch, so a different crate can
never produce numbers that look like these.
