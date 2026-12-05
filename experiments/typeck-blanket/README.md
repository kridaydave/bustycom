# typeck-blanket — what a blanket impl costs in the coherence window

`docs/typeck-per-item.md` §2 names the one case its own ladder cannot price: the fixture's
`Kernel` has no blanket impl, so the measured 15.6 kB per impl contains no impl-pair work at
all, and a crate with `impl<T: …> Trait for T` over a heavily-implemented trait is the case that
"could move the floor by an order of magnitude". This directory builds that crate and measures
it.

**The crate is synthetic and every row says so.** It is the typeck-window tier's module shape —
a fanout-wide tree of leaves, items placed until the line budget is spent — with a different
item: a struct, an `impl Tag` for it and an `impl Blanket` for it, eight lines, no generic body
and no monomorphised instantiation. The point is not a realistic crate; it is to make one term,
the pairing of impls for coherence, the only thing an arm changes.

## The arms

Three arms per rung. Every item, every module and every line count is identical in all three;
only `src/prelude.rs` differs, and the cells record a digest of the crate *with its prelude
removed* that is the same bytes in all three. `diff` of the preludes is three lines for `nb`
against `bl` and one line for `bl` against `blx`:

| arm | the crate's one blanket impl | pairs | E0119 |
|---|---|---|---|
| `nb` | `impl<T: Tag2> Marker for T` — a trait no item implements, bounded on a trait nothing implements | 0 | 0 |
| `bl` | `impl<T: Tag2> Blanket for T` — the trait every item implements, bounded on a trait nothing implements | N | 0 |
| `blx` | `impl<T: Tag> Blanket for T` — the same, bounded on a trait every item implements | N | N |

`Tag`, `Blanket`, `Marker` and `Tag2` are declared in every arm, so the prelude's length, its
node counts and the order of every allocation after it are the same in all three. That is the
control the first pass at this experiment did not have: an `nb` with no blanket impl at all is
twelve lines shorter, and a twelve-line layout difference on a 180 MiB window is larger than the
term being priced.

**The arms are interleaved, not blocked.** One *round* runs every arm once; `rounds` rounds are
run; the delta is computed **per round** and summarised, never as the difference of two arms'
medians. `docs/claim-ledger.md`'s rule is that a busy host makes an unpaired delta meaningless,
and the blocked version of this ladder produced exactly that artefact: a pair term of +12.0,
+17.1 and +0.0 MiB at three rungs whose pair counts rise monotonically. Within a rung the paired
deltas now agree to about two megabytes.

## The instrument

`experiments/typeck-window/scripts/window.py`, unmodified: the `coherence_checking` pass row's
own RSS boundary pair (`rss_start` to `rss_end` inside one process, never one rep's boundary
against another's), `-Zinput-stats` for HIR node counts, and the child's `ru_maxrss` as the
process peak. The allocator's trim is disabled (`MALLOC_TRIM_THRESHOLD_=-1`, a one-gigabyte mmap
threshold) so a window is what a phase added rather than the net of what it added against what
glibc returned, and **that basis is the same for every row on both hosts**.

rustc is the same binary on both hosts — `1.96.1 (31fca3adb 2026-06-26)`, `-Vv` recorded in
every cell. The device is `poopmachine` (4 threads, 7.7 GB); the Colab rungs are a free CPU
runtime (2 vCPU, 12,975 MB) measured from the device's own trees, so the digests the cells record
are the device's digests and a rung measured there is the same crate.

## The ladder

<!-- typeck-blanket:claims (rendered from artifact.json by experiments/typeck-blanket/scripts/build.py; re-derived and compared by the same file) -->
| rung | host | rounds | impls | pairs | `nb` | `bl` | `blx` | `bl`-`nb` | kB/pair | `blx`-`bl` | in the fit |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|
| 50000 | device | 4 | 4,336 | 4,336 | 54.30 | 64.78 | 70.34 | 10.85 | 2.56 | 5.56 | yes |
| 100000 | device | 4 | 8,664 | 8,664 | 116.11 | 129.72 | 131.97 | 14.51 | 1.72 | 2.25 | yes |
| 150000 | device | 4 | 12,992 | 12,992 | 177.36 | 183.99 | 185.91 | 6.51 | 0.51 | 2.61 | yes |
| 250000 | colab | 1 | 21,656 | 21,656 | 299.98 | 314.19 | 209.56 | 14.21 | 0.67 | -104.63 | yes |
| 500000 | colab | 1 | 43,312 | 43,312 | 304.98 | 316.01 | - | 11.03 | 0.26 | - | yes |
| 1000000 | colab | 1 | 86,632 | 86,632 | 918.05 | 703.30 | - | -214.76 | -2.54 | - | no |

