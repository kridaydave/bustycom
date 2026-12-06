# store-peak

What the flat store's **own process** peaks at while it ingests and queries the
measured 1M-line tier — not what its arenas count.

Every store number the repository published before this directory was an arena
byte counter read inside the store's process (`reserved` / `live`, from
`Store::bytes()`), and the headline ratio divided those **arena bytes** by
**rustc's whole-process peak** (8,318.6–8,509.6 MiB at 1M, two reps, both exit
0 — `experiments/1m-baseline`). Arena bytes against a process peak is not a peak
against a peak. This directory carries the missing measurement, so both bases can
be read side by side and the difference is visible instead of surprising:

<!-- store-peak:claims (rendered from experiments/store-peak/peak.json by scripts/store_peak.py; re-derived and compared by scripts/check_ratios.py) -->
Every figure below is a field of `experiments/store-peak/peak.json`; the ratio cells print both operands and their units, and each pair of operands is in one basis.

| basis | 1M, path row per node | 1M, path folded |
|---|---:|---:|
| **store process peak** (`ru_maxrss` from wait4, kB ÷ 1024) | **201.8 MiB** | 156.0 MiB |
| tree PSS peak (10 ms sampler) | 200.0 MiB | 154.3 MiB |
| **peak ÷ rustc's 1M peak** | **41.2–42.2×** (8,318.6 MiB ÷ 201.8 MiB) | 53.3–54.6× (8,318.6 MiB ÷ 156.0 MiB) |
| store arenas, `reserved`, decimal MB | 91.58 MB | 71.05 MB |
| + the 2.52 MB metadata index term the published rows add | 94.09 MB | 73.57 MB |
| **arena row ÷ rustc's 1M peak** (MiB both sides, after ÷ 1.048576) | 92.7–94.8× (94.09 MB = 89.74 MiB ÷ 8,318.6 MiB) | 118.6–121.3× (73.57 MB = 70.16 MiB ÷ 8,318.6 MiB) |
| **overhead** = peak − arenas (MiB − MiB) | **114.4 MiB** (201.8 MiB − 87.33 MiB) | 88.2 MiB (156.0 MiB − 67.76 MiB) |
| peak ÷ the 831.9–851.0 MiB bar (MiB ÷ MiB) | 4.12–4.22× under (831.9 MiB ÷ 201.8 MiB) | 5.33–5.46× under (831.9 MiB ÷ 156.0 MiB) |

| lines | shape | process peak (MiB) | tree PSS (MiB) | arenas (MB) | overhead (MiB, peak − arenas) | peak ÷ rustc's 1M peak | arena row ÷ rustc's 1M peak |
|---|---:|---:|---:|---:|---:|---:|---:|
| 250,000 | path-row | 52.3 | 50.1 | 22.89 | 30.5 (52.3 MiB − 21.83 MiB) | 159.0–162.6× (8,318.6 MiB ÷ 52.3 MiB) | — (no published row) |
| 250,000 | folded | 41.0 | 38.5 | 17.76 | 24.0 (41.0 MiB − 16.94 MiB) | 203.1–207.7× (8,318.6 MiB ÷ 41.0 MiB) | — (no published row) |
| 500,000 | path-row | 102.1 | 99.8 | 45.79 | 58.4 (102.1 MiB − 43.67 MiB) | 81.5–83.4× (8,318.6 MiB ÷ 102.1 MiB) | — (no published row) |
| 500,000 | folded | 79.2 | 77.3 | 35.52 | 45.3 (79.2 MiB − 33.88 MiB) | 105.1–107.5× (8,318.6 MiB ÷ 79.2 MiB) | — (no published row) |
| 1,000,000 | path-row | 201.8 | 200.0 | 91.58 | 114.4 (201.8 MiB − 87.33 MiB) | 41.2–42.2× (8,318.6 MiB ÷ 201.8 MiB) | 92.7–94.8× (94.09 MB = 89.74 MiB ÷ 8,318.6 MiB) |
| 1,000,000 | folded | 156.0 | 154.3 | 71.05 | 88.2 (156.0 MiB − 67.76 MiB) | 53.3–54.6× (8,318.6 MiB ÷ 156.0 MiB) | 118.6–121.3× (73.57 MB = 70.16 MiB ÷ 8,318.6 MiB) |

| shape | peak per MLOC | intercept | held out 1M: measured / fit | residual |
|---|---:|---:|---:|---:|
| path-row | 199.3 MiB | 2.5 MiB | 201.77 MiB / 201.64 MiB | -0.06% (201.64 MiB ÷ 201.77 MiB − 1) |
| folded | 153.4 MiB | 2.6 MiB | 155.99 MiB / 155.62 MiB | -0.24% (155.62 MiB ÷ 155.99 MiB − 1) |

A ratio is MiB over MiB or MB over MB and never one over the other; the arena row is decimal MB converted by 1.048576 to MiB before it is divided, and the converted operand is printed in the cell.
<!-- /store-peak:claims -->

## The measurement

The tables above are the whole measurement: three numbers per shape per rung,
and nothing that is not one of them.

- **Instrument, process peak:** `ru_maxrss` from `wait4`, kB / 1024 — the exact
  per-process high-water mark, the same basis as every rustc peak in this repo.
