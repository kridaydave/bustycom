# target-shape

The composed shape, built small enough to measure: **one front end that streams a
tier file by file into the flat store and a per-item bundle, then a separate pass
that walks the bundle one item at a time.** It answers the question four earlier
experiments left open — whether the front half's removals compose, or whether the
peak just moves somewhere else when you put them together.

This is a prototype at the rungs it measures, not a compiler. It does not type-check, it does
not monomorphise, and it has no LLVM behind the read pass; the read pass is a
stand-in for the codegen feed. Every row on this page is a property of **this
prototype at the rung it names**.

## What is claimed, and what would falsify it

The plan's floor table (`plans/rustc-memory-speed-plan.md` in the Busting Bro drive,
`~/.capy/drive/captain-busting-bro/`, not this repository; "What a streaming
rewrite still has to hold at 1M") reads as an addition: the resident peak is the
store plus one item's working state, so a streaming front half costs the store and
a constant, and the constant does not grow with the crate.

A composed pipeline is not one process, so this directory measures **each stage as
its own process** and reports the peak of each and the max over stages — because
the max, not the sum, is what a budget spends. Falsifiers, all of which are
published below:

- a stage's peak growing faster than the store does with the tier;
- the batch arm (every item held) and the stream arm (one item held) writing
  different bytes, which would mean the drop lost something;
- the store the stream produces differing from the store the published ingest
  produces, byte for byte;
- the bundle not matching the store row for row.

## The design

```
tier (8,570 files at 1M, one file at a time)
  └─ flat_store::stream_with_store_shape ──► flat store        (resident: this is the store)
        └─ Rows::file_start/item/body/node ─► one file's items (transient: dropped at file_end)
              └─ bundle::format::encode_block ─► stream.bundle (on disk: blocks, then an index)
                                                   │
                          read --index pread ──────┘ one 40 B entry, one block, one decoded item
```

The front half reuses the published ingest rather than re-implementing one:
`experiments/flat-store/src/ingest.rs` gained a `Rows` observer and a
`stream_with_store_shape` entry point, and the lowering, the def path hashes, the
span clamps and the model rows are the same code `flat_ingest` runs. Observers see
the rows the store pushed — `Rows::body` is handed the store's own statement,
local and scope slices — so a bundle block cannot describe a different compilation
than the store holds.

**The bundle item is one definition**, not one file: its def row, its HIR rows,
its body's statement/local/scope rows, the strings those rows name and the types
those locals carry, all with item-local ids. The global index — signatures,
predicates, impl headers, the cross-item type interner — stays in the store,
which is what keeps a block decodable with no other block read (the property
`experiments/flat-bundle` priced).

**Two modes write the same bytes.** `--mode stream` hands each item's block to the
writer and drops it before the next file is read. `--mode batch` keeps every block
until the crate is lowered. They are the same front end with one buffer more or
less, which is why their bundles are byte-identical and the difference between
their peaks is exactly what holding the crate's IR costs.

**The writer holds no index.** Each item's 40-byte entry goes to a staging file as
the item closes and the blocks go to a second one; `finish` writes the header,
shifts the index onto the block base and streams both out. The only `O(crate)`
term the front half adds is the file table — one name per source file.

**The read pass reads no index.** `read --index pread` fetches one 40-byte entry
per item and one block into one reusable buffer; `read --index hold` holds every
entry, which is the shape `worker::read::Bundle` uses, and the difference between
the two rows is the price of the index. Neither reads the file table, so nothing
in the measured pass allocates with the crate.

## What the measurement says

The instrument is `ru_maxrss` from `wait4` (exact per-process high-water) beside a
whole-tree `Pss` curve at 10 ms. `exec.run` forks from the driver, so `ru_maxrss`
cannot read below the driver's resident set at that fork: **`/bin/true` down the
same path, immediately before each stage, is that floor**, and it is reported per
rung rather than subtracted. The process peak published here is the upper end of
`[tree Pss peak, max(ru_maxrss, floor)]`, with `ru_maxrss` printed beside it.

<!-- target-shape:claims (rendered from results/peak.json by scripts/measure.py render; re-derived and compared by scripts/check_render.py) -->
Every figure below is a field of `results/peak.json`, rendered by `scripts/measure.py render` and re-derived by `scripts/check_render.py`.

