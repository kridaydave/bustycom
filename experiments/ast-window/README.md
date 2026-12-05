# ast-window — what the expanded AST window is made of

`experiments/frontend-1m` measured the 1M-line front end as a ledger and left one
window uncut: the block between the end of `parse_crate` and the end of
`macro_expand_crate`, of which `-Zinput-stats` names only the node structs. The
map's class table called the rest "slice backing, idents, spans" without
measuring any of them. This directory measures it, one dimension at a time, on
the crate the repository's own generator writes, and the map's residual row now
renders its label from this artifact rather than from that first guess.

The answer was not the one that label suggested. The window is a tree of
individually allocated nodes: identifier text and the symbol interner are a
rounding error, the source text is small, and what is left is the node tree's own
container and allocator backing. That backing is what a streaming rewrite drops
when it stops building the crate's AST at once. The numbers, their labels and
their one-sentence design consequences are in the block below.

## The cells

Every cell is the same crate shape at the same rung — same modules, same items,
same statements — with one knob moved. `scripts/gen_cell.py` renders them and
records a digest over the sorted (path, text) pairs, so a cell's bytes are its
identity and `scripts/verify_fixtures.py` refuses to measure a cell whose digest
moved.

| cell | knob | what it isolates |
|---|---|---|
| `base` | none | the fixture's own name scheme, one marker type and one probe per item |
| `pad` | comments worth the base cell's own source bytes | source text, and nothing else: comments reach no node and intern nothing |
| `pad-8` | the same, eight times over | source text above this host's spread; `pad` is the amplitude at which the lever is invisible |
| `names-long` | 30-character names, same count | name length at a fixed distinct count |
| `names-repeat` | one type and one function per module, eight block-scoped bodies | distinct names, with the item count held |
| `names-locals` | a unique name for each of the item's six locals | distinct names, with nodes and statements identical |
| `names-locals-long` | the same, 45 characters instead of 2-5 | bytes of distinct text at a fixed distinct count |
| `attrs-1`, `attrs-2`, `attrs-dense`, `attrs-dense-2` | 1, 2, 4, 8 extra attributes per item | attribute storage beyond the attribute node's own `size_of` |
| `macro-1`, `macro-3` | an identity `macro_rules!` at depth 1 and 3, five sites per item | expansion depth |
| `macro-1-one`, `macro-3-one` | the same at one site per item | whether the cost is per expansion or per module |
| `nest-deep`, `nest-balanced` | 127 `^` operators nested on the right (depth 127) or balanced (depth 7) | shape at an identical node multiset |
| `malloc-trim`, `malloc-mmap`, `malloc-top` | the `base` cell under three glibc malloc policies | freed-but-unreturned memory, against live storage |

## The rungs, and what each one carries

| rung | host | cells | repeats |
|---|---|---|---|
| 100,000 | `poopmachine` (this machine, 4 threads) | all 20: every cell above, including the three allocator controls, the 8x pad and the two one-site macro cells | the whole grid a second time (`rep/`), so every lever has a spread |
| 250,000 | the free Colab CPU runtime, recorded in the artifact | 12: the base, modulators and both nested-expression cells; the one-site macro cells and the 1x/2x attribute cells are 100k-only | one run |
| 500,000 | the free Colab CPU runtime, recorded in the artifact | 12: the same set as 250k | one run |

A lever is only read on a rung that has its two cells, and the levers table below
names the rung for every row. The 100k rung is the only one with a repeat, so it
is the only one where a movement can be called `at noise`.

## The instruments

| instrument | what it reads |
|---|---|
| `-Ztime-passes -Ztime-passes-format=json` | a boundary RSS at the end of every named pass, so the window is one difference of two measured boundaries |
| `-Zinput-stats` | every expanded-AST node class as `count x size_of`, in the running compiler |
| `wait4` `ru_maxrss` + a 20 ms `VmRSS` sampler | the process peak and its curve |
| one cell per knob that adds bytes nothing else touches | a lever's cost, by construction |

The first hypothesis was that the window's non-node bytes were freed-but-unreturned
memory: the parser allocates and frees a great deal per module. Three arms of the
same crate under `MALLOC_TRIM_THRESHOLD_`, `MALLOC_TOP_PAD_`, `MALLOC_MMAP_THRESHOLD_`
and `MALLOC_ARENA_MAX` answer that in the block below: the residual is live
storage, so a rewrite has to remove it by not building it.

The second hypothesis was that the node row undercounts because a node's children
live in `Vec`s and `Box`es that `size_of` does not see. That is what the per-node
backing row measures, and the rungs give its slope. The fit is checked against the
1M window, which is not one of its own points.

