# flat-store

A standalone prototype of the first crate of the memory-thin compiler: typed arenas addressed by
32-bit ids, one structural interner per table, width-carrying spans, mark-based phase truncation, and
per-arena byte counters.

This is **U5** of the programme plan, `plans/rustc-memory-speed-plan.md` in the Busting Bro drive
(`~/.capy/drive/captain-busting-bro/`), which is not part of this repository. It is a prototype, not
the compiler: it does not parse Rust, ingest a real crate, or hold metadata. Its purpose is the
number the programme is gated on — **the byte counters here are what the global-index budget is checked against**, with no allocator
profiler, on any host, in about two seconds.

Stable Rust, `std` only, no dependencies. There is no path dependency on `harness/` and no dependency
on rustc.

## What the measurement says now

The programme's original ~194 MB index model has been measured and overturned. `reports/i1-type-index.md`
(BUST-11, in the Busting Bro drive) counted real layouts with `-Zprint-type-sizes` on six crates and 176,855 lines: distinct
monomorphised types run ~22 per 1,000 lines, so the global type index is **~15–29 MB at 1M lines**,
well under the ~150 MB budget. The type index is no longer what stands between Rust at 1M lines and
the ten-times budget.

That does not make ten times reachable on its own. The constraint moves to the arenas no `-Z` flag
reports — **HIR/MIR bodies and decoded metadata**. This crate exists to measure those: the at-scale
test below reports body and HIR arena bytes as its headline and the type arena as a secondary row.

## The target we measure against, and the bar it stands in for

**150 MB is a conservative internal target, not the bar.** It is a round number set early in the
programme against a 1.2–1.8 GB *projection* of rustc's peak at 1M lines, held roughly to a tenth of
that projection. The projection has since been measured, and the numbers that grade this page are
rendered from the artifacts that carry them:

<!-- store-peak:process (rendered from experiments/store-peak/peak.json by scripts/store_peak.py; re-derived and compared by scripts/check_ratios.py) -->
The store's process is measured in `experiments/store-peak/`. At 1,000,000 lines, ingest plus query, `ru_maxrss` reads **201.8 MiB** with a path row per node and 156.0 MiB folded; divided by rustc's measured 1M peak that is **41.2–42.2×** (8,318.6 MiB ÷ 201.8 MiB) and 53.3–54.6× (8,318.6 MiB ÷ 156.0 MiB), beside the 92.7–94.8× and 118.6–121.3× the arena rows give. Quote the peak-basis pair for a memory claim and the arena row for a store-shape claim: the difference is 114.4 MiB and 88.2 MiB of process overhead (peak − arenas, MiB − MiB) the arenas do not count.

| basis against the bar a ten-times goal needs | value | operands | source |
|---|---|---|---|
| the bar itself | 831.9–851.0 MiB = 872.3–892.3 MB | a tenth of 8,318.6–8,509.6 MiB, then the MiB figure times 1.048576 | claim-ledger PG-2; `experiments/1m-baseline` |
| the worst measured store row against the 150.0 MB target | 94.93 MB, 55.07 MB of headroom | 150.0 MB − 94.93 MB = 55.07 MB, and 94.93 MB ÷ 150.0 MB = 63.3% (MB both sides) | `harness/tests/fixtures/claims/real-source.json` `verdict.fits.tier` |
| that row against the bar | share 10.6–10.9%, clearance 9.19–9.40× | 94.93 MB ÷ 872.3 MB and 94.93 MB ÷ 892.3 MB, then both reciprocals (MB both sides) | this row |
| the target against the bar | 5.82–5.95× stricter | 872.3–892.3 MB ÷ 150.0 MB (MB both sides) | this row |
<!-- /store-peak:process -->

## What real source measures (U6)

`scripts/real_source.py` in CI ingests the generated tiers, the bench crates and five cached crates,
pins every registry point to the version `bench/app/Cargo.lock` resolves, and writes one JSON object
and one Markdown table per run. Per-unit costs reproduce exactly; the unit *counts* are what real
source moves.

