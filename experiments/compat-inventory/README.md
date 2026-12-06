# compat-inventory — the language surface blueline's build compiles

The rewrite's first test object is `kridaydave/blueline` (58,564 lines of Rust,
edition 2024, ~30 direct dependencies). This directory is the instrument that
answers, by counting: **what does that exact tree make a compiler implement?**

It compiles nothing itself and claims no speed or memory: it resolves the locked
tree, records which files a real build reads, and counts Rust constructs in those
files. The report is [`docs/compat-inventory.md`](../../docs/compat-inventory.md);
the artifact beneath it is [`results/inventory.json`](results/inventory.json).

## What the instrument does

| step | instrument | what it decides |
|---|---|---|
| 1 | `cargo metadata --locked --filter-platform <host>` | the package graph, each target's edition, crate types and root |
| 2 | `cargo check --locked` behind [`rustc_recorder.py`](rustc_recorder.py) | which packages this platform actually compiles, and each unit's edition, crate types and enabled features |
| 3 | each unit's dep-info file (`--emit=dep-info`) | the exact set of `.rs` files the unit read, including every `mod` the cfgs selected |
| 4 | [`census/`](census) (`syn` visitor) | the constructs in each file: one JSON line per file |
| 5 | a source scan of each `build.rs` | the `cargo:` directives it prints and the tools it drives (`cc`, `cmake`, `pkg-config`, `bindgen`, `Command`) |
| 6 | [`scripts/compat_inventory.py`](../../scripts/compat_inventory.py) | per-crate and per-feature counts, and the order of attack |

Nothing is read out of a manifest: a file is in the inventory because rustc opened
it. Nothing is grepped for a construct: every language count is a node of a parsed
syntax tree, and a file that fails to parse fails the run rather than being skipped.

## Reproduce

```sh
python3 scripts/compat_inventory.py                 # clone pinned tree, check, census
python3 scripts/compat_inventory.py --check         # same, then compare with results/
python3 scripts/compat_inventory.py --compare out/inventory.json
```

Needs a Rust toolchain (the tree's `rust-toolchain.toml` picks it), a C compiler
(`rusqlite` is `bundled`) and network for the crates.io fetch. The full tree takes
a few minutes in CI (the `compat` job in `.github/workflows/busty.yml`), which is
also where the artifact behind the documentation is produced.

## Two numbers this census cannot see

- **Items inside macro invocations are not counted as items.** `syn` does not
  enter a macro's token stream, so code written as `macro_rules!` expansions is
  counted as `macro_tokens` instead. `results/inventory.json` carries that volume
  beside the item counts so the omission is measurable rather than invisible.
- **cfg'd-out modules are not in the inventory**, because they are not compiled:
  the file set is the build's, not the crate's source tree. A tree with more
  targets than `lib` + `bin` (tests, benches, examples) would have a larger
  surface; `cargo check`'s default targets are what is measured, and the dev-only
  crates behind `blueline`'s tests are therefore out of the inventory.

## Files

- `census/` — the `syn` visitor; one JSON line per file, `--files LIST` in.
- `rustc_recorder.py` — the `RUSTC_WRAPPER` that logs argv and runs the real rustc.
- `results/inventory.json` — the artifact the report is rendered from.
- `reproduce.sh` — the two commands CI runs.