- **Instrument, tree PSS:** `harness/core/sampler.TreeSampler` summed over the
  process tree at 10 ms (1 ms for the first 20 ms), through
  `harness/core/exec.py` — the sampler the flat-bundle and rustc captures use. It
  is recorded as a **curve**, not a single number: `rss/<tier>-<shape>-rep<N>.csv`
  is `t_s,tree_rss_kb,tree_pss_kb`, 299–408 samples per 1M run.
- **Instrument, arenas:** the store's own counters, decimal MB, unchanged.
- **Both ratio columns divide by rustc's 1M peak, and only rustc's 1M peak.**
  rustc was measured at 1,000,000 lines and nowhere else, so the 250k and 500k
  cells are how many times that 1M peak fits in a smaller rung's peak — a
  reference point, not a comparison rustc took at those rungs. Every artifact row
  carries `peak_basis_denominator` saying so.
- **Reps:** two per (rung, shape). 1M path row reads 201.87 and 201.68 MiB; 1M
  folded 156.11 and 155.88 MiB. A peak here is a rep range, never one draw.
- **Shape:** `path row` is one HIR arena row per counted node, path roots
  included (`flat_ingest --shape path-row`); `folded` folds a path root into the
  expression that holds it, so the arena reserves and holds `nodes - paths` rows
  (`--shape folded`). Both are real ingests. The folded row used to be a model —
  capacity × (nodes − paths) / nodes — and a model cannot be measured as a
  process, so the store gained the second shape as an ingest before this
  measurement was possible. `experiments/flat-store/tests/shape.rs` pins that the two shapes
  differ by HIR path rows and by nothing else, row by row.
- **Work measured:** `flat_ingest <root> --shape <shape> --query` — the ingest,
  then a lookup pass that resolves every definition by path hash and bounds every
  HIR span against its file: 181,069 definitions all resolved, and 4,972,031
  HIR rows (3,261,385 folded) all bounded inside their file, 0 outside. Both halves run in the process the sampler watches.

## Slope, and how far the fit is worth trusting

The rung table carries the fit itself: slope, intercept, and the residual of the same
least-squares model refitted on 250k and 500k and then asked to predict 1M. Three
rungs, so the 1M row is a measured point on a measured line rather than a lone value.
The fit is printed with the row and never used to pass a gate.

## What is in the numbers, and what is not

- **`overhead` is the point.** Peak minus arenas is the store's ingest harness,
  the lexer text, the file reads, the interner growth and the query pass: the cost
  a rewrite running this shape would also pay.
- **A fork floor rides on every peak.** `exec.run` forks, so `ru_maxrss`
  starts at the driver's own resident set; `/bin/true` down the same path is that
  floor, measured per run (6.5 MiB in the committed artifact; 20 MiB on a loaded
  device and 36–44 MiB on the CI runner). It is reported, never subtracted.
- **The +2.52 MB metadata term is not in the process.** The published 1M rows
  (113.98 MB / 86.61 MB) are arena counters **plus** a metadata index term
  (113.98 − 111.46 and 86.61 − 84.09 both give 2.52 MB) that models decoded
  metadata the store does not hold. `overhead` subtracts only what the arenas
  hold; the arena-basis column adds the term so it reproduces the published ratio
  exactly rather than disagreeing with it. It is applied **at 1M only** — PG-6 has
  no row below 1M, so the smaller rungs read `—` there rather than wearing an
  index term that was never published for them.
- **Store only.** No type-checking, no codegen, no metadata arena, no LLVM. This
  is the store's process against rustc's process. The block at the top of this
  page prints how far the peak sits under the bar a ten-times goal sets, with both
  operands in MiB; that is a store process against a compiler process, only one of
  which does type-checking and codegen, so it is a reference and not a like-for-like
  win.
- **Every ratio on this page is rendered, not typed.** `scripts/check_ratios.py`
  re-derives the block from the artifact and fails when a number has been edited by
  hand, when a ratio line does not print both operands in one unit, or when a ratio
  appears outside a block.

## Reproduce

```bash
./experiments/store-peak/reproduce.sh                 # all three rungs, 2 reps
TIERS=1m REPS=1 ./experiments/store-peak/reproduce.sh # the headline rung only
```

`reproduce.sh` regenerates the tiers from `scripts/gen_fixture.py` (seed 20261203,
8,570 files / 25,541,619 B at 1M), measures them with the instrument above, and
compares the **fingerprint**: every fixture digest and every byte counter the
store reads. Process peaks move with the host, so they are shown beside the
committed ones rather than compared; a moved fingerprint means the committed
peaks no longer describe the tree, and the run exits **2** naming the field
(`tier 1m.sha256`, `1m/path-row.reserved_bytes`, …). The 1M fingerprint here is
reserved 91,574,620 B and HIR 59,664,372 B (4,972,031 nodes × 12 B), which is
exactly the arena reading in `harness/tests/fixtures/claims/real-source.json` — so
the instrument reproduces the published artifact, not a lookalike.

`peak.json` is the artifact: `rows` (one per tier × shape × rep, each carrying
its rung, shape, instrument and series path), `summary` (medians, slopes, both
ratios), `fingerprint`, `floor`, and `verdict`.
