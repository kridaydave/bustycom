<!-- mono-window:rendered from split.json by experiments/mono-window/scripts/split.py; re-derived and compared by `split.py --check` -->

# mono-window — what monomorphisation collection's window holds at 1M lines

The front-end map's `monomorphization_collector_graph_walk` window — its end boundary minus `misc_checking_3`'s — is **994.43 MB** at 1,000,000 lines: **16.3%** of the 6,093.5 MB pre-codegen peak, which the map reaches at the end of the CGU partition, and **17.2%** of the 5,787.5 MB resident when `codegen_crate` starts (`experiments/frontend-1m/map.json`).

The plan's central worry is a global type-level index that coherence and trait selection need to keep resident; the plan also carries a judgement table that priced that index at ~194 MB and a later measurement that put it at 15-29 MB (`docs/claim-ledger.md`, FS-17). Neither is this window. What the window is made of had not been measured, so a rewrite that streams instances to codegen could not be told which part of it that removes.

### Method: the same crate three times

No instrument on rustc 1.96.1 splits the window by object class: there is no arena counter for the collector's instance set and no flag that reports MIR built per instance. So the split is by construction, on the crate the map measured. `harness/core/fixture.py` renders a tier; `generic=False` renders the same tier with every instantiation replaced by a call to a non-generic helper of the same shape at the same call site, and `generic="tiny"` renders it with every call site still instantiating a generic helper whose body is one statement. The item template keeps its line count in all three, each twinned prelude is padded to the full prelude's line count, and `tier_probe.py` refuses a run whose arms differ in line count, leaf count or item count. `generic - tiny` is therefore what the instances' MIR clones cost and `tiny - nongen` is what merely holding the instances costs.

A second measurement prices the units on a crate built for the purpose: cells of `gen_cell.py` hold the root count and the crate's line count fixed and move one thing — instance count, distinct type arguments (nested tuples of a fixed marker pool, so distinctness can move with no extra line of source), type depth, body statements, or root count.

Every window quoted is one rep's `monomorphization_collector_graph_walk` end reading minus the same rep's `misc_checking_3` end reading, and every tier figure is the mean of that window over two reps, each rep its own process. Instance counts are each arm's own `-Zprint-mono-items=true` census less the no-instance arm's. No wall time is quoted anywhere.

### The window at each rung, with one thing removed

MB (kB/1024). `generic` is the tier as published, `tiny` the same crate with every instance's body cut to one statement, `nongen` the same crate with no instance at all. `instances` is each arm's census less the no-instance arm's, so it counts the instantiations that arm added; a `carried` window is the front-end map's own reading of this edge at that rung, and its census is this directory's arm on the same crate.

| lines | window generic | window tiny | window nongen | instances generic | instances tiny | set MB (tiny - nongen) | clones MB (generic - tiny) | map's generic | probe vs map |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 250,000 | 260.05 | 203.39 | 117.72 | 87,902 | 63,926 | 85.67 | 56.66 | 260.33 | -0.108% |
| 500,000 | 504.93 | 384.52 | 230.78 | 175,902 | 127,926 | 153.74 | 120.41 | 505.57 | -0.127% |
| 1,000,000 | 994.43 | 755.88 | 451.09 | 351,818 | 255,866 | 304.79 | 238.55 | 994.43 | carried |

### What the window is made of, at 1,000,000 lines

| part | MB | share of the window | removed by a per-item feed | basis |
|---|---:|---:|---|---|
| the collector walking the crate's own roots, no instance at all | 451.09 | 45.40% | no | measured: the `nongen` arm |
| the instance set: one record per (generic fn, type argument) pair | 304.79 | 30.60% | yes | measured: `tiny` - `nongen` |
| the instances' MIR clones | 238.55 | 24.00% | yes | carried generic window less the measured `tiny` arm |
| the store's type arena, for comparison (`type_arena_bytes`) | 3.25 | 0.33% | no, and not in this window at all | measured: `experiments/frontend-1m/store-1m.json` |

Per instance: the set is **1,249 B over 255,866 instances** and the clones are **711 B over 351,818 instances** — different denominators, because `tiny` instantiates fewer helpers per item than the crate does.

The three shares hold across rungs - 500,000 lines: 45.7/30.4/23.8; 250,000 lines: 45.3/32.9/21.8 - which is why the split of the carried 1M window is read as a split of that window and not as an extrapolation from the smaller ones.

### What a per-item feed removes, in the window's own bytes

A per-item feed never holds the pending instance list and never holds every instance's MIR at once, so it removes both parts this directory measures as the instance set and the clones: **543.34 MB of 994.43 MB, 54.6% of the window**. The floor (451.09 MB, 45.4%) is not removed but is not paid the same way either: it is the walk's own per-item work — the collector forces every reachable item's optimized MIR when it visits it (`instance_mir` to `optimized_mir`) and holds it to codegen — so a pipeline that visits items one at a time pays one item's body where this one pays every item's (the two axes are priced at 12,000 roots in `cells-body.json`, and the reading is `docs/mono-per-item.md`), and it does not touch the type index, because the type index is not in this window's delta: it is resident when the window opens, inside the opening boundary, and the store's own row for it at this rung is 3.25 MB.

