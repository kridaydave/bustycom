# std_inventory — the std surface blueline's tree forces

Counts every `std::`/`core::`/`alloc::` path the first test object's tree names, per crate, and
renders [`reports/std-inventory.md`](../../reports/std-inventory.md) from the counts. The report is
the only output a human reads; everything it says is a cell of the summary JSON this writes.

```sh
python3 scripts/std_inventory/inventory.py             # stage, scan, render the report
python3 scripts/std_inventory/inventory.py --check     # fail if the report drifted from the counts
```

That is the whole interface. `--check` needs a staged tree, a clone and crate downloads, and about
twenty minutes of scanning, so it is not wired into CI; the synthetic tests that prove the gates and
pin the extractor's failure modes are, in the `compat` job. No compiler runs at any point.

## What it reads, and where it writes

| input | from where |
|---|---|
| the tree | `kridaydave/blueline` at the commit in `experiments/compat-inventory/results/inventory.json` `provenance`, cloned into `--work` |
| the compiled set | that same census artifact: 138 crates, each with the features the host build enabled |
| crate sources | `~/.cargo/registry/cache/<name>-<version>.crate` when present, `static.crates.io` otherwise, extracted under `--work/vendor` |
| output | the summary JSON under `--work`, and `--report` (default `reports/std-inventory.md`) |

`--work` defaults to `~/.capy/work/std-inventory`, never a path inside the repository: the clone and
the extracted crates are about 100 MB and are scratch. Nothing is installed, no compiler runs, and the
pinned tree is never modified.

## How it counts

Four passes per crate, with `tests/`, `examples/`, `benches/` and `fuzz/` excluded because
`cargo check` does not build them:

1. **walk modules.** The scan follows `mod name;` declarations from each crate root (`src/lib.rs`,
   `src/main.rs`, a root `lib.rs`/`main.rs`, `build.rs`), so a file whose `mod` is cfg'd out is never
   read. A package with none of those roots is walked as a directory instead, and the report says
   how many were.
2. **blank non-code.** A scanner replaces comments, string, byte-string, raw-string and char
   literals with spaces, at equal length, so offsets survive and prose never counts.
3. **evaluate cfg.** `#[cfg(...)]` items whose predicate is false for `x86_64-unknown-linux-gnu`
   with that crate's recorded features are blanked. The predicate is read from the *unblanked* text
   (blanking turns `target_arch = "aarch64"` into `target_arch =`, which no evaluator should treat
   as "keep"). Facts: `target_os=linux`, `target_arch=x86_64`, `unix`, `target_env=gnu`,
   `target_pointer_width=64`, `debug_assertions`; an unparsed predicate keeps the code, because
   over-counting is recoverable and a silently dropped `use` is not.
4. **extract paths.** Every `use` tree is expanded to leaf paths (nested trees included); every
   qualified `std::`/`core::`/`alloc::` path outside a `use` statement is matched. Item keys
   truncate after the first upper-cased segment, so `std::collections::HashMap::new` is
   `std::collections::HashMap`; a glob import counts as its module. Bare prelude identifiers and
   `.method(` call sites are counted separately, because they are the surface a path extractor
   cannot see.

`inventory.py` runs the scan twice, once with the cfg pass and once without (`--no-cfg`), so the
report can price exactly what the filter removes instead of asserting it.

`analyze.py` then groups items by prefix, ranks them by references and crate breadth, computes the
greedy set cover and the tree's dependency levels from `Cargo.lock`, and renders the page. The group
assignment is the one hand-written part; it is a prefix table with a handful of overrides, and it
moves no count, only which row a count appears in.

## What it cannot see

Stated where a reader meets it in §6 of the report, and worth repeating here: the prelude (bare
`Vec`, `String`, `Ok`), method resolution through bounds and deref, operator and `?` desugaring, and
all code a proc-macro generates. A path census is a lower bound on the surface and an upper bound on
the crates, which is why the report publishes both the prelude-name and method-name counts beside it.

## Files

- `inventory.py` — the one-liner: stage, extract, analyse, render, `--check`.
- `extract.py` — the scanner; writes per-crate, per-item counts (`--no-cfg` for the unfiltered pass).
- `analyze.py` — grouping, ranking, set cover, dependency levels; renders the page.
- `template.md` — the report with `{{placeholders}}`; `analyze.py` fills every one and fails rather
  than emit a page with one left.

Exit codes: 0 done, 2 bad input or an inventory too small to be the tree (a gate must fail on an empty
scan), 3 a wall budget that ran out. A census taken on another host triple is refused rather than
evaluated against these cfg facts, and the checked-out `Cargo.lock` is hashed against the census's own
digest.

`scripts/test_std_inventory.py` runs in the `compat` job. It pins the ways this census went quietly
wrong before review — a cfg predicate with a string value, a nested `use` tree, a glob import, a file
behind a cfg'd-out `mod`, a `#[path]`-routed module, an undecidable `#[cfg_attr(path = …)]` route,
and a fully-qualified `::std::` path — and the gates that must fail: an edited
published number, `--check` without a report, a report without the unfiltered pass, and an inventory
with no crate in the census.
