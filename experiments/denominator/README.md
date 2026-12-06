# denominator — what `rustc` costs, as a process, across rungs

Everything the 10× programme claims is a ratio, so the first artefact it needs
is an honest denominator: peak memory of the reference compiler, measured the
same way on every rung it is asked about. This directory is that instrument.

Each rung is one build, run clean (`CARGO_INCREMENTAL=0`, a fresh target
directory per arm), and every rung is read three ways:

- **the build peak, basis A** — the sum of every live process's own `VmHWM`,
  sampled at 10 ms and maxed over the run. Additive, so it can never understate
  what was resident at that instant.
- **the build peak, basis B** — tree `Pss` from `smaps_rollup` at the same 10 ms
  cadence. Shared pages are split by mapping, so a parallel build is not
  double-counted; this is the basis a ratio should be read on.
- **`ru_maxrss` from `wait4`** — the kernel's high-water for the widest single
  process in the tree, which is the field `/usr/bin/time -v` prints. It can
  never see two processes at once, so it is a floor and a cross-check on the
  sampler, never the build peak.

Per-crate peaks come from a `RUSTC_WRAPPER` that records each rustc's own
`ru_maxrss`. The sum of crates is not the build peak — it counts siblings that
never overlapped — but the distribution names which crates dominate.

Wall time is recorded and never claimed: this host's `noise.level` is `busy`,
so a wall clock here is an observation, not a measurement.

A build's peak also moves for a reason that is not noise: how many crates cargo
has alive at one instant depends on how fast each one runs, so the same clean
build reads differently on a busy box and a quiet one. The `prior readings`
column keeps every earlier reading of that host and rung instead of replacing
it. A **ladder** row repeats to a couple of percent; a **whole-crate** row does
not — CI's two readings of blueline's dev arm are 1180.3 and 985.1 MiB. The
ladder is the series to quote a ratio on; a blueline row is what that build cost
that day.

## The swap point

The compiler is whatever `RUSTC` names. Rungs are data in `plan.json`; no script
here names a compiler, only the flags rustc's CLI defines, so the same plan
measures any compiler that accepts that CLI with one variable changed:

```
RUSTC=/path/to/busty ./scripts/measure.py run --rungs all --out /tmp/busty.json
```

The toolchain pin in `plan.json` (`RUSTUP_TOOLCHAIN`) travels with `RUSTC` so
that `rustc -V` on a row is the compiler that actually ran.

## The pin

<!-- denominator:pin (rendered from results/denominator.json by scripts/measure.py; re-derived by --check) -->
| field | value |
|---|---|
| repository | `https://github.com/kridaydave/blueline.git` |
| commit | `aeb21c7b0b016d83613efe890a18004cb5346725` |
| `Cargo.lock` sha256 | `18ca91c22acdccf077b1732daa70626bcd3c824950bfe62b070b42978bf48d4a` |
| lines of Rust | 58,564 |
| compiler (`RUSTC`) | `rustc 1.97.1 (8bab26f4f 2026-07-14)` |
| toolchain pin | `1.97.1` |
| edition | 2024 |
| host `device` | Intel(R) Core(TM) i3-1005G1 CPU @ 1.20GHz · 4 threads · 7725.3 MiB total, 3123.7 MiB available at the start · kernel 7.2.15-4-omarchy · noise busy · `rustc 1.97.1 (8bab26f4f 2026-07-14)` · `cargo 1.97.1 (c980f4866 2026-06-30)` |
| host `ci` | AMD EPYC 7763 64-Core Processor · 4 threads · 15983.9 MiB total, 14836.2 MiB available at the start · kernel 7.0.0-1020-azure · noise quiet · `rustc 1.97.1 (8bab26f4f 2026-07-14)` · `cargo 1.97.1 (c980f4866 2026-06-30)` |
<!-- /denominator:pin -->

`blueline` is pinned at a commit, and its `Cargo.lock` is pinned by sha256:
`reproduce.sh` and `measure.py verify` refuse to compare numbers across a
moved pin.

## The ladder

One generated crate per rung, compiled by the same `rustc` with the same flags
(`--edition 2024 --crate-type lib`), from the deterministic generator in
`harness/core/fixture.py` and the seed in `fixtures/tiers.json`. `10k`, `100k`,
`500k` and `1m` are this repository's named tiers; `50k` and `250k` are
intermediate sizes of the same generator, added here so the curve is read at
more than four points. Which of them a given artifact holds depends on the box:
`500k` and `1m` were not run on this device, which had a few gigabytes free while
the ladder ran, and arrive with the first merged CI artifact.

