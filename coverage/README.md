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
compiler. The report prints both denominators: the fraction of every crate in
the tier, and the fraction of the crates the host could actually test.

## Cost

One case per crate, sequential, one shared target dir. On a 2-core GitHub
runner (~$0.008/billed minute) the top-100 tier projects to roughly 6 minutes
and ~$0.05 per run, from a measured 2.5 s of crate work per crate plus the
first-run dependency build. The 1k tier projects to about an hour and ~$0.45;
the 10k tier is not a hosted-runner job. The report states the projection it
used and labels it as one.

## What it cannot see

Default features only, host target only, no codegen or linking, bin-only crates
are not consumed, and the newest stable version rather than a project's lock
file. The report repeats this next to the numbers.
