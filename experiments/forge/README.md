# forge — the peak a swapped codegen backend can and cannot move

Forge ([0xtlt/forge](https://github.com/0xtlt/forge)) is a Rust codegen backend for `rustc`
plus a `forge` CLI that wraps cargo with a content-addressed crate store. Its own
[architecture page](https://github.com/0xtlt/forge/blob/main/docs/architecture.md) is explicit
that it replaces LLVM and nothing else: parsing, type checking and MIR stay rustc's. That
splits rustc's peak in two, and only one half can be a backend's to move — so this directory
measures both halves rather than repeating either side's headline.

The measurement is the denominator's, unchanged: the same generated ladder, the same 10 ms
tree-PSS and summed-`VmHWM` bases, the same `wait4` cross-check
([denominator](../denominator)). What changes is one word in the command line.

```mermaid
flowchart LR
  A[same generated crate] --> B["rustc 1.99.1<br/>front end: parse, expand,<br/>type check, MIR"]
  B --> C1["LLVM backend<br/>(rustc arm)"]
  B --> C2["forge backend<br/>(forge arm)"]
  C1 --> D1[rlib]
  C2 --> D2[rlib]
```

## What was measured, and what was pinned

A rung is only reproducible if its install is, so the pin is a row here and every run checks
it before it measures: the plugin's sha256 is compared with `pin.json`, and a mismatch is
exit 2 rather than a run under forge's name.

<!-- forge:install (rendered from the artifacts by scripts/forge_measure.py; re-derived by check) -->
| field | value |
|---|---|
| project | https://github.com/0xtlt/forge |
| release | v0.1.6 |
| release commit | e137e6c5d8e50e07982987e643af1f3994797a68 |
| release built | 2026-12-07T08:49:32Z |
| archive | forge-v0.1.6-x86_64-unknown-linux-gnu.tar.gz |
| archive sha256 | 41a3f275da80c9a5a87755299fa7ad5703e27017c4384a344cfca103750acf4b |
| plugin | backend/1.99.1/librustc_codegen_forge.so |
| plugin sha256 (checked before every run) | 4d55384fa114ef3662a46f26177e0f0a6eef403cecb9119b014164c93a23623f |
| plugin size (MiB) | 65.4 |
| rustc both arms ran (from the run) | 1.99.1 (58cf8f9c3) |
| installed by | release archive: forge-v0.1.6-x86_64-unknown-linux-gnu.tar.gz from the GitHub release, sha256 checked against SHA256SUMS.txt from the same release, extracted to $FORGE_HOME (scripts/fetch.sh). Their install.sh was not run: it also installs a rustup toolchain and runs `forge setup`, and neither is needed to load a codegen backend. |
<!-- /forge:install -->

Their `install.sh` was not used. It installs a rustup toolchain and runs `forge setup`; a
codegen backend needs neither, and `scripts/fetch.sh` does the pinning instead: the release
archive, checked against the release's own `SHA256SUMS.txt` *and* the sha in `pin.json`.
Both arms ran the same rustc, so the backend's version lock is not a difference between them.

## The ladder, both arms, one basis per row

`tree PSS` is the basis a ratio should be read on — shared pages counted once, per mapping.
`Σ VmHWM` is the additive high-water across the live tree, which can never understate. The rlib
columns are the byte counts the two backends produced for the same source.

Every row here is a clean compile on the CI runner, which holds all six rungs in one session. The
measurement device cannot: a re-measure of the rungs it can hold was OOM-killed at load 7 while another
build ran, so its earlier rows are kept in `results/device-*.json` and are not published here until
they can be re-taken beside the pin. That is the host's answer, not the competitor's.

The **grade** column is the run's own `noise` verdict for the host the row was measured on, with the
load that produced it. It is here because it decides what a row may be used for: a peak or a byte
count on a busy host is still a reading of that host, but a wall clock or a CPU second is not
claimable, and the two arms measure one after the other, so every difference on this ladder is
unpaired. The two arms are graded separately because they ran one after the other: on this runner
the reference arm was quiet and the forge arm was not, and both grades are printed beside every row
with the load that produced it.

<!-- forge:peaks (rendered from the artifacts by scripts/forge_measure.py; re-derived by check) -->
| rung | host | rustc grade | forge grade | lines | basis | rustc (MiB) | forge (MiB) | forge − rustc (MiB) | % | rustc rlib (B) | forge rlib (B) |
|---|---|---|---|---:|---|---:|---:|---:|---:|---:|---:|
| `tier-10k` | ci | quiet (load 0.17×) | busy, unpaired (load 0.52×) | 10,000 | tree PSS | 294.1 | 274.3 | -19.8 | -6.8 | 6,944,148 | 6,545,028 |
| `tier-10k` | ci | quiet (load 0.17×) | busy, unpaired (load 0.52×) | 10,000 | Σ VmHWM | 299.8 | 279.0 | -20.8 | -7.0 | 6,944,148 | 6,545,028 |
| `tier-50k` | ci | quiet (load 0.17×) | busy, unpaired (load 0.52×) | 50,000 | tree PSS | 625.3 | 589.9 | -35.4 | -5.7 | 36,096,712 | 34,222,752 |
| `tier-50k` | ci | quiet (load 0.17×) | busy, unpaired (load 0.52×) | 50,000 | Σ VmHWM | 642.6 | 599.0 | -43.6 | -6.8 | 36,096,712 | 34,222,752 |
| `tier-100k` | ci | quiet (load 0.17×) | busy, unpaired (load 0.52×) | 100,000 | tree PSS | 1,026.6 | 982.0 | -44.6 | -4.3 | 73,044,822 | 68,994,510 |
| `tier-100k` | ci | quiet (load 0.17×) | busy, unpaired (load 0.52×) | 100,000 | Σ VmHWM | 1,037.7 | 992.5 | -45.2 | -4.4 | 73,044,822 | 68,994,510 |
| `tier-250k` | ci | quiet (load 0.17×) | busy, unpaired (load 0.52×) | 250,000 | tree PSS | 2,152.8 | 2,139.5 | -13.3 | -0.6 | 191,087,928 | 179,883,448 |
| `tier-250k` | ci | quiet (load 0.17×) | busy, unpaired (load 0.52×) | 250,000 | Σ VmHWM | 2,189.7 | 2,163.4 | -26.3 | -1.2 | 191,087,928 | 179,883,448 |
| `tier-500k` | ci | quiet (load 0.17×) | busy, unpaired (load 0.52×) | 500,000 | tree PSS | 4,062.7 | 4,062.9 | 0.2 | 0.0 | 384,064,164 | 361,587,476 |
| `tier-500k` | ci | quiet (load 0.17×) | busy, unpaired (load 0.52×) | 500,000 | Σ VmHWM | 4,138.9 | 4,095.1 | -43.8 | -1.1 | 384,064,164 | 361,587,476 |
| `tier-1m` | ci | quiet (load 0.17×) | busy, unpaired (load 0.52×) | 1,000,000 | tree PSS | 7,895.0 | 7,903.4 | 8.4 | 0.1 | 766,503,644 | 721,655,270 |
| `tier-1m` | ci | quiet (load 0.17×) | busy, unpaired (load 0.52×) | 1,000,000 | Σ VmHWM | 8,047.6 | 7,975.5 | -72.1 | -0.9 | 766,503,644 | 721,655,270 |
<!-- /forge:peaks -->

## What the difference is made of

Two instruments, because one was not enough. `-Zno-codegen` compiles the crate through the
whole front end and stops before a backend runs, so *peak (full) − peak (codegen skipped)* is
what codegen adds to the process peak with no extra instrument in either operand — run for
both arms, so "the front half did not move" is two readings of the same crate rather than an
assumption. `-Ztime-passes` names the phase and gives rustc's own `rss_start` at codegen's
start, but the flag inflates the peak (the codegen page prices that at 1M), so its peaks are
recorded and its shape is what is quoted. Every `-Zno-codegen` reading is the median of three reps,
and the last two columns print the ratios between the arms: the front half's, and codegen's own
share of the peak.

The same arm, measured twice, is what decides whether a difference between the arms is a
measurement or the instrument. The two readings are two runs, and each is a file: `results/forge.json`
is the run this page is written from, and `results/forge-prior.json` is the artifact that run measured
on top of, saved by the merge before it touched anything. The spread column is their difference, so a
reader can check both rows against both files.

<!-- forge:repeats (rendered from the artifacts by scripts/forge_measure.py; re-derived by check) -->
| rung | host | arm | grade, this reading | grade, prior reading | this reading (MiB) | prior reading (MiB) | spread |
|---|---|---|---|---|---:|---:|---:|
| `tier-10k` | ci | rustc | quiet (load 0.17×) | quiet (load 0.14×) | 294.1 | 292.2 | 0.7 % |
| `tier-10k` | ci | forge | busy, unpaired (load 0.52×) | busy, unpaired (load 0.70×) | 274.3 | 274.6 | -0.1 % |
| `tier-50k` | ci | rustc | quiet (load 0.17×) | quiet (load 0.14×) | 625.3 | 610.3 | 2.5 % |
| `tier-50k` | ci | forge | busy, unpaired (load 0.52×) | busy, unpaired (load 0.70×) | 589.9 | 591.2 | -0.2 % |
| `tier-100k` | ci | rustc | quiet (load 0.17×) | quiet (load 0.14×) | 1,026.6 | 1,001.6 | 2.5 % |
| `tier-100k` | ci | forge | busy, unpaired (load 0.52×) | busy, unpaired (load 0.70×) | 982.0 | 982.3 | 0.0 % |
| `tier-250k` | ci | rustc | quiet (load 0.17×) | quiet (load 0.14×) | 2,152.8 | 2,220.4 | -3.0 % |
| `tier-250k` | ci | forge | busy, unpaired (load 0.52×) | busy, unpaired (load 0.70×) | 2,139.5 | 2,149.4 | -0.5 % |
| `tier-500k` | ci | rustc | quiet (load 0.17×) | quiet (load 0.14×) | 4,062.7 | 4,173.2 | -2.6 % |
| `tier-500k` | ci | forge | busy, unpaired (load 0.52×) | busy, unpaired (load 0.70×) | 4,062.9 | 4,055.9 | 0.2 % |
| `tier-1m` | ci | rustc | quiet (load 0.17×) | quiet (load 0.14×) | 7,895.0 | 8,035.5 | -1.7 % |
| `tier-1m` | ci | forge | busy, unpaired (load 0.52×) | busy, unpaired (load 0.70×) | 7,903.4 | 7,915.1 | -0.1 % |
<!-- /forge:repeats -->

<!-- forge:phases (rendered from the artifacts by scripts/forge_measure.py; re-derived by check) -->
| rung | host | grade | arm | peak, codegen skipped (MiB) | peak, full build (MiB) | codegen's share of the peak (MiB) | share of the peak | front half, forge ÷ rustc | codegen share, forge ÷ rustc | `codegen_crate` increment, instrumented (MiB) |
|---|---|---|---|---:|---:|---:|---:|---:|---:|---:|
| `250k` | ci | busy, unpaired (load 0.52×) | forge | 1,693.7 | 2,139.5 | 445.8 | 20.8 % | 0.9993× | 0.9737× | 518.4 |
| `250k` | ci | quiet (load 0.17×) | rustc | 1,695.0 | 2,152.8 | 457.8 | 21.3 % | 0.9993× | 0.9737× | 569.8 |
| `1m` | ci | busy, unpaired (load 0.52×) | forge | 6,132.0 | 7,903.4 | 1,771.4 | 22.4 % | 0.9994× | 1.0070× | 2,150.4 |
| `1m` | ci | quiet (load 0.17×) | rustc | 6,135.9 | 7,895.0 | 1,759.1 | 22.3 % | 0.9994× | 1.0070× | 2,344.3 |
<!-- /forge:phases -->

## Their claims, on our instrument

Forge publishes figures for cold-build CPU, no-op rebuild time and binary size. The table
below states each of them as its documentation does — that column is upstream, and quoted
there rather than in this prose, where a figure has to be one a block holds — and puts it beside
what this ladder can say about it; a claim this ladder cannot reach is marked not measured rather
than inferred from another basis.

- **Cold-build CPU** is checkable, and the ladder's CPU column is the basis: `wait4`'s
  user+sys for the same two compiles. It is not a wall clock, but on a host the run graded busy it
  is an observation rather than a claim, and the table says which host got which grade.
- **Binary size** is checkable at the scale this directory measures — the rlib bytes above,
  and a hello-world executable, which is the smallest whole-program build the ladder has.
- **No-op rebuild** is a property of their crate store, not of the backend: a rung here is one
  clean compile with no second build, and nothing in this directory measures a cache hit. It
  is not measured here rather than being measured and found wanting.
- **89 MB vs 232 MB** is not a memory measurement at all: it is the size of the `rustc` binary
  they produced with their backend against the one LLVM produced. A compiler's own image is
  not a build's memory and not a build's product, and this page does not restate it as either.

<!-- forge:claims (rendered from the artifacts by scripts/forge_measure.py; re-derived by check) -->
| forge's claim | their figure (upstream) | what our instrument says | basis |
|---|---|---|---|
| cold-build CPU | 3.1× less | 1.33× to 1.42× less (rustc ÷ forge CPU, 6 rungs) | measured: `wait4` user+sys, both arms, one clean compile per rung |
| smaller binaries | 20-52% smaller | rlib 0.948× to 0.941× of rustc's rlib (6 rungs); hello exe 1.0000× of rustc | measured: bytes on disk, same source |
| no-op rebuild | 34 ms | not measured | a property of their crate store, not the backend; no rung here has a second build |
| rustc built by forge | 89 MB against LLVM's 232 MB | not a memory figure | upstream: the size of the `rustc` binary they produced, which is not a build's memory |
<!-- /forge:claims -->

<!-- forge:cold (rendered from the artifacts by scripts/forge_measure.py; re-derived by check) -->
| rung | host | grades (rustc / forge) | rustc CPU (s) | forge CPU (s) | rustc bytes (B) | forge bytes (B) | forge ÷ rustc bytes |
|---|---|---|---:|---:|---:|---:|---:|
| `tier-10k` | ci | quiet (load 0.17×) / busy, unpaired (load 0.52×) | 0.57 | 0.40 | 6,944,148 | 6,545,028 | 0.943× |
| `tier-50k` | ci | quiet (load 0.17×) / busy, unpaired (load 0.52×) | 3.20 | 2.27 | 36,096,712 | 34,222,752 | 0.948× |
| `tier-100k` | ci | quiet (load 0.17×) / busy, unpaired (load 0.52×) | 6.75 | 5.06 | 73,044,822 | 68,994,510 | 0.945× |
| `tier-250k` | ci | quiet (load 0.17×) / busy, unpaired (load 0.52×) | 18.04 | 12.97 | 191,087,928 | 179,883,448 | 0.941× |
| `tier-500k` | ci | quiet (load 0.17×) / busy, unpaired (load 0.52×) | 38.05 | 27.40 | 384,064,164 | 361,587,476 | 0.941× |
| `tier-1m` | ci | quiet (load 0.17×) / busy, unpaired (load 0.52×) | 81.93 | 58.51 | 766,503,644 | 721,655,270 | 0.941× |
| hello | ci | quiet (load 0.17×) / busy, unpaired (load 0.52×) | 0.06 | 0.05 | 4,537,872 | 4,537,880 | 1.0000× |
<!-- /forge:cold -->

## What this means for us

Two readings of the same arm decide what can be said here, and they change the answer. The forge arm
repeats to within 0.5 % of itself; the reference arm moved by up to 3.0 % between two runs of
the same runner. So the rungs where the difference is larger than that spread —
10k, 50k and 100k, at −6.8%, −5.7% and −4.3% — are the ones this page calls reductions, and from
250k up the difference between the arms is smaller than the reference arm's own spread on the same
row — 0.6 % against 3.0 % at 250k, 0.0 % against 2.6 % at 500k, +0.1 % against -1.7 % at 1m — so the
page claims no difference rather than the direction of one run.

What is stable, at every rung and in both readings, is the shape: the front half reads the same on
both arms — 0.9993× at 250k and 0.9994× at 1m, the ratio the front-half column prints — codegen's own
share of the peak is 20.8 % to 22.4 % of it, and the codegen increment at 250k falls from 569.8 MiB
to 518.4 MiB on the arm with the smaller backend. The
CPU and byte columns move the same way in both readings, but a CPU second on a host this run graded
busy is an observation, and the tables print the grade beside it for exactly that reason.

The conclusion the numbers support is narrower than a headline and it is the whole point for us: a
swapped backend moves the part of the peak it owns, and the part it owns is the smaller part. It
makes rustc cheaper to run, if the CPU column is to be believed — and that clause is the one the ladder
cannot settle, because a CPU second on an unpaired host is an observation, which is why the tables
print the grade on every row. It does not make rustc smaller, and that is what this rebuild exists
to do.

## Reproducing

```
./reproduce.sh                 # fetch the pin, then measure both arms on every rung this host can hold
python3 scripts/forge_measure.py check    # re-derive every block from the artifacts
python3 scripts/phase.py run --tiers 250k --merge   # the decomposition at one rung
```

`check` fails on: an artifact with no rungs, a rung missing an arm, two arms that compiled
different sources or ran different flags, a peak that is not its own curve's maximum, a curve
or pass table whose sha256 moved, an install that is not `pin.json`'s, a pass table that does
not say how many rows it dropped, a prose figure no block holds whether it is written as a
decimal, a whole percentage or in words, a count of rungs the artifact does not carry, a
repeat row with no prior reading in `results/forge-prior.json`, a repeat row this run did not
measure, two readings identical to the kilobyte, or a row that carries its own prior, a prior
measured on a rustc that is not the pin or that compiled a different source, an arm whose recorded
identity is not the pin's commit, plugin or wrapper, a hello row that built nothing, exited non-zero
or ran on a rustc or backend that is not the pin, a phase run on a rustc that is not the pin or two
phase arms whose codegen-skipped peaks differ by more than 0.5 %, which is the tolerance the gate on
the decomposition uses, and a block whose text differs from the artifact by one character. `harness/tests/test_forge.py`
runs it inside
`./busty selftest`, and edits one published figure at a time to require that it fails.