The rows partition the store's reservation. Every arena and the interner table that indexes it sits
in exactly one row, `reserved_bytes` is their sum, and the total at 1M lines is that sum plus the
metadata term once — so no arena can fall out of the arithmetic and a row that is added to the table
is added to the total:

| row | what it holds |
|---|---|
| files | the file table |
| body arenas | body headers, statements, locals and scopes |
| HIR, scaled | one row per counted node with a path root folded into its expression: capacity x (nodes - paths) / nodes, a model |
| HIR, path per row | the same nodes with every path root keeping its own row: measured, and an upper bound |
| types | the type arena, arg slices, arg elems and both their interners |
| predicates | trait and outlives predicates and their interner |
| def index | defs, signatures, impl headers and their interners |
| strings | the UTF-8 buffer and its interner |

The budget is two results and each names its base. `ok_real` is the real-crate fit at 1M lines on
every HIR shape and metadata basis, and the required `memory` job enforces it. `ok_tier` is the same
rows on the tier ladder's denser shape, enforced by a **step inside that same job** that regrades
the artifact it has just written, not by a job of its own — the step is
[`.github/workflows/busty.yml:145`](../.github/workflows/busty.yml), whose comment opens "A step, not
a job, and the reason is a platform limit" — on the artifact `memory` uploaded. A private repository
on this plan has no required-check list, so only `memory` can block a merge and a separate tier job
would be advisory. One boolean cannot carry both: the required job must not go red for a shape the
real-source fit passes, and the tier overage must not hide inside a passing job.

The tier's rung is that reading: a generated `1m` crate of 8,570 files and exactly 1,000,000 lines,
`25,541,619` bytes, `sha256 492be856…` over its sources in path order, counted and filled by
`flat_ingest` — an ingest of a crate at the size the row claims, not a fit carried past the last
measured point.

Every number below is rendered from the run's own artifacts by `scripts/real_source.py --claims`, and
`scripts/check_claims.py` re-derives all of it twice — from the real-crate ingest
(`memory/real/real-source.json`) and from the tier regrade the tier gate reads
(`memory/tier/real-source.json`) — failing the job on a character of drift in either, so no sentence
here can outlive the bytes it came from and a tier row cannot move without the job going red.
`harness/tests/test_claims.py` pins that: it moves one tier row, one published number and one artifact
out from under the check and asserts all three fail.

<!-- real-source:claims (rendered from real-source.json by scripts/real_source.py; re-derived and compared by scripts/check_claims.py) -->
`MB` is 10^6 bytes, the unit BUST-11's 63.2 MB `libcore.rmeta` is in. The metadata row has two bases, and every run prints both because the basis alone can flip the verdict at the tier shape: the model's 48 B index row over a 1–3 KB on-disk item gives 0.99–2.96 MB, and the measured on-disk 904 B/item gives 3.36 MB, 5.3% of libcore's 63.2 MB.

| fit | reading | HIR | metadata basis | metadata MB | total MB at 1M lines | vs the 150 MB budget |
|---|---|---|---|---:|---:|---:|
| real crates (8 points) | extrapolated 15.1x from the largest rung (66,034 lines) | scaled | model | 2.96 | 37.15 | under by 112.85 |
| real crates (8 points) | extrapolated 15.1x from the largest rung (66,034 lines) | scaled | measured | 3.36 | 37.54 | under by 112.46 |
| real crates (8 points) | extrapolated 15.1x from the largest rung (66,034 lines) | unscaled | model | 2.96 | 45.14 | under by 104.86 |
| real crates (8 points) | extrapolated 15.1x from the largest rung (66,034 lines) | unscaled | measured | 3.36 | 45.54 | under by 104.46 |
| tier ladder (4 points) | **measured** at 1,000,000 lines | scaled | model | 2.96 | 74.01 | under by 75.99 |
| tier ladder (4 points) | **measured** at 1,000,000 lines | scaled | measured | 3.36 | 74.40 | under by 75.60 |
| tier ladder (4 points) | **measured** at 1,000,000 lines | unscaled | model | 2.96 | 94.54 | under by 55.46 |
| tier ladder (4 points) | **measured** at 1,000,000 lines | unscaled | measured | 3.36 | 94.93 | under by 55.07 |