| rung | host | lines | store arenas (MB) | front half (MiB) | read pass (MiB) | composed peak (MiB) | batch peak (MiB) | holding the crate costs (MiB) |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| 10k | device | 10,000 | 0.8 | 4.4 | 2.7 | 4.4 | 5.2 | 0.8 |
| 250k | device | 250,000 | 21.0 | 27.3 | 2.7 | 27.3 | 47.3 | 19.9 |
| 1M | colab-cpu | 1,000,000 | 84.1 | 93.3 | 2.4 | 93.3 | 177.2 | 83.9 |

`composed peak` is the max over the streaming design's own stages — the front half, then the read pass — because that is what a budget spends. `batch peak` is the same pipeline holding every item's block until the crate is lowered, which is the whole-crate shape the removal replaces; `holding the crate costs` is that peak minus the composed one.

| rung | files | items | HIR rows | bodies | bundle (MB) | index (MB) | largest block (B) | store HIR rows grouped under the previous item |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 10k | 86 | 1,782 | 31,967 | 1,026 | 0.87 | 0.07 | 1,549 | 1,781 |
| 250k | 2,144 | 45,258 | 815,063 | 26,124 | 22.31 | 1.81 | 1,549 | 45,257 |
| 1M | 8,570 | 181,069 | 3,261,385 | 104,526 | 89.34 | 7.24 | 1,549 | 181,068 |

| stage at 1M | process peak (MiB) | `ru_maxrss` (MiB) | what it holds |
|---|---:|---:|---|
| front half, stream (`front --mode stream`) | 93.3 | 93.3 | the store, one file's rows, one block |
| front half, batch (`front --mode batch`) | 177.2 | 177.2 | the same rows and every block held to the end |
| read pass, one entry a time (`read --index pread`) | 2.4 | 16.1 | header, one entry, one block, one backend |
| read pass, whole index (`read --index hold`) | 16.0 | 16.1 | the same plus 7,242,760 B of index |

`process peak` is this process's own `VmHWM`, which resets at `exec`; `ru_maxrss` is printed beside it because it is the basis every rustc peak in this repository uses, and it retains the driver's resident set at fork — the floor measured on these forks was 16.2 MiB. Every row whose two bases agree is a row where the stage's own peak is above the floor.