<!-- ast-window:claims (rendered from split.json by scripts/split.py) -->
Of the **1,424.2 MB** window, **381.1 MB** is AST node structs (and **58.1 MB** of that is the span field inside them), **107.5-253.2 MB** is attribute token streams, **25.8 MB** is source text resident because it was read, **7.2 MB** is the interned name text, and **756.9-902.6 MB** — 53.1-63.4% of the window — is the container and allocator backing of the node tree itself. Each identity macro expansion costs **1,724.0 B** on top and each extra nesting level of it another **1,461.8 B** (the 1M fixture expands no macros, so that term is zero here). Re-shaping an expression tree at an identical node count moves the window by at most **5.5 MB**, so shape is not a lever.

The 1,000,000-line window is **1,424.2 MB** of resident memory between the end of `parse_crate` and the end of `macro_expand_crate`, on the fixture the front-end map measures (`experiments/frontend-1m/arms-1000000.json`). This table splits it, and every row says what its own number rests on.

| component | MB | of 1,424.2 MB | basis | label | what a rewrite does |
|---|---:|---:|---|---|---|
| AST node structs | 381.1 | 26.8% | -Zinput-stats on the 1M arm: 7,617,705 nodes x size_of | measured | streamed: a lowering pass that consumes one item at a time never holds the crate's node tree, and the node tree is the only part of this window rustc needs whole. |
|   of which the span field inside each node | 58.1 | 4.1% | 7,617,705 nodes x 8 B (`Span` is two `u32`s in 1.96.1) | measured count x upstream size | shrinks: spans are already 8 B; a narrower encoding saves bytes per node, not the tree. |
| container and allocator backing for those nodes | 756.9-902.6 | 53.1-63.4% | the window less the node, source, name and attribute rows (a range, because the attribute row is one) | difference | streamed: it is the tree's own per-node allocation, so it leaves with the tree; nothing else in the compiler reads it. |
| source text resident in the window | 25.8 | 1.8% | 24.36 MB of source x 1.06 B per byte (pad-8, 100,000 lines) | extrapolated: slope measured, size measured | re-read: a streaming parse mmaps the file per module and drops it after expanding it; nothing downstream needs the text. |
| interned identifier and attribute text | 7.2 | 0.5% | 100,032 distinct names x 75.23 B per name (names-locals, 100,000 lines) | extrapolated: slope measured, census derived | keep, and shrink: the text is interned once and every node holds a symbol id, so this is the one part of the AST a rewrite should keep. |
| attribute token streams | 107.5-253.2 | 7.5-17.8% | 264,448 attribute nodes x 426.08-1003.8 B per attribute (`base -> attrs-2` at 100,000 and `attrs-dense -> attrs-dense-2` at 250,000) | extrapolated: slopes measured at two rungs, as a range | re-read: an attribute's tokens are only needed while it is expanded or lowered, so a rewrite that lowers item by item re-lexes them. |

The 1M total and the node row are measured on the fixture in `experiments/frontend-1m/arms-1000000.json`; the span row is a count times a compiler constant and the backing row is the difference, while the source, name and attribute rows are extrapolations from slopes this directory measured, each basis naming the rung that measured it (source and names from the 100k rung, the only one with those cells; the attribute range spans rungs). The held-out error of the residual model against this same window is **1.3%** of the non-node residual (1,029.4 MB predicted, 1,043.1 MB measured). Nodes, source, names and attributes are together **521.5-667.2 MB, 36.6-46.9% of the window**, and the node-backing row is what closes the rest — 756.9-902.6 MB.

### The levers

Every lever is a difference between two cells that differ in one knob, divided by that knob's own count on the same row. MB are the window's MiB (kB/1024). `at noise` means the movement is no larger than what two runs of the same cell move, so the row is a bound rather than a cost.