| gate | enforced by | reading | result |
|---|---|---|---|
| real | the required `memory` job | extrapolated | ok |
| tier | the tier step in the `memory` job | measured | ok |

The real-crate rows at 1M lines, scaled HIR: 0.01 + 3.41 + 21.29 + 2.99 + 0.13 + 4.94 + 1.41 = 34.18, + 2.96 metadata = **37.15 MB**, and the scaled HIR arena drives 57% of it.
The tier's seven rows at 1,000,000 lines are measured, scaled HIR, and sum to 71.06 before metadata: 0.07 + 9.13 + 39.14 + 3.41 + 0.00 + 14.00 + 5.31.

The tier's scaled HIR row is a pair at 1M lines, not a number: **39.14 MB committed** (capacity) against **39.14 MB live** measured at that rung. Its slack is 0.0% at 10k, 0.0% at 100k, 0.0% at 500k, 0.0% at 1m against a 10% ceiling, met at every ladder point.

The real-crate fit's backtest holds out its largest rung (regex-automata-0.4.19 at 66,034 lines), fits the 7 below it, and predicts that rung's total at 5.71 MB against 4.71 MB measured (+21.05% through the origin; +21.03% with an intercept, which reads 5.70 MB). The HIR row's committed residual is +104.44% there.

The tier fit's backtest holds out its largest rung (1m at 1,000,000 lines), fits the 3 below it, and predicts that rung's total at 74.05 MB against 74.01 MB measured (+0.06% through the origin; +0.03% with an intercept, which reads 74.03 MB). The HIR row's committed residual is +0.05% there.

**The verdict is split by density and both halves are load-bearing.** On real source (extrapolated 15.1x from a largest rung of 66,034 lines) the six components land at 37.15 MB on the model basis and 37.54 MB on the measured basis, under by 112.46 on the worst of those bases. On the tier ladder's denser shape (measured at 1,000,000 lines) the same rows reach 74.01 MB on the model basis and 74.40 MB on the measured basis, and with a path row per node 94.93 MB on the measured basis, under the 150 MB budget by 55.07: both densities clear it, the real-crate figure under the required `memory` job and the tier figure under the same job, and the tier shape is a measured number executing the gate it was written for.

- **Bodies**: 64.5–123.9 B/body on real crates (median 92.0 over 8 points; pooled fit 104.6) against 87.2–87.3 on the tier ladder (median 87.3; pooled fit 87.3). The median body holds 2.4 statements on real crates and 2.0 on the tier. Bodies per MLOC: 15,913–84,848 on real crates (median 49,937; pooled fit 32,615) against 102,600–104,534 on tiers (median 104,453; pooled fit 104,546), where the budget model assumed 200,000. A range and a median are over the points, one per crate; a pooled fit is a least-squares slope over them and is the only estimator that multiplies to a B/line row, so the two are quoted side by side and neither replaces the other.
- **HIR**: 12.0–12.0 B/node with a path per row on real crates (median 12.0), against 12.0–12.0 on tiers (median 12.0). Nodes per line: 1.27–3.43 on real crates (median 2.56) against 4.87–4.97 on the tier (median 4.97), and paths are 0.344–0.344 of the tier's counted nodes against 0.122–0.382 on real crates. The scaled row is the unscaled capacity times (nodes - paths) / nodes and nothing else: a model, never a measured byte count. It changes how many nodes the row holds and not what a node costs, so the per-node figure above is the same on either shape and the whole movement is the path share.
- **Types**: 12,204–123,339 declared types per MLOC on real crates (median 72,108; pooled fit 33,171) at 76.5–92.9 B per declared type (median 89.2; pooled fit 90.1). The pooled pair multiplies to 2.99 MB at 1M lines, under the 96 MB the budget model assumed for its 3M monomorphised types, because the count is tens of thousands of declared types per MLOC and not millions of instantiations. The median pair is not that pair: the pooled fit weights by lines and the median is one crate one vote, so the longest crates, which sit near the bottom of the range, pull the fit below the median.
- **Attribution**: every raw `fn` and `let` keyword is claimed by exactly one region — an item, a body statement, a skipped macro or attribute, a comment, a string or char literal, or an `fn(..)` pointer type in code — and whatever no region claims is its own row rather than a smaller share. On this run the unclaimed rows read 0 on all 8 points, so the share rows are exact and not bounded, and the reconcile fails the run the moment a keyword lands outside every region.
<!-- /real-source:claims -->

