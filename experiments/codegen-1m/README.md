# codegen-1m — what the 2.06-3.57 GB inside `codegen_crate` is made of

The plan's 1M baseline puts **5,971.1 → 8,031.6 MB** between
`monomorphization_collector_graph_walk` and `codegen_to_LLVM_IR` — 2,060.5 MB, and
this measurement puts the same window at **3,574.6 MB**, the difference being the
instrument (below) — against a 10× budget of 832-851 MB for the whole process.
This directory measures that phase, prices the levers, and — because the answer
turned on it — prices its own instrument: the 1M peak without any instrument is
8,354.4-8,688.7 MB, and with `-Ztime-passes` it is 9,655.2 MB.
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
| rung | lines | frontend at codegen start | codegen increment | IR build | CGU-split share of the 1-worker increment | peak | per worker |
|---|---:|---:|---:|---:|---:|---:|---:|
| 100k | 100,000 | 725.8 MB | 362.9 MB | 1088.7 MB | 227.2 MB of 383.3 MB (59.3%) | 1123.6 MB | unclaimable |
| 250k | 250,000 | 1631.0 MB | 801.8 MB | 2432.8 MB | 594.5 MB of 1023.0 MB (58.1%) | 2477.2 MB | unclaimable |
| 500k | 500,000 | 3106.8 MB | 1881.0 MB | 4987.8 MB | 1055.7 MB of 1899.5 MB (55.6%) | 4996.5 MB | unclaimable |
| 1m | 1,000,000 | 6043.6 MB | 3574.6 MB | 9618.3 MB | 1955.8 MB of 3685.5 MB (53.1%) | 9655.2 MB | unclaimable |
<!-- /codegen-split:claims -->

## Which rungs carry which arms

| rung | arms measured | sweep |
|---|---|---|
| 100k | 7: 1/16/64/256 units, 1 and 4 workers, save-temps, opt 3 | full |
| 250k | 5: 1 unit at 1 worker, 16 units at 1 and 4 workers, 64 and 256 units at 4 workers; three reps on the 1-unit and both 16-unit arms | full |
| 500k | 7: as 100k, plus the opt-3 arm at two reps | full |
| 1m | 3: 16 units at 1 and 4 workers and 1 unit at 1 worker, three reps each | 1 against 16 only; 64 and 256 units were not measured |

The 1M rung is the headline and it carries the split, the shape (1 against 16) and
the per-worker number. It does not carry the 64/256-unit points, and its artifact
says `arms_measured: 3` and `cgu_spread_kb: null` rather than a spread computed
from one arm. The 64/256 points are measured at 100k, 250k and 500k, where they
show the peak rising with the unit count.

## The 2.4 GB, reconciled — and the instrument's own cost

The plan's 2.4 GB was read as one interval from one run: 5,971.1 → 8,031.6 MB,
which is **2,060.5 MB**, from a run whose process peak was 8,368.1 MB. On the same
tree this decomposition reads 6,043.6 → 9,618.3 MB (**3,574.6 MB**) with a 9,655.2 MB
peak. Same crate (digest `cc9105bc…`), two different increments, and the reason is
not the compiler:

| instrument | 1M peak, `ru_maxrss` | reps |
|---|---:|---|
| none (`evidence/plain-1m.json`, written by `scripts/plain_peak.py`) | 8,354.4, 8,688.7 MB at 4 workers; 8,509.5, 8,614.6 MB at 2 | 4 |
| `-Ztime-passes` + stamped rows + 10 ms sampler | 9,655.2 MB (`cgu16-t4`), 9,909.8 MB (`cgu16-t1`) | 3 each |

<!-- codegen-split:control (rendered from evidence/plain-1m.json and evidence/1m.json by scripts/codegen_split.py) -->
| thread count | no instrument (median of reps) | instrumented | difference |
|---:|---:|---:|---:|
| 2 | 8562.0 MB | - | - |
| 4 | 8521.5 MB | 9655.2 MB | +1133.7 MB |

Unmatched (no plain rep at that thread count, so not a difference of one experiment): cgu16-t1 9909.8 MB
<!-- /codegen-split:control -->

The matched comparison is the four-worker one; the one-worker instrumented arm has
no plain rep at the same thread count and is printed as unmatched rather than
subtracted. The plain rows land where `experiments/1m-baseline` and BUST-39 did
(8,318.6-8,509.6 MB). So the 1M tier's cost is **~8.35-8.69 GB**, the plan's
8,368.1 MB peak was a plain run, and the 3,574.6 MB increment is an **upper bound**:
part of it is the table's own retention, and the honest range for the phase's
increment at 1M is 2.06 GB (the plan's boundary pair, no instrument) to 3.57 GB
(this instrument).

What does not depend on that offset is the **ratio**, because both arms are measured
inside the same instrument: the 16-way split's duplication is **53.1%** of the
one-worker increment it is measured on — 1,955.8 MB of **3,685.5 MB**, both on
`cgu16-t1` — 55.6% at 500k and 58.1% at 250k, each against that rung's one-worker
increment, printed beside it above. That denominator is not the codegen-increment
column, which is the four-worker `cgu16-t4` arm's increment (3,574.6 MB at 1M): the
split cost is measured at one worker, so it is not a share of another arm's
increment. That ratio is
the finding, and it is what the recommendation rests on. What the report must not
do is quote 9,655.2 MB as the tier's peak; it is the peak *with the instrument*, and
the plain row above is the tier.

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
  is addressable by policy, and it is not LLVM's payload. Its denominator is the
  same rung's `cgu16-t1` increment, printed beside it, not the four-worker increment
  in the column to its left.
- **peak** — `ru_maxrss` from `wait4`, exact, median of three interleaved reps on
  the arms the per-worker number rests on.
- **per worker** — `(P4 - P1) / 3`, printed as `unclaimable` when it sits inside
  the spread between identical builds of the default arm, which is the M6 rule,
  or when that spread is unknown because the arm has only one rep.

## What it does not show

- No wall-time claim. Every host here is shared; RSS and bytes only.
- The 1M rung is not self-profiled: the profile's own overhead does not fit beside
  an 8.5 GB build on a 13 GB runtime. The query table stops at 500k and the row
  says so.
- The increment's **slope per line is flat only at ≥250k within a host**. At 100k
  the increment is 253.4-362.9 MB across two hosts — 7-10% of the frontend it is a
  difference of — so the 100k point is the noisiest and the 500k and 1M points are
  what the scaling claim rests on.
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
