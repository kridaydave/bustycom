# 1M-baseline — what rustc costs to compile 1,000,000 lines

The repository's tiers stop at 500k because that is the largest crate the CI runner holds. This
directory is the measurement that goes past it: **1,000,000 lines of rustc, peak `ru_maxrss` 8,318.6
and 8,509.6 MB on two reps, exit 0 both times**, on a free Colab CPU runtime.

Every number here was measured once, on the date the runtime block gives, and the logs are the run's
own stdout. No number in this file is a projection or a fit; where a figure is an increment between
two measured tiers it says so. The measurement is BUST-39; the report is `reports/BUST-39.md` in the
crew drive, and this directory is what makes it checkable from the repository rather than from one
machine's scratch disk.

Each block below is rendered from the committed logs and evidence in this directory by
`scripts/check_1m_baseline.py --write`, and re-derived from them by the same script in CI: a figure
cannot move without the logs moving with it, and a figure that leaves its block fails the check.

## The runtime and the toolchain

From `logs/01-runtime-specs-and-toolchain.log` (`scripts/01_specs_install.py`), with the
`MemAvailable` range taken from the arms' own logs:

<!-- 1m-baseline:runtime rendered from logs/ and evidence/ by scripts/check_1m_baseline.py; re-derived and compared by the same script -->