## Layout

| module | what it holds |
|---|---|
| `arena` | `Vec`-backed typed arena, 32-bit ids, capacity and cumulative-byte accounting |
| `interner` | structural key → id tables; idempotent under re-intern; hash-indexed arg slices |
| `span` | `(file: u16, lo: u32, width: u16)` spans and the file table |
| `types` | `TyData`, interned `GenericArgs` slices, predicates |
| `defs` | defs, signatures, impl/coherence headers |
| `hir` | HIR nodes |
| `mir` | body headers and flat statement, local and scope tables |
| `store` | the `Store`: all arenas, marks, truncation, byte counters, cross-store equality |
| `bytes` | plain `ArenaStats` / `InternerStats` / `StoreBytes` structs |
| `ingest` | the walk, the counter sink that fills the store, and `Rows` — the observer a streaming caller implements to take each file's rows as they are lowered (`stream_with_store_shape`, no audit kept) |
| `scripts/real_source.py` | measures the points and renders this README's real-source section |
| `scripts/check_claims.py` | re-derives every published number from the artifact, fails on drift |

### Arenas and ids

Every entity is a row in a typed arena and is addressed by a 32-bit id (`TyId`, `ArgsId`, `PredId`,
`ImplId`, `DefId`, `SigId`, `HirId`, `BodyId`, `StmtId`, `LocalId`, `ScopeId`, `FileId`, `StringId`).

Inside one store, equality is the id: two independently built `Vec<u32>` intern to the same `TyId`, so
`a == b` is the whole check. Across stores, ids are local; equality is structural. `Store::ty_eq_cross`
walks both stores and matches definitions by path hash, and every type row carries the structural hash
computed at intern time, so the cheap comparison is a `u64` and the deep one exists for the cases a
hash collision would matter.

### Spans

`Span { file, lo, width }` — 8 bytes (`u16`, `u32`, `u16`, as `size_of::<Span>()` reports in `tests/bytes.rs`). A node carries its width and never an absolute position, so an
identical subtree keeps its span when it moves between files or is deduplicated. Files are a separate
table (`FileId` → name, size), and `Span::join` refuses to span two files.

### Truncation

`Store::mark()` records every arena length and every interner's live count; `Store::truncate(mark)`
removes the keys added since then, cuts each arena to the mark, and calls `shrink_to_fit` on the arenas
and on every interner table and its side vectors, so the capacity comes back rather than just the
length. Marks nest: truncating an outer mark drops the inner
ones. The capacity and RSS tests in `tests/truncate.rs` check that memory actually returns — the RSS
test allocates a 64 MB statement table and asserts the process RSS falls after the rollback.

### Byte counters

