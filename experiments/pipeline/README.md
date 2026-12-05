# pipeline — the streaming front half and the per-item LLVM feed in one process

The programme has two measured halves that had never touched: a streaming front
half that lowers a tier file by file into the flat store and a per-item bundle
(`experiments/target-shape`), and a feed that drives real LLVM one bundle item at
a time (`experiments/codegen-feed`). Each was measured holding its own bundle in
its own process. This directory runs both in **one process over one crate**, which
is the configuration the memory target is about, and measures the composed peak
as a process.

The IR is still a stand-in built from bundle rows, not compiled Rust. Every row
below is a property of **this prototype at the rung it names**: nothing here is a
property of "the rewrite", and neither wall time nor a rewrite's speed is claimed.

## What is claimed, and what would falsify it

The claim: **the composed peak is the resident store plus a bounded per-item
constant** — the join adds no term that grows with the crate except the store
itself, and the one residual that does grow is LLVM's own context retention when
the context is reused across modules, which a fresh context per item removes.

Falsifiers, all published below:

- a read+feed peak that grows with item count faster than the store does;
- a join whose objects differ from `codegen-feed`'s feed arm on the same bundle,
  or whose store or bundle digests differ from `target-shape`'s committed rows —
  a pipeline that is cheaper because it dropped work is not a result;
- an arm that consumes zero items: the gate fails on an empty rung and never
  passes it.

## The pipeline

One process, two stages, each stamped when it ends:

1. **ingest+lower** — `flat_store::stream_with_store_shape` walks the tier one
   file at a time; `target-shape`'s `BundleRows` observer encodes each item's
   block as its file closes, so the front half holds one file's rows. The store
   that comes back is **kept alive across the feed**, because the composed peak
   is the store plus what codegen adds on top of it.
2. **read+feed** — `codegen-feed`'s reader and LLVM feed: one index entry read at
   a time, one block decoded, one module built, verified, optimised, one object
   emitted and the module (or the context) disposed before the next item.

`join` is the composed arm. `join-fresh` is the same feed with a fresh
`LLVMContext` per item, `join-batch` is the front half holding every item's block
(`target-shape`'s control), and `join-module-batch` builds every item's functions
into one module (`codegen-feed`'s control). The four arms price, in one process,
what the isolated measurements priced apart.

Both binaries are codegen-feed's code: `src/llvm_feed.rs` is its `add_item`,
`add_function`, `hash_function` and `Llvm`, and `src/reader.rs` its bundle reader,
carried across unchanged. `src/main.rs` adds the store, the stage stamps and the
order. The equivalence gate is what keeps that copy honest.

## Where each rung ran, and on which LLVM

The device runs the `100k` and `250k` rungs on its own LLVM; the free Colab CPU
runtime runs `250k` and `1m` on its own, and the artifact names the version on
every row. Slopes are computed **per host and per LLVM name** and never across
one. The `1m` composed peak is measured, not extrapolated: the row is present
because an arm ran at that rung, and an arm that did not finish leaves no row.

<!-- pipeline:claims (rendered from results/pipeline.json by scripts/measure.py; re-derived by scripts/check_render.py) -->
<!-- /pipeline:claims -->

## What the join costs, per stage

The table's `ingest+lower` and `read+feed` columns are the process's own
`VmHWM` at the two stage boundaries, and `composed` is the same high-water at
process exit — the max over stages, because the max, not the sum, is what a budget
spends. `VmHWM` resets at `exec`, so it is this process's peak and carries no
mark from the driver. The 10 ms whole-tree `Pss` curve runs beside it: each stage
stamps a `time: {...}` row, and the artifact records the window peak for each
window and how many samples landed in it, so a stage with no samples says so
rather than quoting a neighbour.

`Pss` reads below `VmHWM` whenever this host runs several copies of the same
binary: the LLVM library's code pages are shared, and Pss counts a shared page
once across the processes that map it, while `VmHWM` counts every page this
process has touched. That is why `VmHWM` is the basis and the curve is beside it.

The composed peak is the store plus the feed's working set. The store is the
growing term, and its growth is what the front half's own rows price; the feed's
working set is one block, one module's IR and LLVM's context, all bounded per
item. The one term that is **not** bounded is the context LLVM keeps when it is
reused across modules: the `fresh ctx` column is the same pipeline with that
retention removed, and the slope table says how much per item it costs. That is a
property of LLVM 23's context, not of the join; the join's job is to hand it one
module at a time, which it does.

**A body-less item is fed as a unit.** The two experiments disagreed here: the
front half's read pass (`target-shape`) runs its backend over an item's bodies and
emits nothing for an item with none, while the LLVM feed (`codegen-feed`) emits
one object for every item and synthesises a function for a body-less one. The
digests decide, not a preference: `objects_emitted` must equal `items`, and the
per-item object list is compared against codegen-feed's own. The join therefore
adopts codegen-feed's convention, and the `functions` and `objects = codegen-feed`
columns are the check that it did. The other bundle fields agree row for row:
`verify` compares every entry's `stmts` against its block's statement rows, each
entry's hash against the block's, and every body's extent inside the rows it
indexes, and counts every item whose block does not carry exactly one definition
row.

## Equivalence: the join loses nothing

Four gates run in the same session as the measurement and all four fail the run:

| what | how | result |
|---|---|---|
| the store is `target-shape`'s | `sha256(codec::encode(store))` from the join's own store against the committed `check-store-digest` row for that tier, and the audited ingest path's digest against the same row | block column |
| the bundle is `target-shape`'s | `sha256` of the bundle the join wrote against the committed `check-bundles-identical` row for that tier | block column |
| the bundle is the store, row for row | `pipeline verify` re-ingests and compares every row against the store it came from, and bounds every span inside its file | block column |
| the objects are `codegen-feed`'s | `codegen-feed feed` over the same bundle with the same `--object-hashes`; the per-item `sha256` lists are compared byte for byte, with `function_hash` and `row_fold` beside them | block column |

## What the constant does not include

A reader deciding a budget should know what this prototype is not:

- no type checking, no MIR, no monomorphisation, no metadata decode — the job is
  much smaller than rustc's pre-codegen set;
- the front half's lowering is the published ingest's model (statement kinds,
  primitive locals, no instantiation), and the store is the folded shape;
- LLVM is initialised when the feed starts, so the ingest stage does not carry
  its target machine's working set; a real rustc links LLVM from the start.

## Reproducing

```sh
TIERS=100k,250k ./reproduce.sh     # fingerprints, then peaks beside the committed ones
```

The script exits 2 on any fingerprint drift, re-renders the block above from the
artifact and mutates every published figure, and prints fresh peaks beside the
committed ones — it never compares a peak, because process peaks move with the
host. The `1m` rung is measured on the free Colab CPU runtime by
`scripts/remote_run.py`; `scripts/measure.py merge` combines the two hosts'
artifacts into the committed one.
