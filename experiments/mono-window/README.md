# mono-window — what monomorphisation collection's window holds at 1M lines

The front-end map's fifth-largest window is `monomorphization_collector_graph_walk`
minus `misc_checking_3`: **994.4 MB** at 1,000,000 lines, 16.3% of the 6,093.5 MB
resident when `codegen_crate` starts (`experiments/frontend-1m`). The plan's
central worry is a global type-level index that coherence and trait selection need
to keep resident; the plan also carries a judgement table that priced that index
at ~194 MB and a later measurement that put it at 15-29 MB. Neither is this
window, and this directory does not re-price either: it measures what the window
is made of, so a rewrite that streams instances to codegen can be told which part
of the window it is paying to remove and which part it will still hold.

No instrument on rustc 1.96.1 splits the window by object class. There is no
arena counter for the collector's instance set and no flag that reports MIR built
per instance. So the split is by construction, on the crate the map measured.

## Method: the same crate three times

`harness/core/fixture.py` renders a tier. `generic=False` renders the same tier
with every instantiation replaced by a call to a non-generic helper of the same
shape at the same call site; `generic="tiny"` renders it with every call site
still instantiating a generic helper, but each helper's body is one statement.
The item template keeps its line count in all three, the twinned preludes are
padded to the full prelude's line count, and `tier_probe.py` refuses the run
unless the three trees have the same line count, the same leaf count and the same
items. What differs between the arms is one thing each:

| arm | instances | instance MIR |
|---|---|---|
| `generic` | the tier's own | the tier's own |
| `tiny` | the same *kind* of instance, one statement per body | one statement |
| `nongen` | none | none |

So `generic - tiny` is what the instances' MIR clones cost and `tiny - nongen` is
what merely holding the instances costs. Both are differences of two measured
windows of two processes of the same crate, never a peak minus a boundary.

A second measurement prices the units on a crate built for the purpose: cells of
`gen_cell.py` hold the root count and the crate's line count fixed and move one
of instance count, distinct type arguments (nested tuples of a fixed marker pool,
so distinctness can move without a line of source), type depth, body statements
or root count. `sweep.py` runs them; `cells-*.json` are its artifacts.

The type index gets its own pair of cells because the brief's question turns on
it: at a fixed instance count and a fixed type *depth*, the number of distinct
type arguments moves from 8 to 512, and separately the depth moves at a fixed
count. A per-type cost that only appears when the types get bigger is a property
of the types, not of the index.

## What is measured, and with what

Every window is `monomorphization_collector_graph_walk`'s end reading minus
`misc_checking_3`'s end reading, from one rep of one process, both read out of the
same `-Ztime-passes` table. The instance counts are each arm's own
`-Zprint-mono-items=true` census: every `MONO_ITEM` line, less the no-instance
arm's count, so the crate's own instantiations are what is left. The peak is
`wait4`'s `ru_maxrss`. No wall time is quoted anywhere.

The window's interior is kept in the artifact, because the collector's own rows do
not account for all of it: `monomorphization_collector_root_collections` records
its own start reading, so whatever the process grows between `misc_checking_3`'s
end and that start is inside the window and owned by no row. That gap is a named
column in `split.json`, not folded into the collector's row.

<!-- mono-window:rendered from split.json by experiments/mono-window/scripts/split.py; re-derived and compared by `split.py --check` -->

### The window at each rung, with one thing removed

MB (kB/1024), each rung the same crate three times. `generic` is the tier as published, `tiny` the same crate with every instance's body cut to one statement, `nongen` the same crate with no instance at all. `instances` is each arm's own `-Zprint-mono-items` census less the no-instance arm's, so it is the instantiations that arm added; the count is `n/a` where the census was not run and the window is `carried` where it comes from the front-end map instead of this directory's own arm.

| lines | window generic | window tiny | window nongen | instances generic | instances tiny | set MB (tiny - nongen) | clones MB (generic - tiny) | map's generic | probe vs map |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 250,000 | 260.05 | 203.39 | 117.72 | 87,902 | 63,926 | 85.67 | 56.66 | 260.33 | -0.108 |
| 500,000 | 504.93 | 384.52 | 230.78 | 175,902 | 127,926 | 153.74 | 120.41 | 505.57 | -0.127 |
| 1,000,000 | 994.43 | 755.88 | 451.09 | 351,818 | 255,866 | 304.79 | 238.55 | 994.43 | carried |

### What the window is made of, at 1M lines

MB, and the share of the 994.4 MB window, all from the rung above. The index row is the store's own row for the same object, not a share of the window: the type index is resident when the window opens, so it is inside the window's opening boundary and not inside its delta.

| part | MB | share of the window | removed by a per-item feed | basis |
|---|---:|---:|---|---|
| the window's floor: the collector walking the crate's own roots, with no instance at all | 451.09 | 45.40% | no | measured: the `nongen` arm |
| the instance set: one record per (generic fn, type argument) pair | 304.79 | 30.60% | yes | measured: `tiny` - `nongen` |
| the instances' MIR clones | 238.55 | 24.00% | yes | measured: `generic` - `tiny` |
| the store's type arena, for comparison (`type_arena_bytes`) | 3.25 | 0.33% | no (it is not in this window) | measured: `experiments/frontend-1m/store-1m.json` |

