# flat-store

A standalone prototype of the first crate of the memory-thin compiler: typed arenas addressed by
32-bit ids, one structural interner per table, width-carrying spans, mark-based phase truncation, and
per-arena byte counters.

This is **U5** of `plans/rustc-memory-speed-plan.md`. It is a prototype, not the compiler: it does not
parse Rust, ingest a real crate, or hold metadata. Its purpose is the number the programme is gated
on — **the byte counters here are what the global-index budget is checked against**, with no allocator
profiler, on any host, in about two seconds.

Stable Rust, `std` only, no dependencies. There is no path dependency on `harness/` and no dependency
on rustc.

## What the measurement says now

The programme's original ~194 MB index model has been measured and overturned. `reports/i1-type-index.md`
(BUST-11) counted real layouts with `-Zprint-type-sizes` on six crates and 176,855 lines: distinct
monomorphised types run ~22 per 1,000 lines, so the global type index is **~15–29 MB at 1M lines**,
5–10× under the ~150 MB budget. The type index is no longer what stands between Rust at 1M lines and
the 10× budget.

That does not make 10× reachable on its own. The constraint moves to the arenas no `-Z` flag
reports — **HIR/MIR bodies and decoded metadata**. This crate exists to measure those: the at-scale
test below reports body and HIR arena bytes as its headline and the type arena as a secondary row.

## What real source measures (U6)

`scripts/real_source.py` in CI ingests the generated tiers, the bench crates and five cached
crates. Per-unit costs reproduce exactly; the unit *counts* are what real source moves.

| slope | real crates (7 points) | tier ladder (3 points) | at 1M lines, real | at 1M, tier |
|---|---:|---:|---:|---:|
| body arenas | 4.40 B/line | 11.81 B/line | 4.4 MB | 11.8 MB |
| HIR, path folded into its expression | 48.77 B/line | 113.53 B/line | 48.8 MB | 113.5 MB |
| HIR, path per row | 61.27 B/line | 173.07 B/line | 71.77 MB total | 192.90 MB total (over) |
| type arena | 1.50 B/line | 3.42 B/line | 1.5 MB | 3.4 MB |
| lazy decoded-metadata index | 4.59 MB fixed | 4.59 MB fixed | 4.6 MB | 4.6 MB |
| **total against the 150 MB budget** (MB = 10^6 B, +4.59 MB metadata) | | | **59.26 MB (39.5%)** | **133.35 MB (88.9%)** |

- **Bodies**: 79–220 B/body on real crates (median 108) against the synthetic 288; the model
  assumed 8 statements per body, real source has 2.0. Bodies per MLOC: 15,913–84,848 on real
  crates (median 47,572), 102,600–104,534 on tiers, against the 200,000 the budget model assumed.
- **HIR**: 14.7–28.2 B/node folded (median 20.9) reproduces the 21.0 B/node fit exactly; what
  moves is 1.31–3.44 nodes per line on real crates (median 2.36) against 4.9 on the tier.
- **Metadata**: on-disk `.rmeta` is 350–1,227 B/item measured (mean 661); at 48 B per index row a
  per-item lazy decode holds 7.3% resident, so libcore's 63.2 MB decays to 4.59 MB (model).

## Layout

| module | what it holds |
|---|---|
| `arena` | `Vec`-backed typed arena, 32-bit ids, capacity and cumulative-byte accounting |
| `interner` | structural key → id tables; idempotent under re-intern; hash-indexed arg slices |
| `span` | `(file: u32, lo: u32, width: u32)` spans and the file table |
| `types` | `TyData`, interned `GenericArgs` slices, predicates |
| `defs` | defs, signatures, impl/coherence headers |
| `hir` | HIR nodes |
| `mir` | body headers and flat statement, local and scope tables |
| `store` | the `Store`: all arenas, marks, truncation, byte counters, cross-store equality |
| `bytes` | plain `ArenaStats` / `InternerStats` / `StoreBytes` structs |

### Arenas and ids

Every entity is a row in a typed arena and is addressed by a 32-bit id (`TyId`, `ArgsId`, `PredId`,
`ImplId`, `DefId`, `SigId`, `HirId`, `BodyId`, `StmtId`, `LocalId`, `ScopeId`, `FileId`, `StringId`).

Inside one store, equality is the id: two independently built `Vec<u32>` intern to the same `TyId`, so
`a == b` is the whole check. Across stores, ids are local; equality is structural. `Store::ty_eq_cross`
walks both stores and matches definitions by path hash, and every type row carries the structural hash
computed at intern time, so the cheap comparison is a `u64` and the deep one exists for the cases a
hash collision would matter.

### Spans

`Span { file, lo, width }` — 12 bytes. A node carries its width and never an absolute position, so an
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
resident memory; `ever_allocated_bytes` is cumulative and never decreases, so it answers "what would
this table hand out across a whole compilation" after every phase has rolled back. Interner numbers are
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
| `HirData` (span inline) | 20 |
| `Span` | 12 |
| `BodyData` (MIR body header) | 28 |
| `Stmt` | 16 |
| `LocalDecl` | 12 |
| `SourceScope` | 8 |
| `SourceFile` | 8 |

The synthetic at-scale test (`scale_arenas_at_one_million_lines`, ignored by default) builds 1M types,
1M HIR nodes and 200k bodies with 8 statements, 4 locals and 2 scopes each. On this host:

| row | measured |
|---|---|
| body arenas (bodies + statements + locals + scopes) | **55.0 MB over 200k bodies = 288 B/body** |
| HIR arena | **20.0 MB over 1M nodes = 21.0 B/node** |
| type arena + its interner table (secondary) | 52.0 MB over 1M types = **54.5 B/type** (24 B slot) |

The type figure is the one to read against the corrected report: a 24-byte slot plus an interner slot
of roughly 18 bytes at scale is ~42 B/type asymptotically, ~54 B/type with capacity slack at 1M. At the
measured ~22 types per kLOC that is a few tens of MB at 1M lines, not the ~194 MB the old model
assumed. The body numbers are what remain unmetered by any `-Z` flag.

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

## Running

```bash
cargo test                                  # 55 tests, ~2 s
cargo test --test bytes -- --ignored --nocapture   # the 1M scale measurement, ~4 s
cargo clippy --all-targets -- -D warnings
```

## What this is not

- No real-crate ingestion: `tests/` builds synthetic stores at the measured shape, not mid or app.
- No metadata arena yet: decoded dependency metadata is the other half of the constraint and is not
  modelled here.
- Interner byte numbers are lower bounds (no hashbrown control bytes or allocator headers).
- Memory outside the store — LLVM, query caches, the process floor — is out of scope; the truncation
  RSS test is the only allocator-level observation, and it measures the store's own tables only.