### What one instance, one root and one type argument cost

Each row is a difference between two cells of the construction sweep, and carries the widest rep spread of those two cells. A row whose difference does not clear its own spread is marked `inside spread` and is not quoted as a cost anywhere above.

| what moves | kB per unit | difference kB | cells' widest spread kB | clears it | basis |
|---|---:|---:|---:|---|---|
| an instance, in the window | 1.9627 | 11,776.0 | 136.0 | yes | 6,000 instances against 0, at 12,000 roots |
| an instance, at 12,000 instances | 1.0043 | 12,052.0 | 32.0 | yes | 12,000 instances against 0, at 12,000 roots |
| a plain root | 4.5475 | 27,285.0 | 1,124.0 | yes | 12,000 roots against 6,000, at 3,000 instances |
| a statement of an instance's body | 0.5264 | 75,798.0 | 420.0 | yes | 32 against 8 statements, at 6,000 instances |
| a distinct type argument, depth 3 held | 0.9405 | 474.0 | 456.0 | yes | 512 against 8 distinct arguments, at 6,000 instances |
| a distinct type argument, depth 5 held | 6.6862 | 36,694.0 | 2,172.0 | yes | 6,000 against 512 distinct arguments, at 6,000 instances |
| a level of type nesting, at 8 distinct types | -208.2133 | -624.6 | 2,480.0 | inside spread | depth 4 against depth 1, at 6,000 instances |

The distinct-type rows are the index's own axis, and they price the *type*, not the count of them: at a fixed instance count and a fixed type depth, the whole move from 8 to 512 distinct arguments is 474.0 kB (0.941 kB each, and it clears its cells' spread by a hair), while at depth 5 — where each argument is several interned nodes — the same kind of move costs 6.686 kB per argument, 7.1 times more. What cost the memory in this window is not the number of distinct types either: it is the number of instances and the size of the bodies they clone, the two rows at the top of that table.

### Where each rung was measured, and what may be claimed from it

| lines | host (container) | noise.level | can_claim_differences | widest rep spread, any arm (kB) |
|---|---|---|---|---:|
| 250,000 | 085ca4e9b572 | busy | false | 1,972 |
| 500,000 | 085ca4e9b572 | busy | false | 2,100 |
| 1,000,000 | 085ca4e9b572 | busy | false | 2,540 |

Every tier rung ran on the free Colab CPU runtime (container 085ca4e9b572, 2 cores, 12,975 MB of RAM) — the host shape the front-end map was measured on, so the windows are comparable — and the construction sweeps ran on the device. RSS and bytes only: on a busy host these are claimable and wall time is not, which is why no wall time appears.

### Artifacts

| file | what it is |
|---|---|
| `cells-tier-250000.json` | three arms at 250k: window ledger, every rep, the pass table, the mono-item census |
| `cells-tier-500000.json` | the same at 500k |
| `cells-tier-1000000.json` | the same at 1M, plus the generic arm's census at that rung |
| `cells-12k.json` | the construction sweep at 12,000 roots: 12 cells |
| `cells-types.json` | the distinct-type axis at fixed type depth: 6 cells |
| `cells-types5.json` | the distinct-type axis at depth 5: 3 cells |
| `split.json` | the split, the per-unit rows, the store rows and the noise block — this page is rendered from it |
| `scripts/gen_cell.py` | one sweep cell: instances, distinct type arguments, plain roots, statements |
| `scripts/arms.py` | one cell or arm: the `-Ztime-passes` ledger, `ru_maxrss`, the sampler and the census |
| `scripts/sweep.py` | one rung of the construction sweep, reps interleaved across cells |
| `scripts/tier_probe.py` | the tier's three arms, interleaved, refusing a crate mismatch |
| `scripts/remote.py` | runs `tier_probe.py` on a Colab session with this checkout's own files |
| `cells-body.json` | the same rung with only the body axis and the MIR optimizer moving: what the floor is made of, and how much of it is per item |
| `scripts/split.py` | reduces everything into `split.json` and renders this page; `--check` re-derives and compares |
| `scripts/walk_shape.py` | the body and optimizer arms at 12,000 roots, reps interleaved, refusing an arm with no window |
| `reproduce.sh` | renders the tiers, checks parity, re-runs, and checks the fresh run against the record |

### Reproducing it

`./reproduce.sh` renders the tiers, re-runs the construction sweep and the tier probe, checks every tree's line/leaf/item parity, and only then compares — it builds the split from the *fresh* cells and fails if the committed `split.json` or this page differ, before anything is copied. `./busty selftest` re-derives `split.json` and this page from the committed cells. The 1M twin arms are measured with `scripts/remote.py` on a Colab session and committed as `cells-tier-1000000.json`.

### Not here

Codegen and everything after `partition_and_assert_distinct_symbols` (`experiments/codegen-1m`), the store's own process peak (`experiments/store-peak`), what a per-item feed would cost to build, and any feasibility claim beyond the measured split.

<!-- /mono-window -->
