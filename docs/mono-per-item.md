<!-- mono-per-item:rendered from experiments/mono-window/split.json, cells-tier-1000000.json, cells-body.json, experiments/target-shape/results/peak.json and experiments/codegen-feed/results/feed.json by experiments/mono-window/scripts/per_item_doc.py; re-derived and compared by `per_item_doc.py --check` -->

# Monomorphisation without a crate-wide collector: what the 451 MB becomes

`experiments/mono-window/`'s 1M window is 994.43 MB — itself **carried** from the front-end map (`split.json`: `generic_window_source`), since no twin arm can be built at 1M for the published crate — and **451.09 MB of it (45.4%) stands with no instantiation in the crate at all**, which is that directory's own 1M measurement. What had not been asked is what a *per-item* pipeline pays of it: the page's prose drew the conclusion that no feed removes it, because any design that visits an item's body to find its callees pays it — true of a design that has to *walk to find* callees, and silent about one that is handed the item. A batch collector holds all of it at once; this note is about the other kind.

**The answer: it survives as per-item work, not as crate-wide state — and this repository cannot price one item's worth of it.** Every byte of the 451.09 MB is created per item as the walk visits it and kept because the pipeline is two-phase — the argument in section 1, not a reading — so a pipeline that disposes each item before the next does not accumulate the bodies (the records are priced separately, and they are the part a per-item pipeline could still owe); but the two per-item figures that exist are both averages of a *net* RSS window, and the rate itself moves as the heap grows (section 4). Quoting 11.39 kB as "one item's cost" — the window over the arm's own census of 40,563 items — would be exactly the error this note corrects. The crate-wide part is the part that can be priced: the two-way usage graph, the visited set and the mono item list are 10.1 MiB by layout arithmetic on the same census (judgement, ±2x: 5.0 to 20.2 MiB), 2.2% of the window, and they exist to let a *batch* pass decide CGU placement.

What is *not* settled here: no instrument on rustc 1.96.1 splits the 451.09 MB between the interned bodies and the record maps, no prototype in this repository monomorphises, and **the largest single item's body — the number a per-item budget actually spends — is measured nowhere.** That a per-item pipeline holds one item's MIR rather than every item's is an argument from the source read in section 1 — the walk forces `optimized_mir` per item and codegen re-reads it — and the arms do not measure it: section 4 shows they cannot be read that way.

## 1. What the walk is over

rustc 1.96.1, read at the paths cited:

- `collect_crate_mono_items` (`compiler/rustc_monomorphize/src/collector.rs`) allocates `SharedState { visited: UnordSet<MonoItem>, mentioned: UnordSet<MonoItem>, usage_map: UsageMap }` and walks the roots in parallel inside the `monomorphization_collector_graph_walk` timer. `UsageMap` is two `UnordMap<MonoItem, Vec<MonoItem>>` — `used_map` and `user_map` — so every visited item is a key in two hash maps with a heap vector of its callees.
- Per root, `collect_items_rec` → `collect_items_of_instance` begins with `tcx.instance_mir(instance.def)` (`collector.rs:1308`). For `InstanceKind::Item` that is `tcx.optimized_mir(def)` (`compiler/rustc_middle/src/ty/mod.rs:1666`), so **the walk is the first reader of every reachable function's optimized MIR**, and the query cache interns each body per `DefId`.
- Codegen reads the same bodies again — `let mut mir = tcx.instance_mir(instance.def);` (`compiler/rustc_codegen_ssa/src/mir/mod.rs:182`) — so an interned body is live from the walk to the end of compilation, which is to say across the 1M peak.
- The walk returns `(Vec<MonoItem>, UsageMap)`; the usage map is `partition`'s input and is a local of `collect_and_partition_mono_items`, so it dies when that query returns; `MonoItemPartitions { codegen_units, all_mono_items }` is the query result and each `CodegenUnit.items` is an `FxIndexMap<MonoItem, MonoItemData>` that lives to the end.

So the 451.09 MB is **created inside the window, not walked over**. The same crate's process is at 3,474.75 MB when the window opens, 3,925.84 MB when it closes and 3,946.43 MB at the end of partition — the growth is kept, and the peak this tier is budgeted against comes later still, in codegen.

## 2. What the window holds, row by row

`bytes at 1M` is a reading where it says so and layout arithmetic where it says `judgement`; the window as a whole is the only reading that contains all of these at once, and no instrument splits it.

