# floor-ladder

Peak memory as `floor + slope × lines`, per arm, on the statements shape — and the
number that decides whether a memory bar can be funded: **the ratio as lines go to
infinity**.

`head_to_head.py` reports a ratio at the sizes it was given. A ratio is not a bar: if
it falls with size, the size it was measured at is the whole claim. This experiment
fits each compiler separately, so the ratio becomes a function with a limit.

## What the measurement says

One session, `poopmachine`, head `76d1e7b47`, load 9–22 (per-row in
`floor-sweep.json`). Three interleaved reps plus a warm-up per rung, one argv for
both arms, never through cargo.

| rung | lines | rustc MB | bustc-release MB | bustc-debug MB | ratio (rel) | ratio (dbg) |
|---|---:|---:|---:|---:|---:|---:|
| statements 2k | 2,075 | 83.6 | 18.3 | 22.0 | **4.58×** | 3.80× |
| statements 5k | 5,192 | 93.5 | 28.6 | 33.2 | **3.27×** | 2.81× |
| statements 10k | 10,405 | 109.5 | 46.0 | 52.2 | **2.38×** | 2.10× |
| statements 20k | 20,803 | 147.9 | 80.7 | 89.9 | **1.83×** | 1.64× |

| arm | floor MB | slope MB per 1k lines | r² | held-out residual |
|---|---:|---:|---:|---:|
| rustc 1.100.1 | 75.5 | 3.444 | 0.998 | +4.07% |
| bustc-release | 11.31 | 3.334 | 1.000 | +0.10% |
| bustc-debug | 14.48 | 3.627 | 1.000 | +0.09% |

**The ceiling is the slope ratio: 1.03× release, 0.95× debug.** bustc's marginal cost
per line on statement-shaped source is within 3% of rustc's (and the debug build is
5% worse), so the ratio decays toward one as crates grow and every large ratio is the
floor gap: 6.67× at zero lines, 1.83× at 20.8k, 1.34× at blueline's 58,564
(extrapolated), 1.05× at 1M (extrapolated).

Ten times is not reachable at any size — the crossing equation
`F_r + s_r L = 10 (F_b + s_b L)` has no positive solution on these fits, because the
slope ratio is 1.03 and ten times the slope cut would be an 89.7% cut:

| bar | holds below | asymptote requirement | cut needed |
|---|---:|---:|---:|
| 10× | never | 0.344 MB/1k | 89.7% |
| 5× | 1,431 lines | 0.689 MB/1k | 79.3% |
| 3× | 6,336 lines | 1.148 MB/1k | 65.6% |
| 2× | 16,396 lines | 1.722 MB/1k | 48.4% |

Read that second column as a fence: a large ratio is a claim about *small* programs,
and the fence for 10× does not exist at all.

## The floor, decomposed

`peak-*.json` is one compile of an empty file per arm, sampled through
`/proc/<pid>/smaps` every 2 ms:

| arm | peak RSS MB | peak PSS MB | samples | threads | what it is |
|---|---:|---:|---:|---:|---|
| rustc | 54.6 | 31.5 | 8 | 5 | `librustc_driver.so` 26.1 + `libLLVM.so` 17.4 + anon 5.9 + sysroot `.rmeta` 5.5 + libc/libm 1.9 |
| bustc-release | 11.6 | 9.6 | 22 | 2 | own text 3.7 + anon 5.8 + libc 1.5 |
| bustc-debug | 14.7 | 12.8 | 124 | 2 | own text 6.6 + anon 6.1 + libc 1.5 |

So the floor gap is mostly **file-backed shared text** — rustc's own code and the
LLVM it links — not private state a substitute could refuse to allocate. At 2k lines
rustc also has 15.8 MB of sysroot `.rmeta` mapped (5.8 MB at zero lines), and
`libcore.rmeta` alone is 68.6 MB on disk.

The composition moves between samples: the empty-crate run is 40–60 ms and the
sampler catches 8–22 samples, so which driver/LLVM pages are resident at the
high-water instant varies. Three runs of the same input gave 53.7, 53.9 and 54.6 MB
of RSS — stable to 1% — and 24.4, 28.7 and 31.5 MB of PSS, which is not stable at
all: PSS divides every shared page by the number of processes holding it, so the
toolchain's shared text moves with whatever else the host is running. Quote that
number with its range or not at all.

## Two instrument facts

Both were found while building this, and both produce a number that looks like a
measurement:

- **`ru_maxrss` is inherited across `fork` and `exec` does not clear it.** `/bin/true`
  launched from a 214 MB parent reports `ru_maxrss` = 210,492 kB while its `VmHWM` is
  2,300 kB. A floor read from `wait4` is the size of the harness's own interpreter.
  Every total here is the child's `smaps_rollup.Rss`, and `floor_peak.py` records
  `maxrss` only under the name `ru_maxrss_kb_unusable`.
- **`smaps` is a walk, not a snapshot.** A mapping that changes while the file is read
  can be listed twice; summing regions gave 16.4 MB for a compile whose rollup and
  `VmHWM` both said 11.8 MB. Peaks come from `rollup`; regions are deduplicated by
  start address before composing. The sampler also skips samples until
  `/proc/<pid>/exe` is no longer the interpreter, or it measures Python.

## The claim, as a test

`scripts/test_floor_math.py` reads `floor-sweep.json` and asserts the ladder still
says what this page says: the ratio falls monotonically, the asymptote is 1.03 ± 0.03,
no size reaches 10×, the 2× fence is between 10k and 25k, and each arm's held-out
residual is inside its own tolerance. It also mutates the ladder — every bustc peak
10% lower — and asserts the claim then fails. A ladder whose rungs have failed reps
contributes the reps that exited 0; a rung with none is not a point.

## Reproduce

```bash
./experiments/floor-ladder/reproduce.sh          # ~6 minutes on four cores
python3 scripts/test_floor_math.py -v
```
