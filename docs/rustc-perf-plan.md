# Making rustc faster on this box — plan

Host: i3-1005G1, 2C/4T, 7.7 GB, zram swap, powersave. Projects build on 1.96.1
stable; nightly 1.102 is installed. rustc from source: 1-3 h, ~12 GB disk (198 GB free).

Rule: a timing claim needs `busty doctor` claimable. Otherwise report RSS only.
Never measure while another cargo build is running (that is why the first runs were junk).

## What upstream already fixed (do not redo)

- Parallel frontend is **on by default in nightly since nightly-2026-11-14**.
  At 4 threads: -38% cargo check, -29% debug, -24% opt vs sequential.
  `-Zthreads` is deprecated; the flag is now `--jobs-frontend=N`.
- `rust-lld` is the default linker for x86_64-linux since 1.98. 1.96.1 still uses GNU ld.
- Official builds already use PGO+BOLT (up to ~15%). Rebuilding with PGO locally is not worth it.
- In flight upstream (do not wait for): TPDE debug backend (10-20x codegen),
  cranelift backend 2x goal (~5% end-to-end today), compiler-perf goal 2026-2027.

## Track A - configuration, no rustc build (1 h)

Expected end-to-end on a dev loop, from measured link + frontend numbers:

| A | Change | Evidence | Payoff |
|---|---|---|---|
| A1 | swap GNU ld for wild (or mold) | ripgrep link: 352 ms (GNU ld) vs 42 (lld) vs 18 (mold) vs 16 (wild) | 0.3-1.3 s per link |
| A2 | use nightly + `--jobs-frontend=4` | Rust blog table | -30% to -38% frontend |
| A3 | `debug = "line-tables-only"` for dev | cg_clif measurements | link + disk + codegen |
| A4 | `jobs = 3` while building | 3.2 GB free, 300 MB/rustc + linker spikes | fewer OOM stalls |
| A5 | sccache (optional) | repeated cold builds only | 0 for incremental |

Config lands in the project's `.cargo/config.toml` (linker) and `Cargo.toml` (profile).

## Track B - local rustc build, only if A is exhausted

1. `rustup component add rust-src`, clone rust-lang/rust at the nightly tag.
2. `./x.py build --stage 1 --jobs 2 compiler/rustc` (~1.5-3 h, do it overnight).
3. Incremental driver rebuild after a change: 3-8 min. Budget one experiment per sitting.

## Track C - patch targets, in order (weeks)

From our own `-Ztime-passes` on the mid crate:

| C | Target | Cost now | Why it wins |
|---|---|---|---|
| C1 | `generate_crate_metadata` | 146 ms | rmeta encode is serial and copied into every downstream crate |
| C2 | monomorphization collector | 130 ms | serial graph walk, no incremental reuse |
| C3 | `type_check_crate` retained state | 108 ms + RSS | `TypeckResults` dominates incremental memory |

Method: `-Zself-profile` for queries, `valgrind --tool=dhat` for allocation sites,
one change per branch, `rustc-perf` locally before any upstream PR.
Realistic payoff 5-15% for weeks of work - this is why A comes first.

## Track D - strategic

Do not rewrite rustc. If you want to own a speedup, copy the Wild model: a focused
single-purpose reimplementation (linker) beats the general one by 20x. The compiler-level
analogue is a check-only / debug-only pipeline, not a new general compiler.

## Order

1. Week 1: A1-A4, verified on the real project with `busty` (3 reps, interleaved).
2. Week 1: save a baseline (`busty baseline save <run> --as local`) so later claims are paired.
3. Week 2: `-Zself-profile` + dhat on their largest crate; pick C1 or C2 by measured share.
4. Week 3+: rustc build overnight, one patch, measure, repeat.

## References

- https://blog.rust-lang.org/2026/11/16/enabling-parallel-frontend-on-nightly/
- https://goals.rust-lang.org/2026/compiler-performance-optimization.html
- https://goals.rust-lang.org/2026/tpde.html
- https://goals.rust-lang.org/2026/improve-cg_clif-performance.html
- https://efraingaray.com/en/blog/wild-vs-mold-rust/
- https://rustc-dev-guide.rust-lang.org/building/optimized-build.html
- https://rustc-dev-guide.rust-lang.org/memory.html