| lever | rung | movement | denominator | reading | status |
|---|---|---:|---:|---:|---|
| attribute_heaviest (attrs-dense -> attrs-dense-2) | 100,000 | 8.6 MB | 11,104 attribute nodes | 812.1 B per attribute node | measured |
| attribute_heaviest (attrs-dense -> attrs-dense-2) | 250,000 | 26.6 MB | 27,776 attribute nodes | 1,003.8 B per attribute node | measured (one run on this host) |
| attribute_heaviest (attrs-dense -> attrs-dense-2) | 500,000 | 46.9 MB | 55,552 attribute nodes | 885.8 B per attribute node | measured (one run on this host) |
| attribute_heavy (base -> attrs-dense) | 100,000 | 9.8 MB | 19,432 attribute nodes | 531.0 B per attribute node | measured |
| attribute_heavy (base -> attrs-dense) | 250,000 | 23.9 MB | 48,608 attribute nodes | 514.9 B per attribute node | measured (one run on this host) |
| attribute_heavy (base -> attrs-dense) | 500,000 | 47.6 MB | 97,216 attribute nodes | 513.2 B per attribute node | measured (one run on this host) |
| attribute_light (base -> attrs-1) | 100,000 | 4.8 MB | 11,104 attribute nodes | 458.0 B per attribute node | measured |
| attribute_two (base -> attrs-2) | 100,000 | 5.6 MB | 13,880 attribute nodes | 426.1 B per attribute node | measured |
| distinct_name (base -> names-locals) | 100,000 | 1.2 MB | 16,307 distinct names | 75.2 B per distinct identifier | measured |
| distinct_name (base -> names-locals) | 250,000 | 4.0 MB | 40,794 distinct names | 104.1 B per distinct identifier | measured (one run on this host) |
| distinct_name (base -> names-locals) | 500,000 | 7.3 MB | 81,590 distinct names | 94.2 B per distinct identifier | measured (one run on this host) |
| macro_per_expansion (base -> macro-1) | 100,000 | 22.8 MB | 13,880 expansions | 1,724.0 B per identity macro expansion at depth 1 | measured |
| macro_per_expansion (base -> macro-1) | 250,000 | 43.3 MB | 34,720 expansions | 1,308.0 B per identity macro expansion at depth 1 | measured (one run on this host) |
| macro_per_expansion (base -> macro-1) | 500,000 | 94.2 MB | 69,440 expansions | 1,423.2 B per identity macro expansion at depth 1 | measured (one run on this host) |
| macro_per_level (macro-1-one -> macro-3-one) | 100,000 | 7.7 MB | 5,552 expansions | 1,461.8 B per expansion per extra expansion level | measured |
| macro_per_level_wide (macro-1 -> macro-3) | 100,000 | 22.5 MB | 27,760 expansions | 849.1 B per expansion per extra expansion level | measured |
| macro_per_level_wide (macro-1 -> macro-3) | 250,000 | 78.1 MB | 69,440 expansions | 1,180.0 B per expansion per extra expansion level | measured (one run on this host) |
| macro_per_level_wide (macro-1 -> macro-3) | 500,000 | 167.4 MB | 138,880 expansions | 1,263.6 B per expansion per extra expansion level | measured (one run on this host) |
| name_text (names-locals -> names-locals-long) | 100,000 | 4.0 MB | 674,178 distinct-text bytes | 6.2 B per byte of distinct identifier text | measured |
| name_text (names-locals -> names-locals-long) | 250,000 | 9.0 MB | 1,676,582 distinct-text bytes | 5.7 B per byte of distinct identifier text | measured (one run on this host) |
| name_text (names-locals -> names-locals-long) | 500,000 | 16.2 MB | 3,324,022 distinct-text bytes | 5.1 B per byte of distinct identifier text | measured (one run on this host) |
| nesting_shape (nest-balanced -> nest-deep) | 100,000 | 0.7 MB | 2,093,936 nodes | 0.4 B per node of shape effect between a depth-7 and a depth-127 tree | at_noise |
| nesting_shape (nest-balanced -> nest-deep) | 250,000 | 0.6 MB | 5,237,291 nodes | 0.1 B per node of shape effect between a depth-7 and a depth-127 tree | measured (one run on this host) |
| nesting_shape (nest-balanced -> nest-deep) | 500,000 | 5.5 MB | 10,474,183 nodes | 0.6 B per node of shape effect between a depth-7 and a depth-127 tree | measured (one run on this host) |
| source_text (base -> pad-8) | 100,000 | 18.7 MB | 18,412,214 source bytes | 1.1 B per byte of source text | measured |
| source_text_small (base -> pad) | 100,000 | -0.6 MB | 2,301,507 source bytes | -0.3 B per byte of source text | at_noise |
| source_text_small (base -> pad) | 250,000 | 1.2 MB | 5,769,844 source bytes | 0.2 B per byte of source text | measured (one run on this host) |
| source_text_small (base -> pad) | 500,000 | 11.4 MB | 11,585,192 source bytes | 1.0 B per byte of source text | measured (one run on this host) |

The non-node residual, fitted on the `base` cell at every rung: `non-node residual_mb = floor_mb + k * nodes_mb, least squares on the base cell`, floor **22.6 MB**, **2.642 B of backing per byte of node struct**. The fit's own rows: 100,000: 107.8 MB measured, 110.0 MB predicted (-2.0%); 250,000: 244.7 MB measured, 241.2 MB predicted (1.4%); 500,000: 458.4 MB measured, 459.7 MB predicted (-0.3%). The 1M window is not one of its points and its held-out miss is printed beside the composition above.

### What the residual is not

The residual is live storage, not freed pages. The `base` cell again under three malloc policies, at 100,000 lines on the same host:

| arm | environment | window | against `base` |
|---|---|---:|---:|
| `malloc-trim` | `MALLOC_TRIM_THRESHOLD_=0, MALLOC_TOP_PAD_=0` | 140.0 MB | -0.85 MB |
| `malloc-mmap` | `MALLOC_MMAP_THRESHOLD_=131072, MALLOC_ARENA_MAX=1` | 141.1 MB | 0.16 MB |
| `malloc-top` | `MALLOC_TOP_PAD_=33554432` | 140.9 MB | -0.03 MB |