`Store::bytes()` returns a `StoreBytes`: one `ArenaStats { entries, len_bytes, capacity_bytes,
ever_allocated_bytes }` per arena, plus an `InternerBytes` estimate per hash table. `capacity_bytes` is
**reserved** capacity, not resident memory: it is what the arena's backing allocation holds, at or
above `len_bytes`, and `reserved_bytes` sums it with the interner estimates rather than calling the
total resident. `len_bytes` is the payload the store actually holds. `ever_allocated_bytes` is
cumulative and never decreases, so it answers "what would this table hand out across a whole
compilation" after every phase has rolled back. Interner numbers are
a lower bound: they count reserved key/value slots and the interner's own side vectors, and omit
hashbrown's control bytes and allocator headers. Strings are stored once in the UTF-8 buffer and
indexed by content hash, so a string is not duplicated in a boxed key; its buffer bytes are the
`strings` arena and its offsets, chain and hash log are in the `strings` interner row.

## Measured bytes per entry

From `tests/bytes.rs` (`cargo test --test bytes -- --nocapture`). These are `size_of` values from the
unit test, not estimates:

| structure | bytes |
|---|---:|
| `TyData` (one interned type) | 24 |
| `ArgSlice` (one interned generic-args slice) | 8 |
| `TyId` (one argument element) | 4 |
| `PredData` | 24 |
| `ImplData` (coherence header) | 32 |
| `DefData` | 32 |
| `Signature` | 16 |
| `HirData` (span inline: lo 4, file 2, width 2, then a packed word: kind 3 bits, def 29; 12 aligned) | 12 |
| `Span` (lo 4, file 2, width 2) | 8 |
| `BodyData` (MIR body header, span inline) | 36 |
| `Stmt` | 12 |
| `LocalDecl` | 12 |
| `SourceScope` | 8 |
| `SourceFile` | 8 |

The synthetic at-scale test (`scale_arenas_at_one_million_lines`, ignored by default) builds 1M types,
1M HIR nodes and 200k bodies with 8 statements, 4 locals and 2 scopes each. On this host:

