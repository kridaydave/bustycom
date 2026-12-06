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

The claim: **the composed peak is the resident store plus the per-item feed's own
growth, within a small printed residual** — the term that grows with the crate is
the store, and the join adds at most **0.0239** MiB per 1,000 items beyond what
the store and the feed measured alone account for, a twentieth of the store's own
slope. "Bounded per item" is meant literally: the feed holds one block, one module
and one context at a time.

Falsifiers, all published below:

- a join residual that is not small against the store's slope — a fifth of it, or
  a residual that moves between rungs — which would be a join adding a term
  neither half has. The table prints that difference per arm: the reused arm sits
  **-0.0044** below the sum and the fresh arm **+0.0239** above it, a few MiB at
  `1m` and a twentieth of the store's own slope, stated rather than rounded away.
  (The feed's two-rung fit has no residual degrees of freedom, so its own spread
  is zero by construction and is not the allowance this row uses.)
- a fresh-context arm whose slope is not smaller than the reused-context one,
  which would mean the residual is not LLVM's context retention;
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

Every arm hashes each object it emits, through one reusable buffer, so the join's
measured peak carries the read-back as well; `codegen-feed` only hashes when
`--object-hashes` is passed, so its own arms are unchanged.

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

Every rung in the block was measured **on the device**, one rep per arm, and the
artifact names the LLVM version on every row; slopes are computed **per host and
per LLVM name** and never across one. The free Colab CPU runtime was tried for
the `1m` rung three times and lost its session each time before an arm finished,
so no Colab row exists — the `1m` row is a device reading, and the block's `host`
column says so. The `1m` composed peak is measured, not extrapolated: the row is
present because an arm ran at that rung. The one arm that did not run at `1m` is
`join-module-batch` — one module holding every item's functions is the control
`codegen-feed` already prices, it ran only at the two device rungs, and it is not
part of what the `1m` row settles. Its cell is an em dash, not a projection.

<!-- pipeline:claims (rendered from results/pipeline.json by scripts/measure.py; re-derived by scripts/check_render.py) -->
| rung | host | LLVM | lines | items | ingest+lower | read+feed | composed | PSS 10 ms | batch front | fresh ctx | module batch |
|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 100k | device | 23.1.3 | 100000 | 18,086 | 33.414 | 65.527 | 65.527 | 62.484 | 71.270 | 63.707 | 170.762 |
| 250k | device | 23.1.3 | 250000 | 45,258 | 47.219 | 83.941 | 83.941 | 79.668 | 99.934 | 77.660 | 308.586 |
| 1m | device | 23.1.3 | 1000000 | 181,069 | 113.230 | 171.391 | 171.391 | 150.427 | 242.133 | 145.297 | — |

Slopes, MiB per 1,000 items on each host's own LLVM (composed peak at VmHWM):

| arm | host · LLVM | rungs | MiB / 1,000 items | over the store | vs store + feed alone | max residual |
|---|---|---|---:|---:|---:|---:|
| join | device · LLVM 23.1.3 | 100k, 250k, 1m | 0.6477 | 0.2048 | -0.0044 | 0.444 |
| join-fresh | device · LLVM 23.1.3 | 100k, 250k, 1m | 0.4998 | 0.0569 | 0.0239 | 0.204 |
| join-batch | device · LLVM 23.1.3 | 100k, 250k, 1m | 1.0479 | 0.6050 | — | 0.104 |
| join-module-batch | device · LLVM 23.1.3 | 100k, 250k | 5.0723 | 4.6294 | — | 0.000 |
| store | device · LLVM 23.1.3 | 100k, 250k, 1m | 0.4429 | — | — | 0.002 |

Against the 150 MB internal target, at the 1m rung (decimal MB, MiB x 1.048576):

| reading | MiB | MB | 150 - MB |
|---|---:|---:|---:|
| join, one reused context | 171.391 | 179.72 | -29.72 |
| join, a fresh context per item | 145.297 | 152.35 | -2.35 |
| ingest+lower alone | 113.230 | 118.73 | 31.27 |
| the store's reserved arenas | 80.197 | 84.09 | 65.91 |

