---
name: busty-profile
description: Profile the Rust compiler, cargo workflows, or any command and get numbers an agent can defend. Use when asked how long something takes, to benchmark a change, to find a regression, to profile rustc/cargo/clippy/rustdoc, to compare two builds, or to publish performance numbers for this repo.
---

# Profiling with busty

busty is a harness in this repo, built to be driven by an agent. Every command
prints JSON on stdout. Nothing prompts. Every run lands in `runs/<utc>-<slug>/`
and is never overwritten.

Run it from the repo root: `./busty <command>` (or `python3 busty ...`).
Add `--text` when a human will read the output.

## The loop

1. **Ask the host.** `./busty doctor --json`. Read `can_claim_differences`, `noise.level`, and `noise.flags`.
   If the host is busy, say so in every claim you make. Interleaved runs still work: pairing cancels drift.
2. **Pick a plan.** `./busty plans --json`. Built-ins:
   - `quick` — 3 tool startups, a few seconds. Proves the path.
   - `generated` — many reps of the toolchain commands.
   - `compile` — rustc flag matrix over `bench/hello` and `bench/mid`.
   - `runtime` — compile the workload at different opt levels, then time the binary.
   - `cargo` — cold check/build/release over `bench/app` (sequential; cold builds cannot interleave).
   - `tools` — clippy/rustfmt/rustdoc startup and `cargo doc`; missing tools show up as failed cases.
   - `numbers` — compiler phases, type sizes, self-profile (stable + `RUSTC_BOOTSTRAP=1`;
     the self-profile case fails loudly when measureme's `summarize` is missing).
   - `costs` — peak PSS/RSS, artifact bytes, incremental cache, probes; ~30 s.
   - `full` — compile + runtime + cargo, unattended.
   - `bench` — two arbitrary commands; edit or write your own plan.

   `./busty help --json` returns the full command schema (flags, defaults, exit codes)
   for when you need a parameter you have not used. `./busty selftest` proves the harness
   itself still works (33 checks, exit 2 on failure).
3. **Write a plan file when the question is not covered.** A plan is JSON:
   ```json
   {"name": "my-q", "order": "interleaved", "defaults": {"reps": 7, "warmup": 1},
    "variables": {"OPT": ["0", "3"]},
    "cases": [{"group": "hello", "variant": "opt$OPT",
               "run": ["rustc", "-C", "opt-level=$OPT", "bench/hello/main.rs", "-o", "/tmp/busty-out/h$OPT"],
               "binaries": ["/tmp/busty-out/h$OPT"]}]}
   ```
   Case fields: `run` (argv), `group`, `variant`, `reps`, `warmup`, `pre` (argv list run before each rep),
   `env`, `cwd`, `timeout_s`, `capture` (bytes of stdout/stderr to keep), `binaries` (files whose size is `out_bytes`),
   `kind` (`cmd` | `shell` | `profile` | `probe`), `sizes` (globs under `out_dir`), `incremental`
   (one `-C incremental=<dir>` kept across reps), `summarize` (measureme binary for a `self_profile`
   probe), `expect_stderr` (a probe's stderr must match this regex or substring, or the case fails).
   Plans name a `toolchain`: `stable` (default, with `RUSTC_BOOTSTRAP=1`) or `nightly`.
   `variables` expands as a cartesian product with `$VAR` substitution.
   Use `order: "interleaved"` for anything comparable and `"sequential"` only for cold builds.
4. **Run unattended.** `./busty run --plan <name|file> --budget-s 900 --json`.
   Exit 0 means the plan finished (failed cases are still recorded). Exit 3 means the budget ran out:
   check `counts.skipped` and either raise the budget or run `--only <group>`.
5. **Read the numbers.** `./busty stats <run> --json` for medians, range, cv, CI, drift, outliers, and per-group verdicts.
6. **Compare to a baseline.** `./busty baseline save <run> --as main` once; then `./busty run --plan ... --baseline main`.
   Cross-run deltas: `./busty compare <run-a> <run-b> --json` → `regressions`, `improvements`, `unchanged`, `deltas`.
7. **Ship the trail.** `./busty report <run> --text` (Markdown) and cite the run id in your answer.

## Reading a verdict

- `verdict` is `faster`, `slower`, `no_measurable_difference`, or `inconclusive`. It comes from a bootstrapped
  95% interval on the difference of medians (paired when reps interleave one-to-one).
- `noise_floor_abs` is the run-to-run spread. A delta smaller than it prints `caution` even when the interval
  excludes zero. More reps, not more re-runs, clears that caution.
- `drift_pct` near ±10% or more across one group means the host changed during the run (thermal, other work).
  Do not explain a small difference before explaining the drift.
- `cv` above ~0.1 on a group means that group cannot resolve small effects. Never report a 2% claim from a cv of 0.3.
- A pair that says `paired: true` is trustworthy even on a busy host. An unpaired pair on a busy host is not.

## Before you claim anything

Answer these with evidence from the run, not from reading code:

1. What is the limiter? A compile number is bounded by rustc's own phases; `numbers` extracts them.
2. Was each side run the same way (same flags, same target dir, same env)? busty sets `LC_ALL=C`,
   clears `RUSTC_WRAPPER`, and boxes cold builds in their own `CARGO_TARGET_DIR`.
3. Did every case succeed? `counts.failed` must be 0, or say which cases failed and why (`artifacts/`).
4. Does it reproduce? Re-run with more reps; a verdict that flips is not a verdict.
5. Does it matter next to the whole? A 5% faster `rustc --version` says nothing about `cargo build`.

Lead with the verdict, then the number with unit, reps, range, and limiter:
"median 72.8 ms → 62.4 ms, 7 reps each, interleaved, host busy (load 9.5/4), host noise beats the delta — inconclusive."

## Where things are

- `runs/<run>/run.json` — plan, host, git sha, noise at start and end, counts, status.
- `runs/<run>/samples.jsonl` — one row per process run; query with `./busty query <run> --where group=hello --field variant,wall_ms`.
  Each row has three peaks: `maxrss_kb` (per process, exact), `tree_rss_kb` (tree sum of VmRSS,
  overstates parallel builds) and `tree_pss_kb` (tree sum of Pss, shared pages split); plus `env`
  for the toolchain flags, `sizes` for artifact globs and `incr_*` for an incremental cache.
- `runs/<run>/summary.json` — per-variant description plus `vs_baseline`.
- `runs/<run>/numbers.json` — inventory, compiler phases, type sizes.
- `runs/<run>/artifacts/` — captured stdout/stderr per case.
- `baselines/<name>.json` — saved reference medians and raw samples.

See `references/queries.md` for worked commands.