The same crate keeps its bytes because the tree it builds is still reachable; no allocator setting returns them, so a rewrite has to stop building the tree.

### What the window's peak means

- **100,000 lines**: resident at the end of expansion **175.1 MB**, the front end's own peak for this cell; the process then peaks at 921.6 MB, so 746.5 MB of the peak is built after the whole crate's AST already exists. Nothing in that later work reads the AST tree, which is why lowering can consume it item by item and free it as it goes.
- **250,000 lines**: resident at the end of expansion **361.9 MB**, the front end's own peak for this cell; the process then peaks at 2,059.9 MB, so 1,698.0 MB of the peak is built after the whole crate's AST already exists. Nothing in that later work reads the AST tree, which is why lowering can consume it item by item and free it as it goes.
- **500,000 lines**: resident at the end of expansion **658.4 MB**, the front end's own peak for this cell; the process then peaks at 3,806.2 MB, so 3,147.8 MB of the peak is built after the whole crate's AST already exists. Nothing in that later work reads the AST tree, which is why lowering can consume it item by item and free it as it goes.
<!-- /ast-window:claims -->

## The three questions

**How much of the window is nodes, how much is token text and interner, how much
is spans and slice backing?** The block answers it in bytes. The short version:
the node row is the small half of the tree's cost, the span field inside those
nodes is already the narrow encoding (`Span` is two `u32`s in this compiler), and
token text is not duplicated anywhere — the source file is resident once, and each
distinct identifier is interned once and referenced by a symbol id from every node
that names it. What is left is the container and allocator backing of a tree of
individually allocated nodes, which is the row that tracks node count across the
rungs and the one the shape control does not move.

**What survives lowering that a streaming design could drop before HIR lowering
starts?** Everything except the names and the meaning of the attributes. Lowering
reads one item's AST, one attribute's tokens and one module's items. It does not
read the crate's token text, does not need the node objects of items it has already
lowered, and never re-reads a source span after hygiene is applied.

**What must be live at once to lower — one item, one module, or the whole crate?**
The whole crate's AST is live at the window's peak, because expansion is
whole-crate: the window ends after every module has been parsed and expanded.
Lowering is the phase that ends that — `frontend-1m`'s ledger shows the AST being
dropped inside the lowering window while HIR is built — so the requirement is one
item plus the module it sits in, not the crate. A design that lowers as expansion
produces items never builds the crate tree the window measures.

## What a rewrite should do, one row at a time

The composition table's last column carries the sentence for each component. Read
together they are one design: **stream the node tree** (parse and expand one item,
lower it, drop it), **re-read the text you need** (source, attributes), and
**keep the names**, which are the only part of this window a rewrite should carry
forward in an interned form.

## Artifacts, and how to reproduce them

| file | what it is |
|---|---|
| `arms-100000.json` | the 100k grid on this machine: every cell's command, environment, `ru_maxrss`, sampler peak, whole-stderr digest, pass table and input-stats tables, and the fixture digest it was measured on |
| `rep/arms-100000.json` | the same grid a second time, for the per-cell spread |
| `arms-250000.json`, `arms-500000.json` | the 250k and 500k grids on the free Colab CPU runtime, host and `noise.level` recorded in each artifact |
| `census-1000000.json` | the 1M fixture's identifier census and source bytes, from the same tree digest `experiments/frontend-1m` measured (`cc9105bc…`) |
| `split.json` | the levers, the 1M composition, the allocator controls and the held-out test: the artifact the block is rendered from |
| `scripts/gen_cell.py` | renders one cell; prints its digest and symbol census |
| `scripts/arms.py` | runs the arm on one rung and writes the artifact after every cell |
| `scripts/census.py` | counts a fixture's identifier texts and bytes |
| `scripts/split.py` | reduces the arms into `split.json` and the block; `--check` re-derives and diffs both, `--write-block` re-renders the block |
| `scripts/verify_fixtures.py` | re-renders every cell and exits 2 when a digest moved |
| `reproduce.sh` | renders the cells, checks every digest, runs the rungs this host can hold, re-derives the split |

```bash
./reproduce.sh                 # 100k here; 250k and 500k where memory allows
TIERS="100000" ./reproduce.sh   # what a 7.7 GB box can do
./busty selftest               # re-derives split.json and the block above
```

**Not here:** the MIR window (`bustycom#25`), codegen (`bustycom#26`), the store's
layout, and any number that no arm measured. The 1M window total and its node row
are not this directory's measurement: they belong to `experiments/frontend-1m`,
and this directory's 1M rows are extrapolations from the rungs it did measure,
with their held-out error printed beside them.