Equivalence, in the same session as the rows above:

| rung | store digest = target-shape | bundle digest = target-shape | verify rows | objects = codegen-feed | functions | row fold |
|---|---|---|---|---|---|---|
| 100k | identical | identical | 0 mismatches | identical | identical | identical |
| 250k | identical | identical | 0 mismatches | identical | identical | identical |
| 1m | identical | identical | 0 mismatches | identical | identical | identical |

Carried rows, read from the two experiments' committed artifacts in this run:

| source | rung | row | value |
|---|---|---|---:|
| target-shape (colab-cpu) | 1m | front half, read pass a stand-in, MiB | 93.291 |
| codegen-feed | 250k | feed, one reused context, MiB | 62.219 |
| codegen-feed | 250k | batch, one module, MiB | 325.758 |
| codegen-feed | 100k–250k | feed slope, one reused context, MiB per 1,000 items | 0.2092 |
| codegen-feed | 100k–250k | feed slope, fresh context, MiB per 1,000 items | 0.0330 |
| codegen-feed | 100k–250k | batch slope, MiB per 1,000 items | 6.0210 |
<!-- /pipeline:claims -->

## The answer: the store, plus a bounded per-item constant

Read off the slope table, per 1,000 items over three rungs: the store's reserved
arenas grow at **0.4429 MiB**, and the composed peak grows at **0.6477** with one
reused LLVMContext and **0.4998** with a fresh one. So the join adds **0.2048**
MiB per 1,000 items over the store with one context and **0.0569** with a fresh
one — the per-item constant. The composition test is the last column: the reused
arm's composed slope is **-0.0044** against the store's slope plus the feed-alone
slope `codegen-feed` measured (0.2092), and the fresh arm's is **+0.0239** against
the fresh feed-alone slope (0.0330). So the join reproduces the feed's own growth
to within that residual — a few MiB at `1m`, and no more than a twentieth of the
store's slope — and adds nothing beyond it; the residual is printed, not rounded
to zero. What a fresh context per item removes is the
difference between the two join rows, which is LLVM's per-module context
retention, not the join.

The batch controls do grow, and by how much: the front half holding every block
adds **0.6050** MiB per 1,000 items over the store, and one module for every item
adds **4.6294** (two rungs only, `100k` and `250k`). That is the composition the
two isolated experiments claimed, priced inside one process instead of two.

## The reading the ceiling question asks for: it does not meet the target

At the `1m` rung the composed pipeline reads **171.391 MiB with one reused
context (179.72 MB) — 29.72 MB over the 150 MB internal target** — and
**145.297 MiB with a fresh context per item (152.35 MB), 2.35 MB over**. Neither
arm lands inside the target, so the honest statement is that the per-item join
prices at almost exactly the target's own size and the last few megabytes are
lost on LLVM's per-item working set, not on anything the join accumulates.

What decides that is not the join's constant: **ingest+lower alone is 113.230 MiB
(118.73 MB), and the store's reserved arenas are 84.09 MB of the 150 MB.** The
front half already spends most of the budget before codegen starts, and the feed's
own floor — LLVM's context, one module, one object — spends the rest. A design
that meets 150 MB at `1m` has to move the store or the feed's floor; a design
that only reorders the join cannot, because the join is not where the bytes are.

Three things a reader of that fit should know. A least-squares line through three
rungs has one residual degree of freedom and the table prints it: the join's is
0.444 MiB, the store's 0.002, so the join's line is a trend and not a law. The
`1m` composed peak is a reading, not a fit. And the `PSS` column reads below
`VmHWM` at this host because libLLVM's code pages are shared by the runs above
it — `VmHWM` is the basis for every MB row here and the curve is beside it.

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
host. `scripts/measure.py merge` combines rung artifacts measured in separate
sessions into the committed one, and `scripts/remote_run.py` exists for a host
whose LLVM differs from this one's.