| against | value | operands |
|---|---:|---|
| this prototype's composed peak at 1M | 93.3 MiB | peak of 93.3 MiB front and 2.4 MiB read |
| the whole-crate arm, same run | 177.2 MiB | peak of `front --mode batch` and the read pass |
| the store's own process, published path, same run | 167.6 MiB | `flat_ingest`, which keeps the ingest's row-for-row audit |
| the audit this front half drops | 74.3 MiB | 167.6 − 93.3 (MiB both sides) |
| the store's published process peak, another session | 168.6 MiB | `experiments/store-peak/peak.json`, 1M folded, on a loaded device: most of its gap to the arenas is the same audit |
| rustc's pre-codegen resident set | 6,093.5 MiB | `experiments/frontend-1m/map.json` `pre_codegen_peak_mb`, which is kB ÷ 1024 |
| under rustc's pre-codegen set | 65.32× | 6,093.5 MiB ÷ 93.291 MiB (MiB both sides: the same kB ÷ 1024 basis as this prototype's peak) |
| the 150 MB internal target | 65.2% of it | 97.8 MB ÷ 150.0 MB (decimal MB both sides: the peak converted) |
| the 832–851 MiB bar (a tenth of rustc's 1M peak) | 8.92–9.12× under | 831.9 MiB ÷ 93.291 MiB and 851.0 MiB ÷ 93.291 MiB |

rustc was measured at 1,000,000 lines and nowhere else, so every cell that divides by it is a reference point for that rung.

The composed-peak curve is 89.3 MiB per MLOC with a 4.2 MiB intercept, and the same fit taken on every rung below the top predicts the top one to 6.20% — a fit on the device rungs asked to predict a colab-cpu one, which is printed as the cross-host extrapolation it is.

The non-store term — the composed peak minus the store's reserved arenas, `front_minus_store_mib` — is 3.6 MiB, 7.3 MiB and 13.1 MiB at 10k, 250k and 1M, which is 82.3%, 26.7% and 14.0% of that rung's composed peak (`front_minus_store_share_pct`).

<!-- /target-shape:claims -->

## The constant, and what it measures

The plan's floor table reads as an addition: the resident peak is the store plus
one item's working state. Measured, that is what it is, with one correction a
reader should carry.

**The store grows faster than the rest, and the rest falls as a share of the
peak.** The front half's peak is the store plus the ingest's per-file work — one
file's text, the attribution scan, one file table, allocator slack — and that
extra is not constant: `results/peak.json`'s `front_minus_store_mib` is 3.6 MiB,
7.3 MiB and 13.1 MiB at 10k, 250k and 1M, which is 82.3%, 26.7% and 14.0% of that
rung's composed peak (`front_minus_store_share_pct`, both rendered in the block's
closing line). It grows with the tier but at less than the store's rate, so the
composed peak is monotone in the store — not in the item count, and not in the
non-store term, which grows while falling as a share. The trend crosses hosts
(1M is the colab-cpu rung, per the block's host column), so each rung is read as
its own run's ratio rather than as one host's series.

**The per-item working state is the read pass, and it is flat.** One entry, one
block, one decoded item and one backend's arenas: the read pass's own high-water
is the same at 250k as at 1M, and 1M is the smaller of the two. The largest block
in the whole bundle is under two kilobytes, and the only thing that lifts the pass
is the index, if you choose to hold it: the block's two read rows are that choice
priced, the same pass with and without the entries resident.

**What the removal removes is the crate's IR.** The batch arm is the same front
end holding every item's block; the gap between the two arms is those blocks plus
the allocator's own slack on them — the rung table prints the gap and the second
table prints the bytes held, so the two can be read against each other rather than
asserted to match. That is the composition claim: holding one item instead of all
of them is what a streaming front half buys, and what it leaves behind is the
store plus one file's rows, one block and one backend.

What the constant does *not* include, and a reader deciding a budget should:

- no type checking, no MIR, no monomorphisation, no metadata decode — the
  comparison against rustc's pre-codegen set is against a *much* smaller job;
- the read pass's backend is `experiments/flat-bundle`'s stand-in, whose working
  set is a fraction of what LLVM's is (that experiment's `K` is the ratio to
  carry, and it is not measured here);
- the store is the published ingest's model: statement kinds are all one kind,
  every local is one primitive type, and no type is ever instantiated.

## Equivalence: the same compilation, digest for digest

Three checks run in the same pass as the measurement, and all three fail the run:

| what | how | result |
|---|---|---|
| the store is the published ingest's | `sha256` of `codec::encode(store)` from the streaming entry point against the audited `measure_with_store_shape` path `flat_ingest` calls | identical |
| the stream lost nothing | `sha256` of `stream.bundle` against `batch.bundle` from the same tier | identical |
| the bundle is the store's rows | `verify` re-ingests and compares every row — def path hash and kind, each HIR node's kind and span, each body's owner and extent, each statement, each local's type hash and name, each scope — and bounds every span inside its file | 0 mismatches |

`verify` is not optional and not a total: it compares rows one at a time against
the store arena row each one came from, because three losses in this store once
passed every counter it had.

## The published store peak carries the ingest's audit

**This page's store rows were measured before the store's HIR node was packed** (a span plus one
kind/definition word where a kind byte and three bytes of alignment padding used to sit), and its 1M
rung came from the Colab CPU runtime, which cannot be re-reached from this host — so the artifact
below still prices the larger store. `experiments/store-peak` carries the store's current process
peak and `docs/claim-ledger.md` §12 tabulates this file's own fields beside what the same host would
read now, labelled as arithmetic. Nothing else on this page moved: the composition it measures is a
difference of two stages of the same front end.

`experiments/store-peak` published the store as a process at **168.6 MiB** (1M,
folded) against its arena counters — the block's `store arenas` column. This
experiment reproduces that number in its own session — `flat_ingest` through the same instrument reads **167.6 MiB**
— and then finds what the difference between it and this front half is: the
**row-for-row audit** `measure_with_store_shape` keeps for the fidelity check: its
node, def and body vectors hold one row per HIR row, definition and body — the
`HIR rows`, `items` and `bodies` columns — so the audit is the crate's own shape
resident a second time. The streaming entry point drops it, which is why this
front half's peak is **93.3 MiB** on the same tree at the same rung.