| row | measured |
|---|---|
| body arenas (bodies + statements + locals + scopes) | **49.0 MB over 200k bodies = 257 B/body** |
| HIR arena | **12.0 MB over 1M nodes = 12.6 B/node** (12 B of row, the rest is this raw test's capacity slack: it pushes into a growing vector, while the ingest reserves its count and reads 12.0 B/node) |
| type arena + its interner table (secondary) | 52.0 MB over 1M types = **54.5 B/type** (24 B slot) |

The type figure is the one to read against the corrected report: a 24-byte slot plus an interner slot
of roughly 18 bytes at scale is ~42 B/type asymptotically, ~54 B/type with capacity slack at 1M on
this synthetic shape. The U6 rows above are a different count: the real-source type row is the whole
arena — slots, arg slices, arg elems and both interners — divided by the declared types the counter
found (89.2 B/type at the median, 90.1 pooled), not by the monomorphised layouts this test builds.
The count is 33,171 declared types per MLOC pooled, so the row is 2.99 MB at 1M lines, not the
~194 MB the old model assumed. The body numbers are what remain unmetered by any `-Z` flag.

## Real-source ingest (U6)

`src/lexer.rs`, `src/count.rs` and `src/ingest.rs` point the counters at real source:

```bash
cargo run --release --bin flat_ingest -- ../../bench/mid --text
cargo run --release --bin flat_ingest -- ../../bench/fixture/10k
```

`flat_ingest <root>` walks `**/*.rs`, lexes each file, counts structure, and fills
the store: defs and signatures per item, impl headers, one `HirData` node per counted
node with its real span, declared types into the type arena, and one `BodyData` per
function body with its statement, local and scope tables. It prints one JSON object with
the per-arena bytes, the bytes per line, the bytes per body, and the body count per MLOC.

The HIR arena is sized before it is filled: the ingest counts the tree's nodes with a
sink that pushes nothing, reserves exactly that many rows, and then fills them, so
`hir_capacity_bytes` equals `hir_len_bytes` at every tree. A doubling vector had been
reporting the next power of two past the count instead — a quarter of the row slack at
10k lines and two fifths at 500k — which is an allocation policy reading, not an
architecture one. It costs
a second pass over the source, and wall time here is recorded and never gated.

The counting layer is a lexer plus a one-token structural state machine, **not a parser**.
Its rules, pinned in `tests/count.rs`, are:

- items are keyword-driven at a position where an item can start, through modifiers
  (`pub(crate)`, `unsafe`, `async`, `const fn`, `extern "C"`) so each is still one item;
- blocks are function bodies and block expressions, not item bodies, struct literals or
  `use` groups;
- statements are `;`-terminated units inside a body plus one per `match` arm — a nested
  item's `;` is the item's, and a body's tail expression is not a statement;
- locals are `let` bindings, patterns are `let`/arms/parameters, type nodes are
  identifiers in a type position (`:` or `->` to the next terminator);
- expressions come from an operand/operator state machine: a primary operand where an
  operand is due, plus each operator that combines operands.

What it **cannot** see, and says so in every JSON object's `unseen` rows and in
`unseen_token_share`: macro bodies and macro invocation arguments are balanced and skipped;
`cfg` is not evaluated; nothing is instantiated, so no monomorphised type set; no type
inference; no trait selection. A signature's type elements and a body's statement kinds are
model placeholders — the row's byte cost is real, its semantic content is not.

`scripts/real_source.py` drives it over the generated tiers, the bench crates and real
crates out of the local cargo registry cache, and writes `summary.md` with the slope and the
month-3 verdict (bodies + HIR + type arena + a lazy decoded-metadata index at 1M lines
against the ~150 MB budget). That run needs 100k+ lines, so it happens in CI, in the
`memory` job.

## Round trip (what the store keeps)

`flat_roundtrip <root>...` ingests a tree, renders every row of the store with its
ids resolved (`render::store_canonical`), encodes the store to bytes
(`codec::encode`), decodes it, renders again, and diffs all three against the
ingest's own audit log — every row it meant to write, with the span width it read
before the packed `u16` clamps it.

```bash
cargo run --release --bin flat_roundtrip -- ../../bench/mid --text
cargo run --release --bin flat_roundtrip -- ../../bench/mid --render /tmp/render
```

The numbers it prints are the proof, not a summary of it: `store_diff_lines` and
`source_diff_lines` are line counts between two 100,000-line texts and both are
zero on every crate in the pipeline. The bounded encodings are exercised by real
inputs rather than asserted: `span_width_clamped` counts nodes whose width the
`u16` could not hold (a 70,000-byte literal reports 1, with the tail's byte count),
a tree of 65,536 files is refused by name, 65,535 ingest, and `utf8_boundary_failures`
counts clamped spans whose cut lands inside a character.

Two fields are read and not stored, and the diff is where that shows: a
definition's module path (the `def` row keeps a hash and a leaf name, not the
module string) and the counter's per-body expression column (no arena holds it;
a body's expressions are HIR nodes owned by its definition). An item's extent is
not a loss: the `Item` HIR row carries the item's own span and the check reports
`item_span_mismatches` when the two disagree. A third limit is the model, not the
store: the ingest writes placeholder statement kinds and local types, so the
round trip proves those rows survive unchanged and says nothing about whether
they hold the MIR rustc would build — that is the `unseen` list `flat_ingest`
prints. `scripts/roundtrip.py` runs the same check over every crate the memory
pipeline measures and gates on it.

## Running

```bash
cargo test                                  # 87 tests, ~2 s (counted at this head)
cargo test --test bytes -- --ignored --nocapture   # the 1M scale measurement, ~4 s
cargo clippy --all-targets -- -D warnings
```

## What this is not

- No real-crate ingestion: `tests/` builds synthetic stores at the measured shape, not mid or app.
- No metadata arena yet: decoded dependency metadata is the other half of the constraint and is not
  modelled here.
- Interner byte numbers are a lower bound: they omit hashbrown's control bytes and allocator headers.
- Memory outside the store — LLVM, query caches, the process floor — is out of scope; the truncation
  RSS test is the only allocator-level observation, and it measures the store's own tables only.