<!-- denominator:ladder (rendered from results/denominator.json by scripts/measure.py; re-derived by --check) -->
| rung | host | lines | sum of `VmHWM` (MiB) | tree PSS 10 ms (MiB) | PSS KiB/line | fitted residual | own peaks, sum over crates (MiB) | wall (s, unclaimable) | prior readings (MiB) | bytes |
|---|---|---:|---:|---:|---:|---:|---:|---:|---|---:|
| `tier-10k` | ci | 10,000 | **296.1** | 288.8 | 29.57 | -32.6% | 294.6 | 1.0 | 289.7 | 6.5 MiB |
| `tier-10k` | device | 10,000 | **211.3** | 208.6 | 21.36 | -26.8% | 210.9 | 1.5 | — | 6.5 MiB |
| `tier-50k` | ci | 50,000 | **675.5** | 667.1 | 13.66 | -5.2% | 674.0 | 5.2 | 674.9 | 33.7 MiB |
| `tier-50k` | device | 50,000 | **641.5** | 634.0 | 12.98 | +6.0% | 641.5 | 10.9 | — | 33.7 MiB |
| `tier-100k` | ci | 100,000 | **1186.7** | 1180.7 | 12.09 | +6.8% | 1185.2 | 10.6 | 1172.0 | 68.1 MiB |
| `tier-100k` | device | 100,000 | **1059.2** | 1048.7 | 10.74 | +3.7% | 1059.2 | 23.6 | — | 68.1 MiB |
| `tier-250k` | ci | 250,000 | **2303.6** | 2300.1 | 9.42 | +0.1% | 2302.1 | 27.1 | 2325.3 | 178.2 MiB |
| `tier-250k` | device | 250,000 | **2232.6** | 2231.4 | 9.14 | -0.9% | 2232.6 | 49.2 | — | 178.1 MiB |
| `tier-500k` | ci | 500,000 | **4401.3** | 4397.9 | 9.01 | +2.4% | 4399.7 | 57.2 | 4309.5 | 358.1 MiB |
| `tier-1m` | ci | 1,000,000 | **8323.1** | 8223.0 | 8.42 | -0.7% | 8321.6 | 120.8 | 8115.0 | 714.9 MiB |
| **fit tree PSS, `ci`** | ci | | | | 7.98 MiB/kLOC · b=303.1 MiB · max residual 32.6% over 6 rows | | | | |
| **fit tree PSS, `device`** | device | | | | 8.28 MiB/kLOC · b=181.8 MiB · max residual 26.8% over 4 rows | | | | |
| **fit sum VmHWM, `ci`** | ci | | | | 8.07 MiB/kLOC · b=296.7 MiB · max residual 27.4% over 6 rows | | | | |
| **fit sum VmHWM, `device`** | device | | | | 8.27 MiB/kLOC · b=188.7 MiB · max residual 28.5% over 4 rows | | | | |
<!-- /denominator:ladder -->

The fit is a least-squares line over the **measured** rows only, printed with
each row's residual because a projection's error is a property of the series:
the fixture ladder is self-similar, so its slope is a property of this
generator's shape, not of real crates. No row here is extrapolated — every
figure is a rung an arm actually ran.

## blueline, a real crate

`kridaydave/blueline` at the pinned commit: 58,564 lines of Rust, edition 2024,
`[profile.dev] opt-level = 1`, `[profile.release] lto = true, strip = true`.
`cargo build` and `cargo build --release`, each clean, each with its own fresh
target directory, `-j` at the host's core count.

<!-- denominator:blueline (rendered from results/denominator.json by scripts/measure.py; re-derived by --check) -->
| arm | host | sum of `VmHWM` (MiB) | tree PSS 10 ms (MiB) | `wait4` maxrss (MiB) | `time -v` maxrss (MiB) | sampler's largest process (MiB) | largest process at the peak | rustc units | crates | wall (s, unclaimable) | prior readings (MiB) |
|---|---|---:|---:|---:|---:|---:|---|---:|---:|---|---|
| `dev` | ci | **1724.6** | 985.1 | 750.0 | 750.0 | 745.9 | `rustc` (`rustls`) | 159 | 155 | 104.1 | 1180.3 |
| `dev` | device | **1406.0** | 1095.1 | 688.2 | — | 684.9 | `cc1` | 159 | 155 | 278.7 | — |
| `release` | ci | **1589.4** | 1156.8 | 736.7 | 736.7 | 734.3 | `cc1` | 159 | 155 | 126.2 | 1154.7 |
| `release` | device | **1396.5** | 1091.2 | 725.3 | — | 720.3 | `cc1` | 159 | 155 | 321.7 | — |