| structure | bytes at 1M | who holds it | alive for | per-item or crate-wide |
|---|---:|---|---|---|
| every reachable item's optimized MIR, interned by `optimized_mir` when the walk asks for it | not separately measured; the window (451.09 MB) bounds it, 11.39 kB per mono item is that window's *average*, not one item's size | rustc's query cache, keyed by `DefId` | the walk to the end of compilation — codegen asks for the same body again | per item, retained crate-wide only because the pipeline is two-phase |
| the instance set and the instances' MIR clones | 304.79 MB + 238.55 MB — the set measured by removing instantiations at 1M, the clones **carried** to 1M from the share measured at 250k and 500k | the collector | the walk to codegen | per instance (1,249 B each), and gone entirely in a pipeline with no instance set |
| `visited` + the sorted `Vec<MonoItem>` + `CodegenUnit.items` | 3.3 MiB (judgement, ±2x) | `SharedState` during the walk, then the query result and the CGUs | the walk to the end of compilation | one record per item; crate-wide count |
| `usage_map` (`used_map` + `user_map`) | 6.8 MiB (judgement, ±2x) | `collect_and_partition_mono_items` as a local | the walk to the end of `partition_and_assert_distinct_symbols` | crate-wide: a dependency graph over items |
| the per-item `MonoItems` index map and the MIR scan that fills it | one item's callees | the walk thread | one item, dropped at its end | per item, transient already |

The two judgement rows are the whole of what a per-item pipeline would still need if it wanted the collector's records, and together they are 10.1 MiB: 2.2% of the window, ±2x either way. The row above them is the window.

## 3. The three candidate answers, and which one holds

1. **It dissolves** — the walk exists only to feed a batch collector. *No.* The bytes are created inside the window, and the walk's per-item work is forcing each body's optimized MIR; any codegen path demands that body. Nothing about a per-item pipeline makes it free.
2. **It survives as a per-item constant.** *Yes in kind; its size is not measured here.* The unit is one item, and the instantiation half of the candidate is refuted outright: the 451.09 MB arm has no instantiation in it at all, so what a per-item pipeline holds of it is one item's body, not one item's instantiation set. That the body is what it holds is an argument from the source read in section 1; how large one body is, nothing here measures, and the average of 11.39 kB is a property of the window, not of an item.
3. **It survives as crate-wide state** — the hole stays open and 10x needs a different mechanism. *No, but it is the closest of the three to being right.* rustc really does hold it crate-wide, and that is why the 451.09 MB is live at the peak rather than transient. What keeps it from being a rewrite's obligation is that the crate-wide part is the collector's bookkeeping: 10.1 MiB by arithmetic, and replaceable by an index of 40.0 B per item — the number the streaming prototype actually writes at 1M (7,242,760 bytes over 181,069 items — its own crate and its own item count, so a rate from a different program rather than a share of 451.09).

The residue that does *not* evaporate is the one nobody has priced: a pipeline that wants to inline across items needs *some* whole-crate dependency index, and the collector's is not the smallest one possible. The prototype's read pass holds one 1,549-byte item at a time and peaks at 2.4 MiB at 1M; behind LLVM, the feed's slope is 0.2092 MiB per 1,000 items against the batch arm's 6.021 — both measured on the same bundles, at 100k and 250k.

## 4. What the window measures, and what it cannot

The 12,000-root rung already exists in this experiment, and its cells hold the item count fixed at 24,004 mono items while one axis moves. Six arms were run there — four statement widths with the optimizer on, and two of them with the MIR optimizer's passes off (`-Zmir-opt-level=0`) — because the first question about the 451.09 MB is whether it is proportional to the bodies the walk reads.

The 2-statement arm is the crate the sweep already published: `tree_digest` `07f13801a84b…`, 96,156 lines, byte-identical to the sweep's own control cell.

| arm at 12,000 roots | window (MB) | per mono item (kB) | process peak (MiB) |
|---|---:|---:|---:|
| `p12000-s1` | 54.12 | 2.31 | 484.7 |
| `p12000-s2` | 60.68 | 2.59 | 511.0 |
| `p12000-s8` | 47.34 | 2.02 | 789.9 |
| `p12000-s32` | 40.19 | 1.71 | 2,011.0 |
| `p12000-s2-mir0`, MIR optimizer off | 53.99 | 2.30 | 478.5 |
| `p12000-s32-mir0`, MIR optimizer off | 64.54 | 2.75 | 2,094.5 |

