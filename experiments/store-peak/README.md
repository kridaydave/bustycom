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
| **store process peak** (`ru_maxrss` from wait4, kB ÷ 1024) | **220.8 MiB** | 168.6 MiB |
| tree PSS peak (10 ms sampler) | 219.0 MiB | 166.8 MiB |
| **peak ÷ rustc's 1M peak** | **37.7–38.5×** (8,318.6 MiB ÷ 220.8 MiB) | 49.3–50.5× (8,318.6 MiB ÷ 168.6 MiB) |
| store arenas, `reserved`, decimal MB | 111.46 MB | 84.09 MB |
| + the 2.52 MB metadata index term the published rows add | 113.98 MB | 86.61 MB |
| **arena row ÷ rustc's 1M peak** (MiB both sides, after ÷ 1.048576) | 76.5–78.3× (113.98 MB = 108.70 MiB ÷ 8,318.6 MiB) | 100.7–103.0× (86.61 MB = 82.60 MiB ÷ 8,318.6 MiB) |
| **overhead** = peak − arenas (MiB − MiB) | **114.5 MiB** (220.8 MiB − 106.30 MiB) | 88.4 MiB (168.6 MiB − 80.20 MiB) |
| peak ÷ the 831.9–851.0 MiB bar (MiB ÷ MiB) | 3.77–3.85× under (831.9 MiB ÷ 220.8 MiB) | 4.94–5.05× under (831.9 MiB ÷ 168.6 MiB) |

| lines | shape | process peak (MiB) | tree PSS (MiB) | arenas (MB) | overhead (MiB, peak − arenas) | peak ÷ rustc's 1M peak | arena row ÷ rustc's 1M peak |
|---|---:|---:|---:|---:|---:|---:|---:|
| 250,000 | path-row | 57.0 | 55.3 | 27.86 | 30.5 (57.0 MiB − 26.57 MiB) | 145.9–149.2× (8,318.6 MiB ÷ 57.0 MiB) | — (no published row) |
| 250,000 | folded | 44.0 | 41.9 | 21.02 | 24.0 (44.0 MiB − 20.04 MiB) | 188.9–193.2× (8,318.6 MiB ÷ 44.0 MiB) | — (no published row) |
| 500,000 | path-row | 111.7 | 109.7 | 55.73 | 58.6 (111.7 MiB − 53.15 MiB) | 74.5–76.2× (8,318.6 MiB ÷ 111.7 MiB) | — (no published row) |
| 500,000 | folded | 85.4 | 83.8 | 42.05 | 45.3 (85.4 MiB − 40.10 MiB) | 97.4–99.6× (8,318.6 MiB ÷ 85.4 MiB) | — (no published row) |
| 1,000,000 | path-row | 220.8 | 219.0 | 111.46 | 114.5 (220.8 MiB − 106.30 MiB) | 37.7–38.5× (8,318.6 MiB ÷ 220.8 MiB) | 76.5–78.3× (113.98 MB = 108.70 MiB ÷ 8,318.6 MiB) |
| 1,000,000 | folded | 168.6 | 166.8 | 84.09 | 88.4 (168.6 MiB − 80.20 MiB) | 49.3–50.5× (8,318.6 MiB ÷ 168.6 MiB) | 100.7–103.0× (86.61 MB = 82.60 MiB ÷ 8,318.6 MiB) |

| shape | peak per MLOC | intercept | held out 1M: measured / fit | residual |
|---|---:|---:|---:|---:|
| path-row | 218.3 MiB | 2.5 MiB | 220.76 MiB / 221.11 MiB | +0.16% (221.11 MiB ÷ 220.76 MiB − 1) |
| folded | 166.1 MiB | 2.5 MiB | 168.56 MiB / 168.23 MiB | -0.20% (168.23 MiB ÷ 168.56 MiB − 1) |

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
- **Reps:** two per (rung, shape). 1M path row reads 220.72 and 220.81 MiB; 1M
  folded 168.56 and 168.57 MiB. A peak here is a rep range, never one draw.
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
reserved 111,462,744 B and HIR 79,552,496 B (4,972,031 nodes × 16 B), which is
exactly the arena reading in `harness/tests/fixtures/claims/real-source.json` — so
the instrument reproduces the published artifact, not a lookalike.

`peak.json` is the artifact: `rows` (one per tier × shape × rep, each carrying
its rung, shape, instrument and series path), `summary` (medians, slopes, both
ratios), `fingerprint`, `floor`, and `verdict`.