| dependency figure | value |
|---|---|
| packages in `Cargo.lock` | 202 |
| unique crate names | 196 |
| resolve nodes | 202 |
| direct dependencies of `blueline` | 24 |
| workspace members | blueline |
| `Cargo.lock` sha256 | `18ca91c22acdccf077b1732daa70626bcd3c824950bfe62b070b42978bf48d4a` |

| artefacts under `target/` | `ci` dev (MiB) | `device` dev (MiB) | `ci` release (MiB) | `device` release (MiB) |
|---|---:|---:|---:|---:|
| total bytes | 369.4 | 367.3 | 319.8 | 315.2 |
| `.rlib` | 185.5 | 184.7 | 164.2 | 162.5 |
| `.rmeta` | 80.0 | 80.0 | 87.4 | 87.4 |
| `.o` | 5.1 | 4.3 | 7.9 | 6.3 |
<!-- /denominator:blueline -->

The `largest process at the peak` column says who held it. Where it reads
**`cc1`** the peak is `rusqlite`'s bundled SQLite amalgamation being compiled —
a step cargo runs from a build script, outside `RUSTC_WRAPPER`, which no `RUSTC`
replacement touches; where it reads **`rustc`** it is a Rust crate's own
compile. So a blueline row is a **whole-process** basis that includes blueline's
C dependency, while a ladder row is a **pure-rustc** basis. A ratio against a
compiler's memory should be read on the ladder, and a ratio against "the cost of
building blueline" should say which of the two it means.

`wait4` and `time -v` print the same kernel field (`ru_maxrss`, the widest
single process in the reaped tree) and are read here as two instruments on one
run: a host with GNU time fills both cells in, and one without it leaves the
`time -v` cell an em dash, with `crosscheck.basis` in the artifact saying which
instrument was read. They are a **floor**, not a build peak — one process at a time.
The sampler's largest process agrees with them to a few tenths of a percent; a
larger gap would be the sampler's known blind spot (a process that exits between
two polls), never a disagreement about the build. The bundled C of `rusqlite` is compiled by `cc`
under a build script, which `cargo` does not route through `RUSTC_WRAPPER`, so
that step has no crate row — the tree sampler is the only instrument that sees
it, and it does.

## Per-crate peaks

<!-- denominator:crates (rendered from results/denominator.json by scripts/measure.py; re-derived by --check) -->
| crate | `ci` dev own peak (MiB) | `ci` release own peak (MiB) | `device` dev own peak (MiB) | `device` release own peak (MiB) | share of that arm's build peak |
|---|---:|---:|---:|---:|---:|
| `blueline` | 750.0 | 736.7 | 688.2 | 725.3 | `ci` dev 76.1%, `ci` release 63.7%, `device` dev 62.8%, `device` release 66.5% |
| `rustls` | 450.1 | 457.8 | 383.1 | 393.6 | `ci` dev 45.7%, `ci` release 39.6%, `device` dev 35.0%, `device` release 36.1% |
| `syn` | 372.0 | 347.9 | 293.8 | 283.5 | `ci` dev 37.8%, `ci` release 30.1%, `device` dev 26.8%, `device` release 26.0% |
| `rustix` | 354.5 | 352.7 | 291.1 | 287.7 | `ci` dev 36.0%, `ci` release 30.5%, `device` dev 26.6%, `device` release 26.4% |
| `clap_builder` | 351.7 | 349.5 | 278.6 | 281.6 | `ci` dev 35.7%, `ci` release 30.2%, `device` dev 25.4%, `device` release 25.8% |
| `serde_derive` | 344.1 | 321.8 | 269.2 | 255.5 | `ci` dev 34.9%, `ci` release 27.8%, `device` dev 24.6%, `device` release 23.4% |
| `toml_edit` | 340.7 | 331.1 | 272.4 | 258.6 | `ci` dev 34.6%, `ci` release 28.6%, `device` dev 24.9%, `device` release 23.7% |
| `serde_core` | 337.5 | 337.8 | 279.7 | 272.4 | `ci` dev 34.3%, `ci` release 29.2%, `device` dev 25.5%, `device` release 25.0% |
| `winnow` | 321.4 | 329.8 | 245.6 | 255.9 | `ci` dev 32.6%, `ci` release 28.5%, `device` dev 22.4%, `device` release 23.5% |
| `zip` | 308.3 | 318.6 | 254.5 | 249.3 | `ci` dev 31.3%, `ci` release 27.5%, `device` dev 23.2%, `device` release 22.8% |
| `ureq` | 294.4 | 299.4 | 220.6 | 231.5 | `ci` dev 29.9%, `ci` release 25.9%, `device` dev 20.1%, `device` release 21.2% |
| `clap_derive` | 298.9 | 277.8 | 225.8 | 203.9 | `ci` dev 30.3%, `ci` release 24.0%, `device` dev 20.6%, `device` release 18.7% |
| `cc` | 296.7 | 264.5 | 226.9 | 206.4 | `ci` dev 30.1%, `ci` release 22.9%, `device` dev 20.7%, `device` release 18.9% |
| `rusqlite` | 286.3 | 294.5 | 228.6 | 240.4 | `ci` dev 29.1%, `ci` release 25.5%, `device` dev 20.9%, `device` release 22.0% |
| `thiserror_impl` | 281.7 | 254.0 | 211.4 | 182.8 | `ci` dev 28.6%, `ci` release 22.0%, `device` dev 19.3%, `device` release 16.8% |
| _other crates_ | 29640.2 | 28733.9 | 20138.0 | 19821.9 | — |
<!-- /denominator:crates -->

