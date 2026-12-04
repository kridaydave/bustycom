# Crate coverage

The subset bar is "core plus std, top-N crates by downloads". `plan.json` is
that bar as data: crates.io all-time download ranks in `ranks.json`, sliced into
`top-100`, `top-1k` and `top-10k`. `scripts/coverage.py` compiles each crate to
metadata only and reports the fraction that builds, by crate count and by
build-time weight.

```
./scripts/coverage.py fetch --top 10000                       # rank metadata (network, once)
./scripts/coverage.py run --tier top-100 --source network \
    --budget-s 1800 --progress --json                          # what CI runs
./scripts/coverage.py run --tier top-100 --source cache \
    --limit 20 --offline                                       # what the device can run
./scripts/coverage.py report --run latest --text               # reprint the report
```

## What one crate measurement is

A generated driver package takes the crate as a dependency and `cargo check`s
it: the crate's default-feature library, compiled by the installed stable
toolchain under `RUSTC_BOOTSTRAP=1`, to `.rmeta` only. Dev-dependencies are
never resolved, because the crate is not the root. Before each check the
crate's own artifacts are removed (`cargo clean -p`), so the check is a fresh
compile of that crate and cargo's `--timings` report prices it.

One of four outcomes is recorded per crate:

| outcome | meaning | counts against coverage |
|---|---|---|
| `compiled` | cargo exited 0 | no |
| `failed` | a compiler error about the crate, with its first error code | **yes** |
| `unavailable` | never measured: not in the local cache, no library target, resolution or download failure | no |
| `declined` | the host killed it (memory) or the timeout fired | no |

Only `failed` is an exclusion. A crate that fails because a dependency is
missing from the local cache is `unavailable`, because it says nothing about the
compiler; a crate whose *dependency's code* fails to compile is `failed`, and
the report says how many exclusions were the crate's own code and how many were
a dependency's.

Every fraction prints its denominator, and they answer different questions:
`of_tier` (compiled / the tier's ranks, a lower bound when the run measured a
sample), `of_run` (compiled / the crates this run measured) and `of_testable`
(compiled / the crates the host could actually reach). A run that measured a
sample of its tier, or that the host truncated or bounded, gets a provisional
verdict: a sample never clears the bar.

The weight is cargo `--timings` unit seconds for the crate's own compile units,
build scripts excluded. Each row records where its weight came from and the
report counts them, so a wall-time fallback is a labelled caution rather than a
silent change of unit.

## Cost

One case per crate, sequential, one shared target dir, at a **measured 1.2 to
1.5 s of crate wall per case** over this PR's three runs of the top-100 tier:
132.0 s (run 47321017882), 154.1 s (47322927010) and 122.2 s (47328210861) for
100 crates, 1.32 / 1.54 / 1.22 s per case, with 25.9 / 27.5 / 20.9 s of it
inside `cargo check` by cargo's own `--timings` clocks, in jobs of 140 / 146 /
140 s. Every one bills a 2-core ubuntu-24.04 runner at 3 minutes: **~$0.024 per
push** three times over, because the job rounds to minutes before the per-case
variation can move it.

The rate is what varies, not the bill. Three runs of the same 100 crates landed
1.22 to 1.54 s per case with no code between some of them, so a per-case rate is
quoted as a range over named runs and the projections take the slowest of them;
a single rate quoted as the cost would be a reading of one host on one morning.

The projections take 1.54 s, the slowest of the three. The 1k tier is 1000 x 1.54 s =
26 min of crate wall, ~26 billed minutes, ~$0.21 weekly: a projection, and it
excludes the first-run dependency build for a 1k graph, which no run has
measured. The 10k tier at that rate is 257 min of crate wall and is not a
hosted-runner job. Forty pushes a month plus four 1k sweeps is ~$1.80/month, all
of it projection.

The cost block in `coverage.json` carries its own `basis` line so a reader sees
which clocks were summed and that job setup is outside them; the wall budget is
the plan's per-tier number in `coverage/plan.json`, not a literal in the
workflow, because a budget narrower than the tier's own projection exits 3
truncated every week and reads as a green step.

## What it cannot see

Default features only, host target only, no codegen or linking, bin-only crates
are not consumed, and the newest stable version rather than a project's lock
file. The report repeats this next to the numbers.
