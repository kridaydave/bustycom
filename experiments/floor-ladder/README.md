# floor-ladder

Peak memory as `floor + slope × lines`, per arm, on the statements shape — and the
number that decides whether a memory bar can be funded: **the ratio as lines go to
infinity**.

`head_to_head.py` reports a ratio at the sizes it was given. A ratio is not a bar: if
it falls with size, the size it was measured at is the whole claim. This experiment
fits each compiler separately, so the ratio becomes a function with a limit.

## What the measurement says

One session, `poopmachine`, head `b5ea4a511`, load 13.9–19.4 (1-minute, at the start
of each round; per-row in `floor-sweep.json`). Three interleaved reps plus a warm-up
per rung, one argv for both arms, never through cargo. No rep failed: every row is
3 of 3.

| rung | lines | rustc MB | bustc-release MB | bustc-debug MB | ratio (rel) | ratio (dbg) |
|---|---:|---:|---:|---:|---:|---:|
| statements 2k | 2,075 | 80.2 | 18.2 | 22.0 | **4.40×** | 3.65× |
| statements 5k | 5,192 | 89.6 | 28.6 | 33.3 | **3.13×** | 2.69× |
| statements 10k | 10,405 | 109.4 | 46.0 | 52.3 | **2.38×** | 2.09× |
| statements 20k | 20,803 | 146.7 | 80.7 | 89.8 | **1.82×** | 1.63× |

| arm | floor MB | slope MB per 1k lines | r² | held-out residual |
|---|---:|---:|---:|---:|
| rustc 1.100.1 | 72.0 | 3.586 | 0.9994 | +0.69% |
| bustc-release | 11.29 | 3.335 | 1.0000 | +0.08% |
| bustc-debug | 14.48 | 3.624 | 1.0000 | −0.28% |

**The ceiling is the slope ratio: 1.08× release, 0.99× debug.** bustc's marginal cost
per line on statement-shaped source is within 7% of rustc's, and the debug build is 1%
*worse*, so the ratio decays toward one as crates grow and every large ratio is the
floor gap: 6.38× at zero lines, 1.82× at 20.8k, 1.36× at 58,564 lines (extrapolated,
and that row is the statements shape at blueline's line count — not blueline), 1.09× at
1M (extrapolated).

Ten times is not reachable at any size — the crossing equation
`F_r + s_r L = 10 (F_b + s_b L)` has no positive solution on these fits, because the
slope ratio is 1.08 and ten times the slope cut would be an 89.2% cut:

| bar | holds below | asymptote requirement | cut needed |
|---|---:|---:|---:|
| 10× | never | 0.359 MB/1k | 89.2% |
| 5× | 1,188 lines | 0.717 MB/1k | 78.5% |
| 3× | 5,938 lines | 1.195 MB/1k | 64.2% |
| 2× | 16,020 lines | 1.793 MB/1k | 46.2% |

Read that second column as a fence: a large ratio is a claim about *small* programs,
and the fence for 10× does not exist at all.

## The floor, decomposed

`peak-*.json` is one compile of an empty file per arm, sampled through
`/proc/<pid>/smaps` every 2 ms:

| arm | peak RSS MB | peak PSS MB | samples | threads | what it is |
|---|---:|---:|---:|---:|---|
| rustc | 53.6 | 24.4–51.3 | 10 | 6 | `librustc_driver.so` 26.1 + `libLLVM.so` 17.4 + anon 6.3 + libc/libm/driver 2.3 + sysroot `.rmeta` 0–5.8 |
| bustc-release | 11.6 | 9.7 | 26 | 2 | own text 3.8 + anon 5.8 + libc 1.5 |
| bustc-debug | 14.7 | 12.8 | 111 | 2 | own text 6.6 + anon 6.1 + libc 1.4 |

So the floor gap is mostly **file-backed shared text** — rustc's own code and the LLVM
it links, 85–87% of the walk — not private state a substitute could refuse to allocate.
At 2k lines rustc also has 15.8 MB of sysroot `.rmeta` mapped (0–5.8 MB at zero lines,
depending on whether the sample caught it before it fell out), and `libcore.rmeta`
alone is 68.6 MB on disk.

The composition moves between samples and between runs: the empty-crate run is 40–60 ms
and the sampler catches 10–26 samples, so which driver/LLVM pages are resident at the
high-water instant varies. Four runs of the same input gave 53.6–54.6 MB of RSS —
stable to 2% — and 24.4–51.3 MB of PSS, which is not stable at all: PSS divides every
shared page by the number of processes holding it, so the toolchain's shared text moves
with whatever else the host is running. Quote that number with its range or not at all.
The mapping walk's own total is reported beside the peak (`walk_rss_kb`,
`walk_over_rollup_pct`); it was −1.5% on rustc in this run, so composition is read as
shares of the walk, not of the peak.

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

`scripts/test_floor_math.py` reads `floor-sweep.json` and asserts the ladder still says
what this page says: the *measured* ratio falls monotonically, the release asymptote is
1.08 ± 0.05 and the debug one 0.99 ± 0.05 (the debug build is the one that loses the
slope), no size reaches 10×, the 2× fence is between 10k and 22k, and each arm's
held-out residual is inside its own tolerance. It also mutates the ladder twice — every
bustc peak 10% lower, then bustc-debug alone 20% higher — and asserts the claim fails
both times. A ladder whose rungs have failed reps contributes the reps that exited 0; a
rung with none is not a point.

What it gates, exactly: the recorded ladder and the arithmetic over it. It cannot see a
compiler change, because nothing here recompiles anything — a better bustc does not move
the committed file until someone re-runs `reproduce.sh` and commits the new ladder,
which is the intended friction (this page's numbers are that file's numbers). A gate on
the *compiler* has to measure inside CI, which the `memory` lane's fresh ladder could
assert and does not yet.

## Reproduce

```bash
./experiments/floor-ladder/reproduce.sh          # ~10 minutes on four cores
# then, or on the committed ladder:
python3 scripts/test_floor_math.py -v
```

`reproduce.sh` runs the assertions against the ladder it just took
(`FLOOR_ARTIFACT`), then prints the fresh fits beside the committed ones with
`scripts/floor_drift.py` so a moved asymptote is visible rather than assumed.