Per instance at 1M lines: the set is **1249 B per instance** and the clones are **711 B per instance**, over 255,866 and 351,818 instances respectively.

### What one instance, one root and one type argument cost

The construction sweep on the device: every cell holds the root count and the crate's line count fixed, and only the column named moves. The widest rep spread across all 21 cells is 2480.0 kB, and a unit smaller than that is not claimed.

| what moves | kB per unit | basis |
|---|---:|---|
| an instance, in the window | 1.96 | 6,000 instances vs 0, at 12,000 roots |
| an instance, at 12,000 instances | 1.00 | 12,000 instances vs 0, at 12,000 roots |
| a plain root | 4.55 | 12,000 roots vs 6,000, at 3,000 instances |
| a statement of an instance's body | 0.5264 | 32 vs 8 statements, 6,000 instances |
| a distinct type argument, depth 3 held | 0.935 | 512 vs 8 distinct, 6,000 instances |
| a distinct type argument, depth 5 held | 6.685 | 6,000 vs 512 distinct, 6,000 instances |

Nesting a type one level deeper, at 8 distinct types, moves the window by -0.61 MB (depth 4 against depth 1, 6,000 instances): inside the widest rep spread on these cells, so depth alone is not a cost this instrument can see. What the depth-5 row prices is hundreds of distinct arguments at once, each one several interned nodes deep, and it is superlinear in the count — which is why the tier's own arm, not this slope, is what the split above uses.

### The numbers the split is checked against

| check | value | source |
|---|---:|---|
| the map's own window at each rung | 994.43 MB, 260.33 MB, 505.57 MB | `experiments/frontend-1m/map.json`, the same pass boundaries |
| this directory's `generic` arm against it | within 0.127% | same rung, same boundaries, different process |
| the store's type arena and predicate list at 1M | 3,408,180 B / 216 B | `store-1m.json` |

### Where each rung was measured, and what may be claimed from it

| lines | host | noise.level | can_claim_differences | widest rep spread, any arm (kB) |
|---|---|---|---|---:|
| 250,000 | 085ca4e9b572 | busy | false | 1972 |
| 500,000 | 085ca4e9b572 | busy | false | 2100 |
| 1,000,000 | 085ca4e9b572 | busy | false | 2540 |

Every number in this block is a difference of two boundary readings of one process or a census of one process; on a busy host those are claimable and wall time is not, which is why no wall time is quoted. A rep spread larger than a difference is printed beside the difference it belongs to, and no difference smaller than the largest of them is claimed.

### What a per-item feed removes, in the window's own bytes

A per-item feed never holds the pending instance list and never holds every instance's MIR at once, so it removes the two parts this rung measures as the instance set and the clones: **543.34 MB of 994.43 MB, 54.6% of the window**. It does not remove the floor (451.09 MB, 45.4%): that is the collector walking the crate's own roots, and any design that visits an item's body to find its callees pays it. It also does not remove the type index, because the type index is not in this window's delta at all — it is resident when the window opens, and the store's own row for it at this rung is 3.25 MB.

<!-- /mono-window -->

## Artifacts, and how to reproduce them

| file | what it is |
|---|---|
| `cells-tier-250000.json`, `cells-tier-500000.json`, `cells-tier-1000000.json` | the three arms at each rung: window ledger, every rep, the pass table, the mono-item census |
| `cells-12k.json`, `cells-types.json`, `cells-types5.json` | the construction sweep on the device: every cell, its ledger, its census |
| `split.json` | the split, the per-unit slopes, the store rows and the noise block — the artifact the README block above is rendered from |
| `scripts/gen_cell.py` | one sweep cell: instances, distinct type arguments, plain roots, statements |
| `scripts/arms.py` | one cell: `-Ztime-passes` ledger, `ru_maxrss`, sampler, and the census arm |
| `scripts/sweep.py` | one rung of the sweep, reps interleaved across cells |
| `scripts/tier_probe.py` | the tier's three arms, interleaved |
| `scripts/remote.py` | runs `tier_probe.py` on a Colab session with this checkout's own files |
| `scripts/split.py` | reduces everything into `split.json` and renders the block above; `--check` re-derives and compares |
| `reproduce.sh` | renders the tiers, checks every tree's line/leaf/item parity, re-runs the arms and the sweep, rebuilds the split |

```bash
./reproduce.sh                     # device sweep rungs and the 250k tier; needs ~3 GB free
REPS=1 ./reproduce.sh              # one rep per cell
./busty selftest                   # re-derives split.json and the block above
```

The 250k and 500k rungs and the 1M twin arms were measured on the free Colab CPU
runtime (2 cores, 12,975 MB), which is the host shape the front-end map was taken
on; no 1M crate was built on the device. `remote.py` is how each of those runs was
made, and it rebuilds the session's copy of this checkout from the local files
every run, so a session never runs yesterday's generator.

**Not here:** codegen and anything after `partition_and_assert_distinct_symbols`
(`experiments/codegen-1m`), the store's own process peak (`experiments/store-peak`),
any claim about what a per-item feed would cost to *build*, and any feasibility
claim beyond the measured split.