`1000000`: not in the fit — the pair term reverses sign (-214.76 MiB): the arm with the pairs read cheaper than the arm without them.

All windows are `coherence_checking`'s own RSS boundary pair, MiB, the median over the cell's reps; `allocator trim disabled (no-trim), every rep its own process, RSS and byte counts only`. The `blx`-`bl` column is printed and not used: the conflict arm stops retaining what the clean arm retains, so its sign is not a diagnostic cost.

| quantity | value | basis |
|---|---|---|
| the pair term across the claimable rungs | **6.51 to 14.51 MiB** | measured; paired per round on the device, one round on each Colab rung |
| the pairs those rungs span | **4,336 to 43,312** (**9.99x**) | measured |
| the pair term's own span, bottom rung to top | **0.60x** | measured |
| pairs against pair term, bottom rung to top | **3.00x** against **0.60x** | measured |
| least squares through the device rungs | `pair_term = -0.5139 kB x pairs + 14.97 MiB`, largest residual **3.89 MiB** (29.88%) | derived |
| that line, held out at 150,000 | **18.17 MiB** against 6.51 MiB measured | derived |
| the same held-out rung from a linear and a quadratic model | **10.99** and **10.98** MiB against 6.51 MiB measured | derived |

| what an index costs | MB | basis |
|---|---:|---|
| `SimplifiedType` key table at 1M: 16 B key + 8 B impl, 1.5x capacity | **1.15** | judgement, layout |
| the same table at 30k impls | **1.08** | judgement, layout |
| a per-trait sorted `Vec<DefId>` at 1M, 8 B per impl | **0.26** | judgement, layout |
| the same list at 30k impls | **0.24** | judgement, layout |
| the blanket impl's own child list at 1M, 8 B per impl | **0.26** | judgement, layout |
| blanket pairs a head index prunes | **0** | measured: `pairs` equals the concrete impl count at every rung |
<!-- /typeck-blanket:claims -->

## What the ladder says

**The pair term is bounded, not proportional to the pairs.** Five claimable rungs on two hosts,
4,336 concrete impls to 43,312, and the paired delta between the arm whose blanket impl is for the
tested trait and the arm whose blanket impl is for a trait nothing implements stays inside the band
the block prints. It is *not* a constant either: it swings between the rungs by about twice its own
within-rung spread, and the honest description of that is a band, not a value. What the band rules
out is scaling. The per-pair rate the same rows imply falls from 2.56 kB/pair at 4,336 pairs to
0.26 kB/pair at 43,312 — as the pairs rise tenfold the rate falls tenfold, which is the opposite of
a per-pair cost and the opposite of an impls² term. The fit's slope is printed beside it and is not
distinguishable from zero; it comes out slightly negative and its held-out residual is larger than
the rung it is held out against. The block's `pairs against pair term` row is the whole evidence in
two numbers.

**The sixth rung is measured and excluded.** The band above is five rungs; the sixth, 86,632
pairs at 1M, is in the block and not in the band, and the block says why on the row. At that size
the pair term reverses sign by more than two hundred megabytes, on a 6,072 MiB process on a
12,975 MB VM, in a single round. A crate with the pairs cannot be cheaper than the same crate without them,
so that reading is a window that is not well-conditioned at that size on that host, and letting it
into a slope would let one contaminated point set the direction of the whole ladder.

**Why the term does not accumulate.** `coherent_trait` does not compare impls itself: it forces
`specialization_graph_of(trait)` and the overlap checks happen while that graph is built, one
`overlapping_trait_impls` call per candidate pair. That function fast-rejects on
`DeepRejectCtxt::relate_infer_infer(...).args_may_unify` **before** entering an inference
context, and the `InferCtxt` a surviving pair builds is freed when that pair's check ends. A
window measured with the allocator's trim disabled therefore reports the high-water mark of that
scratch — a few megabytes the crate's own type checking has usually already paid for — and not
the sum over pairs. That is what the ladder shows: a few megabytes at every rung, whichever host
and whichever size, moving within its band rather than growing.

**The E0119 arm cannot price the diagnostic path, and the block says so.** `blx` is `bl` with one
bound changed, so every pair `bl` disproves `blx` confirms, and it emits exactly one E0119 per
concrete impl in every round — the sweep refuses the cell otherwise and this directory's gate
re-checks it. But once the graph reports an error, `coherent_trait`'s `ensure_result()` returns
`Err` and the graph being built is not retained, so the conflict arm retains less than the clean
one; at the 250k rung it reads *below* `bl` by more than a hundred megabytes while the three device
rungs read above it by a few. No sign is consistent, so the column is a diagnostic of where the two
arms part company and not a cost: the block prints it at every rung and uses none of it.