That is a correction to how the published number should be read, not a defect in
it: the audit is real work the fidelity gate needs, and the store-peak page says
`overhead` is "the ingest harness" without splitting it. It matters here because a
reader comparing this page against that one would otherwise conclude that a
streaming front half beats the store it contains. It does not: it is the same
store, with the instrumentation attached to a *run* rather than to the store.

## One defect in the store, found by the row check

The counter emits an item's `Item` HIR node immediately *before* the `item` event
that announces it, and the ingest stamps a node with the definition it was pushed
under. So every `Item` row in the store carries the **previous** definition's id:
at 1M that is 181,068 rows of 181,069. The count is on every rung's row above
(`store rows grouped by the previous item`), and this bundle does not copy it: the
observer holds the node until the event it introduces arrives, so a block holds the
item's own HIR rows. `verify` therefore groups the store's nodes the way the
counter announces them and reports the difference rather than requiring it.

The store's *bytes* are unaffected — the row is the same sixteen bytes either way
— and nothing published from `experiments/flat-store` moves. What is affected is
any consumer that reads HIR rows by `def`, which is why it is stated here and not
quietly worked around.

## Reproduce

```bash
./experiments/target-shape/reproduce.sh                 # the device rung
TIERS=250k REPS=1 ./experiments/target-shape/reproduce.sh

# 1M is measured on the free Colab CPU runtime, never on the device
python3 experiments/target-shape/scripts/remote_run.py --session ts1 --tiers 1m --detach
python3 experiments/target-shape/scripts/remote_run.py --session ts1 --poll
python3 experiments/target-shape/scripts/remote_run.py --session ts1 --fetch
python3 experiments/target-shape/scripts/measure.py merge \
  --artifacts experiments/target-shape/results/peak.json,experiments/target-shape/results/peak-1m.json

# the published block, re-rendered from the artifact, plus its mutation test
python3 experiments/target-shape/scripts/check_render.py --mutate --text
```

`reproduce.sh` checks the fingerprints **before** it measures anything: the tier's
digest, the store's digest, the bundle's digest, every arena and row count, and the
row-for-row check. A drift exits 2 and names the field. Process peaks move with the
host and are printed beside the committed ones, never compared.

Which rung ran where is a column of the table: the 250k rung on `poopmachine`, the
1M rung on the free Colab CPU runtime (two cores).

## Files

| file | what it is |
|---|---|
| `src/main.rs` | the four commands: `front`, `read`, `verify`, `digest` |
| `src/rows.rs` | the `Rows` observer: one file's items, one item's block, dropped |
| `src/bundle_write.rs` | the writer: no resident index, and the batch arm that holds every block |
| `src/read.rs` | the read pass: one entry, one block, one backend |
| `src/verify.rs` | the row-for-row comparison against the store |
| `scripts/measure.py` | the stages as processes, `ru_maxrss` + 10 ms tree Pss, the summary and the render |
| `scripts/check_render.py` | re-renders the block and runs the mutation test |
| `scripts/remote_run.py` | the 1M rung on the Colab CPU runtime |
| `reproduce.sh` | fingerprints first, then the block, then the peaks beside the committed ones |
| `results/peak.json` | the artifact every figure above is rendered from |

## What this is not

- **Not a compiler.** No name resolution, no type checking, no MIR, no codegen, no
  metadata. The comparison against rustc measures the distance between a store and
  a compiler, not a speed-up.
- **Not a claim about the rewrite.** It is one prototype at the rungs named, with
  the published ingest's own model rows.
- **Not a wall-time result.** The host is busy and wall is recorded, never claimed.
- **Not CI-gated.** Per the thread's brief, no workflow runs this, so nothing here
  is a required check: the numbers come from `results/peak.json`, `reproduce.sh`
  re-derives the fingerprints before it measures anything, and `check_render.py`
  re-derives the block and fails on any mutation of a figure in it. What it does
  not cover is a number the prose carries that the block does not — which is why
  the prose check exists and why every figure it allows is a block field.