Each crate's own peak is that crate's rustc `ru_maxrss`, including any child the
kernel folded into it — which is why `blueline`'s own row carries the fat-LTO
link. The share divides it by the arm's tree-PSS build peak, and both operands
are on the row. Rows are ordered by the largest peak in any column, so a single
column is not itself sorted. **The column does not sum to the build peak**: the
sum is a large multiple of it, because cargo never has more than a handful of
these alive at once, which is exactly why a per-crate peak is not a build peak.

A crate row comes from the wrapper's log of each rustc invocation, which is a
scratch file and not committed; the artifact holds the rows it produced and the
per-unit argv hashes. What is re-derivable from the repository is every row of
this page against the artifact, and every peak against its curve. What the column is for is naming the crates a compiler
would have to hold one at a time, and how much of the build's peak each one
is.

## What this host can hold

<!-- denominator:hostfit (rendered from results/denominator.json by scripts/measure.py; re-derived by --check) -->
| rung | host | peak tree PSS (MiB) | host ceiling (MiB) | headroom (MiB) | verdict |
|---|---|---:|---:|---:|---|
| `tier-10k` | ci | 288.8 | 14960 | 14671.1 | fits |
| `tier-50k` | ci | 667.1 | 14960 | 14292.8 | fits |
| `blueline-dev` | ci | 985.1 | 14960 | 13974.8 | fits |
| `blueline-release` | ci | 1156.8 | 14960 | 13803.1 | fits |
| `tier-100k` | ci | 1180.7 | 14960 | 13779.2 | fits |
| `tier-250k` | ci | 2300.1 | 14960 | 12659.8 | fits |
| `tier-500k` | ci | 4397.9 | 14960 | 10562.0 | fits |
| `tier-1m` | ci | 8223.0 | 14960 | 6736.9 | fits |
| `tier-10k` | device | 208.6 | 6701 | 6492.7 | fits |
| `tier-50k` | device | 634.0 | 6701 | 6067.2 | fits |
| `blueline-dev` | device | 1095.1 | 6701 | 5606.2 | fits |
| `blueline-release` | device | 1091.2 | 6701 | 5610.1 | fits |
| `tier-100k` | device | 1048.7 | 6701 | 5652.6 | fits |
| `tier-250k` | device | 2231.4 | 6701 | 4469.9 | fits |
<!-- /denominator:hostfit -->

The ceiling is the host's `MemTotal` less a 1 GiB reserve for everything else
on the machine. A rung whose peak crosses it is reported `does not fit` and is
not attempted twice: the honest statement is that the box cannot hold that
rung, and the ladder continues where CI can.

## Reproducing

```
./reproduce.sh                 # re-measure the device rungs and compare fingerprints
REBUILD=0 ./reproduce.sh       # fingerprint check only, no build
python3 scripts/measure.py check     # re-derive every README block from the artifact
```

`reproduce.sh` exits 2 on a fingerprint mismatch and names the field that moved
— the commit, the lock hash, the toolchain, or a rung's command. Peak values
move with the host and are printed, never gated.

## What this is not

A denominator, not a result about the target. Nothing here measures an
alternative compiler, and no figure on this page is a claim about one. Rows
carry their host, their compiler, and the artifact that produced them; a number
without a rung on this page does not exist.