**The window is not additive in body size, and that is the finding to carry.** With the item count fixed and 32 statements per body instead of 2, the window falls from 60.68 MB to 40.19 MB (clears the two arms' 8,072 kB spread) while the process peak rises from 511.0 MiB to 2,011.0 MiB. A 16x bigger body makes the collector's *net* growth smaller, because the front end's own heap is bigger when the walk starts and the collector's allocations land in pages it already owns. The explanation is an argument; what is measured is the direction.

**And the per-item rate moves with it**: 2.31 kB per mono item at 1 statement, 2.59 at 2, 2.02 at 8 and 1.71 at 32, at a fixed item count. So no figure in this note is "one item's cost" — not the 11.39 kB average at 1M and not any of these four — and none is quoted as if it were. What the arms support is the direction: the collector's growth is created per item and kept, and its per-item price depends on the heap it is paid into.

Two consequences for how the 451.09 MB may be read. It is a **live-at-the-end** figure, so it is the right quantity for a peak budget: every byte of it is still resident when codegen starts. And it is **not** a sum of per-item costs, so it cannot be scaled down per item by arithmetic: splitting it needs an instrument this host does not have. **Nothing here says how much of it is body-derived.** The optimizer axis prices one component and one only — turning the passes off removes 6.69 MB of 60.68 MB, 11.0% of the window at 2 statements — and a 11.0% reading cannot bound "most", the more so because the same axis inverts at 32 statements and because the per-item rate's own direction (2.59 kB at 2 statements against 1.71 kB at 32) argues against reading body derivation off it. The rest of the body's cost, the interned copy the optimizer hands back, is not separated from anything on this host.

At 32 statements the optimizer axis inverts — with the passes off the window is 64.54 MB against 40.19 MB with them on — which says the same thing from the other side: the window is net growth over a heap the front end already fills, and its size is a property of the whole run, not of one part of it.

## 5. The neighbouring row: the type index, and whether per-item instantiation moves it

It does not, and the mechanism is that a type index is keyed by *distinct* type arguments while a per-item pipeline changes only how long one instance's record lives.

- At a fixed instance count and a fixed type depth, moving from 8 to 512 distinct type arguments moves the window by 474.0 kB — 0.9405 kB per distinct argument, which clears its cells' 456 kB spread by 3.9%, so it is a weak row read alone. At depth 5, where each argument is several interned nodes, the same kind of move costs 6.6862 kB per argument, 36,694 kB over 5,488 arguments and clear of a 2,172 kB spread. The per-type price is a property of the type; it does not care who materialises it or in what order.
- The index is resident when the window *opens*, so it is inside the opening boundary and not the delta: nothing in this window's 451.09 MB is index growth, and the store's own type arena at 1M is 3.25 MiB.
- What per-item instantiation *does* remove is the instance record itself: 1,249 B per instance, 304.79 MB over the 255,866 instances the `tiny` arm adds — and the instances' MIR clones, which are removed by the same change and are counted where they belong, in row two of the table above.

So the plan's index row stands, and the window row was the one that needed saying twice: the dialect is not required by the index, and the index is not what monomorphisation costs.

## 6. If the hole had stayed open, the smallest mechanism that would close it

It is not open for the reason the window looked like it was, but the mechanism is worth naming, because it is what a per-item pipeline owes in place of the collector: **one index entry per item, on disk, read by `pread`** — 40.0 B per item and 6.91 MiB at 1M, measured by the streaming prototype that writes it. Out-of-line records plus on-demand decode is the whole of the replacement for a two-way in-memory graph; what it costs is that cross-item decisions (CGU placement, cross-item inlining) move to a pass that reads the index, which is a scheduling question, not a memory one.

## Where each number is from

| number | artifact | rung |
|---|---|---|
| 994.43 MB window (**carried** from the front-end map), 451.09 MB no-instance floor, 304.79 MB set, 238.55 MB clones (also **carried**) | `experiments/mono-window/split.json` | 1,000,000 lines, Colab CPU runtime, with the 250k and 500k rungs behind the clone share |
| 40,563 mono items and the open/close/partition boundaries | `experiments/mono-window/cells-tier-1000000.json` | 1,000,000 lines, Colab CPU runtime |
| the 12,000-root arms, their windows, per-item rates, peaks and spreads | `experiments/mono-window/cells-body.json` | 12,000 roots, the device |
| 1,549 B largest block, 7,242,760 bytes of index over 181,069 items, 2.4 MiB read pass | `experiments/target-shape/results/peak.json` | 1,000,000 lines, Colab CPU runtime |
| 0.2092 MiB per 1,000 items feed, 6.021 batch | `experiments/codegen-feed/results/feed.json` | 100k and 250k, the device, LLVM 23.1.3 |
| 3.25 MiB type arena | `experiments/frontend-1m/store-1m.json` | 1,000,000 lines |

Every RSS figure is `kB / 1024`; the 12,000-root arms ran on a busy device (`noise.level: busy`, `can_claim_differences: false`), so no wall time appears anywhere and every difference is quoted beside the wider of the two arms' own rep spreads.

<!-- /mono-per-item -->
