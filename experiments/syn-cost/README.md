# syn-cost — what the v1 front end costs the parse phase

`docs/busty-compiler-architecture.md` picks `syn` for v1 parsing and states what that choice
costs in bytes. This directory is the measurement behind that paragraph, and it exists because
every other phase in the architecture has a measured number and parsing had none.

Two arms over one tree, both reading the same files in the same order:

- **stream** parses each file, drops its AST, and keeps the peak of live allocation. This is
  the design's arm: the parse phase holds one file.
- **hold** keeps every parsed `syn::File` to the end of the tree. This is the arm the design
  rejects — and it is what prices a crate-wide parse, which is the shape the plan's own
  measurements say not to build.

The occupied figure comes from the probe's counting global allocator (bytes allocated minus
bytes returned), so it is the AST and its containers rather than the process's page cache, and
it is a lower bound: allocator headers and size-class rounding are not counted. `VmHWM` is
printed beside it and includes the probe's own image.

## What is claimed, and what would falsify it

The claim: **parsing one file at a time costs the file, not the crate, and holding the parsed
crate costs about a kilobyte and a half per source line.**

Falsifiers, all reported below or in `results/syn-cost.json`:

- a hold slope that is not linear in source lines — the per-line readings of the rungs rising
  by more than two percent, in which case no 1M figure is carried;
- a streaming peak that grows with the crate, which would mean the arm holds more than one
  file;
- a streaming arm peaking at or above the holding arm, which would mean the two are
  mislabelled;
- an arm that consumed zero files or zero items: the gate fails on an empty rung and never
  passes it.

The gate lives in `scripts/render.py:verdict` and `measure.py` exits 4 when it fails.

## The published block

Rendered from `results/syn-cost.json` by `scripts/render.py` and re-derived, character for
character, by `scripts/check_render.py`, which also mutates one published figure at a time and
requires the block to move.

<!-- syn-cost:claims (rendered from results/syn-cost.json by scripts/render.py; re-derived by scripts/check_render.py) -->
| type | bytes |
|---|---:|
| `syn::File` | 72 |
| `syn::Item` | 352 |
| `syn::Expr` | 176 |
| `syn::Stmt` | 352 |
| `syn::Type` | 224 |
| `syn::Pat` | 184 |
| `syn::Attribute` | 256 |
| `syn::ItemFn` | 352 |
| `syn::Signature` | 288 |
| `syn::Block` | 40 |
| `proc_macro2::TokenStream` | 32 |
| `proc_macro2::TokenTree` | 32 |
| `syn::Lit` | 24 |
| `syn::Path` | 48 |

| arm | rung | lines | files | source bytes | items | occupied peak (MiB) | one file (MiB) | VmHWM (MiB) | B/line | B/item |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| stream | 100k | 100000 | 858 | 2521971 | 11696 | 0.567 | 0.383 | 4.348 | 5.9 | 50 |
| stream | 500k | 500000 | 4287 | 12720336 | 58554 | 1.025 | 0.383 | 5.160 | 2.1 | 18 |
| hold | 100k | 100000 | 858 | 2521971 | 11696 | 134.664 | 0.473 | 152.531 | 1412.1 | 12073 |
| hold | 500k | 500000 | 4287 | 12720336 | 58554 | 674.207 | 0.901 | 749.492 | 1413.9 | 12073 |

Holding a parsed crate costs **1413.8 B per source line** and **12.1 kB per top-level item** (least squares through the origin over 2 rungs; the per-line readings differ by 0.13%, so the rungs are the same shape and the number is not a fit's accident). Carried to 1,000,000 lines that is **1413.84 MB, 943% of the 150 MB target and 9.4x over it**; that 1M cell is **extrapolated**, not measured.

One file at a time instead, and each figure with its own subject: over `regex-automata-0.4.19`'s 100 files and 2.71 MB of source the streaming arm peaks at **6.553 MiB** of live allocation, its largest single file being 221142 B of source; over the 500k tier's 4287 files and 12.72 MB it peaks at **1.025 MiB**, and the worst single file there adds **0.383 MiB** above the run's previous high-water mark.
<!-- /syn-cost:claims -->

## What this does not establish

- **Not a rustc comparison.** The hold arm prices a design nobody should build. rustc's own
  expanded-AST row at 1M (`experiments/frontend-1m/map.json`) is the comparison the
  architecture document makes, and it is made there from that artifact, not here.
- **Not a wall-time result**, and no claim about syn's parse speed.
- **Not a language-coverage claim.** Both rungs are the repository's generated tiers, which
  are self-similar by construction; the real-crate arm prices the per-file bound on one real
  crate out of the local cargo cache and says nothing about a crate whose files are larger.
- **Not the whole parse phase.** The design's parse produces the store's HIR rows, and the
  lowering cost is `experiments/flat-store`'s measured arena bytes, not this arm's.
- The occupied figure omits allocator overhead, so the block's per-line rate is a floor on the
  AST's true footprint, not a ceiling.

## Reproduce

```bash
cargo build --release --offline --manifest-path experiments/syn-cost/Cargo.toml
./experiments/syn-cost/scripts/measure.py --tiers 100k,500k   # regenerates the artifact + block
./experiments/syn-cost/scripts/check_render.py --mutate       # re-derives it, and tests the check
```

`measure.py` generates each tier with `scripts/gen_fixture.py` (deterministic: same seed, same
bytes) and records each tree's digest in the artifact, so a changed fixture shows up as a
changed fingerprint rather than as a moved number.

## Files

| file | what it is |
|---|---|
| `src/main.rs` | the probe: `sizes`, and `parse <root> [--hold]` with the counting allocator |
| `scripts/render.py` | the block and the gates, in one place |
| `scripts/measure.py` | generates the tiers, runs the arms one process at a time, writes the artifact |
| `scripts/check_render.py` | re-renders the block from the artifact and runs the mutation test |
| `results/syn-cost.json` | the artifact every figure above is rendered from |