| item | reading |
|---|---|
| memory | `MemTotal` 12,975 MB, `MemAvailable` 11,905–11,943 MB before each arm, swap 0 |
| cores | `nproc` 2, `AMD EPYC 7B12` |
| disk | 108 GB, 690 MB used (the log's `df` row) |
| software | Python 3.13.18, kernel 6.6.159+ |
| peak basis | `wait4(2)` `ru_maxrss` in kB, printed as `kB / 1024`, so MB is MiB |
| measured on | 2026-12-04, from the report; no log carries a timestamp |

```
rustc 1.96.1 (31fca3adb 2026-06-26)
binary: rustc
commit-hash: 31fca3adb283cc9dfd56b49cdee9a96eb9c96ffd
commit-date: 2026-06-26
host: x86_64-unknown-linux-gnu
release: 1.96.1
LLVM version: 22.1.2
cargo 1.96.1 (356927216 2026-06-26)
```

The mid-run `VmRSS` sampler agrees with `ru_maxrss` to 0.013% on the worst of the ten rows (7,684,520 kB on 7,685,540 kB, the `obj` arm at 1M).
<!-- /1m-baseline:runtime -->

Installed with `sh rustup.sh -y --profile minimal --default-toolchain 1.96.1 --no-modify-path`, the
same release the 100k and 500k baselines are on.

**Peak is `wait4(2)` `ru_maxrss` in kB, printed as `kB / 1024`**, so "MB" throughout is MiB — the
repository's own basis (`harness/core/runner.py`), the one the 500k figure is on. A mid-run
`/proc/<pid>/status` `VmRSS` sampler runs alongside every arm as a cross-check, and the runtime block
gives the worst disagreement between the two instruments over the ten rows.

## The fixture

The crate is the repository's own `costs-10x` shape, `fixtures/tiers.json` — seed, fanout and leaf
count as the fingerprint block gives them, edition 2024 — rendered with the committed generator, not
a copy of one:

<!-- 1m-baseline:fixture rendered from logs/ and evidence/ by scripts/check_1m_baseline.py; re-derived and compared by the same script -->

| tier | lines (`wc -l`) | files | source bytes | canonical `sha256` | tree digest |
|---|---:|---:|---:|---|---|
| 750k | **750,000** | 6,429 | 19,133,260 B (18.2 MiB) | `838076dbedba4179a473e0d9de5ef45a5a6ae03c43d6dc99c176d69d2b377272` | `34d1a6a52c2d98fa67454dd650fa6baf2f5f8a3c6b9c1906bc273264ab326456` |
| 1M | **1,000,000** | 8,570 | 25,541,624 B (24.4 MiB) | `df8d63750033eb37c9a67862e40c39e920600321e984e186d0589ba83d9e4669` | `cc9105bc391c117fd3d42b92220c75a85f1c2c63ce28d88e0892d53d6b37b816` |

seed **20261203**, fanout 8, `leaf_items` 8, rendered with the committed generator:

```bash
./scripts/gen_fixture.py --lines 750000  --out ~/busty1m/bench/fixture/750000
./scripts/gen_fixture.py --lines 1000000 --out ~/busty1m/bench/fixture/1000000
```
<!-- /1m-baseline:fixture -->

The tree digest is `find . -name '*.rs' | LC_ALL=C sort | xargs sha256sum | sha256sum` over the
rendered tree. The line counts are exactly 1,000,000 and 750,000, and the tree digest was computed on
the device and on the runtime and **matches**, so the compiler saw the bytes the generator renders.
(The CI ladder renders the same shape under the tier name `1m` rather than `1000000`, which is five
bytes shorter in the generated header line and nothing else: the same file count and line count as
the block above.)

Re-rendering both tiers from this commit on the device on 2026-12-04 reproduces both digests and both
line counts (a couple of seconds of Python over the 1M tree's source bytes), which is the fingerprint
a re-run has to match. The generated tree itself is not committed — `bench/fixture/` is gitignored, and
the generator plus the seed is the definition.

## The arms, and both reps of the peak

<!-- 1m-baseline:arms rendered from logs/ and evidence/ by scripts/check_1m_baseline.py; re-derived and compared by the same script -->

Every arm is `rustc --edition 2024 --crate-name fixture_<tier> --crate-type lib <src>/src/lib.rs -o <out>/<artifact>` plus the flags in its row, with `RUSTC_BOOTSTRAP=1` in the environment, which is how `-Z` runs on stable here (`harness/core/runner.py`). The full command line is the `cmd` field of every `RESULT` row in the logs.

| tier | arm (flags after the common prefix) | `ru_maxrss` kB | MB | wall s | artifact B | log |
|---|---|---:|---:|---:|---:|---|
| 750k | `rlib`, no extra flags — rep 1 | 6,657,652 | **6,501.6** | 128.69 | 556,813,262 | `logs/04-1m-rlib-rep1.log` |
| 750k | `rlib`, no extra flags — rep 2 | 6,558,884 | **6,405.2** | 127.53 | 556,813,262 | `logs/04b-1m-rlib-rep2.log` |
| 750k | `time_passes`: `-Z time-passes -Z time-passes-format=json` | 6,639,416 | 6,483.8 | 111.72 | 556,813,262 | `logs/03-750k-arms.log` |
| 750k | `metadata`: `-Copt-level=0 --emit=metadata` | 4,013,680 | 3,919.6 | 51.46 | 80,394,390 | `logs/03-750k-arms.log` |
| 750k | `obj`: `-Copt-level=0 --emit=obj` | 5,909,000 | 5,770.5 | 107.94 | 212,251,992 | `logs/03-750k-arms.log` |
| 1M | `rlib`, no extra flags — rep 1 | 8,518,232 | **8,318.6** | 163.15 | 749,295,164 | `logs/04-1m-rlib-rep1.log` |
| 1M | `rlib`, no extra flags — rep 2 | 8,713,836 | **8,509.6** | 167.64 | 749,295,164 | `logs/04b-1m-rlib-rep2.log` |
| 1M | `time_passes`: `-Z time-passes -Z time-passes-format=json` | 8,568,904 | 8,368.1 | 161.07 | 749,295,164 | `logs/03-1m-arms.log` |
| 1M | `metadata`: `-Copt-level=0 --emit=metadata` | 5,289,852 | 5,165.9 | 60.48 | 111,869,333 | `logs/03-1m-arms.log` |
| 1M | `obj`: `-Copt-level=0 --emit=obj` | 7,685,540 | 7,505.4 | 154.10 | 283,431,104 | `logs/03-1m-arms.log` |

Every arm exits 0. `rlib` is the arm the repository's ceiling is stated against, and it is the only arm with two reps: **the 1M peak is quoted as 8,318.6–8,509.6 MB, never as a single draw**.

Each spread is `(max − min) ÷ min` over that tier's two `rlib` reps: **195,604 kB ÷ 8,518,232 kB** at 1M (2.30%) and **98,768 kB ÷ 6,558,884 kB** at 750k (1.51%).

`-Z time-passes` reads 6,639,416 kB at 750k and 8,568,904 kB at 1M, which is inside the `rlib` reps' own spread at both tiers: against `rlib` rep 1 the flag moves the peak by −0.27% (6,639,416 kB on 6,657,652 kB) at 750k and +0.59% (8,568,904 kB on 8,518,232 kB) at 1M.

The `rlib` artifact is byte-identical with and without the flag (556,813,262 B at 750k, 749,295,164 B at 1M), so the `time_passes` arm and the `rlib` arm are interchangeable within the reps' own spread.
<!-- /1m-baseline:arms -->

## Where the peak sits: the pass tables, trimmed

`evidence/tp-750k.stderr` and `evidence/tp-1m.stderr` are `-Z time-passes` rows from the two
`time_passes` arms. **Each is trimmed from 57 pass rows to the 6 the report cites** — `expand_crate`,
`monomorphization_collector_graph_walk`, `partition_and_assert_distinct_symbols`, `codegen_to_LLVM_IR`,
`codegen_crate` and `total` — to keep the commit small; the first line of each file says so, and the
dropped rows are the passes the report does not quote (`AST_validation`, `late_resolve_crate`,
`type_check_crate`, `LLVM_passes`, the `link*` rows and about forty more).

`rss_end` at those boundaries, 750k → 1M:

<!-- 1m-baseline:peak rendered from logs/ and evidence/ by scripts/check_1m_baseline.py; re-derived and compared by the same script -->

| boundary | 750k → 1M, MB |
|---|---:|
| `expand_crate` | 1,104.6 → 1,459.0 |
| `monomorphization_collector_graph_walk` | 4,529.2 → 5,971.1 |
| `partition_and_assert_distinct_symbols` | 4,671.2 → 6,129.3 |
| `codegen_to_LLVM_IR` / `codegen_crate` (highest recorded) | 6,224.0 → **8,031.6** |
| process peak (`ru_maxrss`, the `time_passes` arm) | 6,483.8 → **8,368.1** |

The highest boundary is 336.4 MB under the process peak at 1M, so the high-water mark sits inside `codegen_to_LLVM_IR` / `codegen_crate` and above every row of the table. rustc's own `total` row reports 291.5 MB at 1M.
<!-- /1m-baseline:peak -->

## What is not here

- **The artifacts.** The 1M rlib and its rmeta stayed on the runtime; only their byte counts are
  recorded, in the arm rows above.
- **The fixture source**, the generated `.rs` tree above — gitignored, regenerated from the seed.
- **A second session.** One runtime, never re-created: the wall times above are from one machine and
  are not compared against the CI host's, because the CPUs differ and wall is not claimable.
- **A keyed row for `metadata` and `obj` beyond one rep each.** They are recorded, not gated.

## Reproducing

`./reproduce.sh` on a fresh CPU runtime like the one the runtime block records. It prints the
runtime, installs rustc 1.96.1 if it is absent, renders both fixtures from the committed generator,
**fails on a tree-digest mismatch** instead of measuring a different crate, then runs `03_measure.py`
and `04_rlib.py` twice. About 25 minutes on 2 cores.

```bash
TIERS=1000000 ./reproduce.sh     # the 1M tier only
```

`scripts/` holds the four drivers exactly as they ran (`01_specs_install.py`, `02_gen.py`,
`03_measure.py`, `04_rlib.py`); `logs/` holds their stdout verbatim — a byte copy each of the
runtime's `01.log`, `02.log`, `03_750.log`, `03_1m.log`, `04.log` and `04b.log`.

## What this number is for

<!-- 1m-baseline:ceiling rendered from logs/ and evidence/ by scripts/check_1m_baseline.py; re-derived and compared by the same script -->

The programme's target is 10× under rustc's measured peak, so a tenth of it is **831.9–851.0 MB** (the 1M reps' 8,318.6 MB ÷ 10 and 8,509.6 MB ÷ 10) for the whole compiler at 1,000,000 lines.
<!-- /1m-baseline:ceiling -->

`experiments/flat-store/README.md` measures the store prototype against a stricter internal target and
explains how the two relate.