**No head-based index can prune a blanket pair, so an index cannot remove the cross-product.**
The `SimplifiedType` key table `docs/typeck-per-item.md` R1 prices is keyed on the self type's
*head*. A blanket impl's self type is a type parameter, whose head is the parameter, and
`args_may_unify` answers true for a parameter against anything — so every impl of the trait is a
candidate pair with the blanket impl however the non-blanket impls are keyed. The ladder's
`pairs` column is that statement as a measurement: it equals the concrete impl count at every
rung, and `nb`, whose blanket impl is for a trait with no impls, has none. A per-trait sorted
`Vec<DefId>` saves a hash lookup and dedups the pairs it reports; it does not remove a pair. Both
index costs are in the block, and both are inside R1's own 2.7 MB.

**The floor does not move.** R1-R5 are unchanged in shape: a blanket impl adds one `Vec<DefId>`
of children, eight bytes per non-blanket impl, which R1's 84 B per impl already covers. What the
blanket case adds is *transient* — the pair checks while the graph is built — and a per-item
pipeline pays it at registration and retains nothing. So the 3.3 MB smallest set, the 6.7-12.5 MB
floor and the "store plus feed leaves 0.66 MB" arithmetic all stand, and the term that could have
moved them by an order of magnitude does not.

**What it does not resolve.** The per-pair cost is not measured, because this instrument cannot
see one: the term is smaller at the largest claimable rung than at the smallest, so its band is
wider than its own slope. What *is* measured is that no version of the term is large enough to
show up as impls² or as a per-impl resident cost, which is the claim the floor rests on. A
per-pair rate would need an allocator-tagged build that counts allocations across the graph's
construction, the falsifier `reports/m3-typeck-residency.md` (`~/.capy/drive/captain-busting-bro/`)
already asks for. Nothing here is a claim about speed.

## What could not be run

* **The 250k rung on the device.** It was run and it did not hold: the control's three reps read
  238.4 / 300.7 / 300.4 MiB — a 62 MiB spread on a 1.6 GB process — and `bl` came out *below*
  `nb` in the first rep. The box had 4.5 GB free and 2.7 GB of swap in use by two sibling
  threads' cargo builds, so that reading is swap, not the phase. The device ladder is therefore
  50k / 100k / 150k, where 150k holds to 0.4 MiB across reps, and 250k is a Colab rung. The
  refused row is not published.
* **`blx` above 250k.** The conflict arm holds one span pair per concrete impl; at 1M that is
  86,632 errors. It is measured where the ladder can hold it and not beyond.
* **A second Colab round at 500k and 1M.** The free runtime was reclaimed once mid-session and a
  1M run is minutes long, so those two rungs carry one round each: their deltas are two runs
  adjacent in time, not a paired set. The device rungs carry four rounds each and are the pairing
  the fit uses; the Colab rungs extend the pair-count range.

## Reproduce

```
./reproduce.sh                     # the three device rungs, then re-derive and check
./reproduce.sh --check-only        # re-derive artifact.json and the README block from the cells
RUNG_HOST=colab ./reproduce.sh     # prints the Colab procedure it used
```

`reproduce.sh` exits 2 when a regenerated tree's digest is not the digest its cell was measured
on, and 3 when an arm that must compile did not or when `blx` emitted a number of E0119s that is
not the crate's concrete impl count. The gate that runs in `./busty selftest` is
`harness/tests/test_typeck_blanket.py`: the artifact re-derives from the committed cells, the
block re-renders character for character, one edited figure fails, the three arms at a rung are
one crate but for the prelude, `blx`'s error count is the impl count in every round, and the
published delta is the median of the paired rounds.

## Files

* `artifact.json` — the artifact: every cell with its rounds, the paired per-round deltas, the
  fit and the index arithmetic. Everything in the block above is rendered from it.
* `cells/` — one JSON per (rung, arm): the pass table, boundary readings, node counts, the
  `VmRSS` series statistics, the tree and prelude and prelude-free digests, the allocator basis,
  the host, and the E0119 count per round.
* `scripts/` — `gen_blanket.py` (the three arms), `sweep.py` (a rung, interleaved), `colab.py`
  (one rung inside the Colab VM), `build.py` (this artifact and this block), `fingerprint.py`.
