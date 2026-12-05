# typeck-window — what the type-checking window is made of

The front-end map prices one window at type checking: the pass table's `type_check_crate`
start boundary to its own end boundary. It is the last unmeasured window in the ledger, it
holds `Ty`, inference state, `TypeckResults` and the region and trait obligations a crate
builds, and it is the window a rewrite has to decide to *keep* or *discard* per function.

`noise.level: busy` on the device (a shared two-core box, another thread building
throughout the session); each cell records the level it was taken at, and
`can_claim_differences: false`. RSS and byte counts only, never
wall. Every arm here ran with glibc's trim disabled (`MALLOC_TRIM_THRESHOLD_=-1` and a
one-gigabyte mmap threshold), so a window is what a phase *added*, and no window is net of
the allocator handing pages back.

## Outcome

**The window is not one pass and not one object.** Two things had to be separated before
anything in it could be priced, and both change what the map's number means:

1. **`coherence_checking` shares the boundary pair.** It runs between lowering and type
   checking, and its growth lands inside what the map calls type checking — at the tier's
   own density it is the second largest component of the window, and larger than what the
   type checker spends on items and signatures.
2. **The window's level is not a function of the crate's size, and its response to nodes is
   not resolvable.** A crate with the same items and nodes but half again the lines reads
   the same window (the `pad` arm), and a crate with more than twice the nodes reads it no
   higher — it reads it lower, by about the width of the arm's own rep spread (the `ctrl`
   arm). On the type checker's own part of the window the same arm's delta is negative. At
   these densities the type checker's resident state does not grow per node.

**What it is, then**: per-body generic work and per-impl coherence. What it is *not* is a
per-node result table: the arm that adds HIR nodes cannot resolve a per-node cost at all, so
the per-node row is published as its band rather than as a measurement, and the residual the
three knobs leave is the same size as that band.

**The slope is not settled, and this directory does not settle it.** The map's own rungs
misfit a two-rung fit by a margin close to the window's own published repeatability for that
rung, and the only instrument that decides it is a 1M arm measured the way these arms were —
which this session could not run (see *What could not be run*).

## The instruments

| instrument | what it reads | basis |
|---|---|---|
| `-Ztime-passes -Ztime-passes-format=json` | a boundary RSS as each pass ends | measured, same process |
| `-Zinput-stats` | HIR node counts by class, kept as counts and not only as bytes | measured |
| 20 ms `VmRSS` series (this directory's runner) | the shape inside the window, not only its maximum | measured |
| paired arms at one rung | one substitution per arm, chosen to move one cost, on the same items and bodies | measured |
| the body axis (`mir-split`'s `gen_shape.py`) | a fixed statement count, bodies swept eightfold apart | measured |

The arms are the repository's own tier fixture plus one substitution per body:

| arm | what changes | what it measures |
|---|---|---|
| `base` | nothing | the window, and the crate every other arm is a difference against |
| `pad` | `k` comment lines per body | the control: lines without nodes |
| `ctrl` | `k` plain `u64` statements per body | per-node cost |
| `infer` | `k` generic calls at types that already exist | inference and substitution per call |
| `types` | `k` new distinct `Cell<MarkN, W>` instantiations per body | interning plus generic-argument construction |
| `obl` | `k` impl-selecting calls through an associated-type projection | obligation sets |
| `loans` | `harness/core/fixture.py`'s own `loans=False` | references versus values |
| `stub` | every `probe_*` body replaced by `unimplemented!()` | everything the bodies add |

Each arm's substitution lands exactly once per body and the generator refuses to write a
tree otherwise; `base` is the fixture byte for byte, which `harness/tests/test_typeck_window.py`
re-checks against `harness/core/fixture.py` on every `./busty selftest`.

## The split at the tier's density

<!-- typeck-window:claims (rendered from split.json by experiments/typeck-window/scripts/split.py; re-derived and compared by the same file) -->
| component | MB of the 100000-line window | share | basis |
|---|---:|---:|---|
| impl coherence, inside the same boundary pair | 49.65 | 42.0% | measured (its own pass row) |
| the type checker on items and signatures | 12.21 | 10.3% | measured (stub arm) |
| the type checker on bodies | 56.2 | 47.6% | measured (base - stub) |
| &nbsp;&nbsp;&nbsp;&nbsp;of which distinct generic instantiations | 29.08 | 24.6% | measured (paired arm) |
| &nbsp;&nbsp;&nbsp;&nbsp;of which region and borrowing state | 15.41 | 13.0% | measured (paired crate) |
| &nbsp;&nbsp;&nbsp;&nbsp;of which generic calls (inference, substitution) | 6.92 | 5.9% | measured (paired arm) |
| &nbsp;&nbsp;&nbsp;&nbsp;of which per-node `TypeckResults` tables | 0.0 | 0.0% | not resolvable on `proper` (band 6.2 MB) |
| &nbsp;&nbsp;&nbsp;&nbsp;of which unattributed | 4.78 | 4.1% | residual (band 6.2 MB) |
| **the window the map calls type checking** | **118.11** | **100.0%** | measured (pass boundaries, all reps) |

Rep-to-rep spread of the window (max minus min over reps, MB): base 0.14, pad-k16 0.54, ctrl-k16 6.20, infer-k16 8.34, types-k16 2.48, obl-k16 1.88, loans 0.35, stub 1.17.

| per-unit cost | cost per unit | measured from |
|---|---|---|
| one HIR node | not resolvable on `proper`: -3.6 MB over 344736 added nodes, band 6.2 MB (the arm's own rep spread) | `ctrl` minus `pad`; the layout arithmetic for `TypeckResults` is 73 B/node |
| one distinct generic instantiation | 3.11 kB (3.5 kB before taking out the 102144 calls the arm also adds, 22.16 MB) | `types` minus `ctrl`, 51072 instantiations, 155.1 MB |
| one generic call | 0.22 kB | `infer` minus `ctrl`, 51072 calls, 11.1 MB |
| one impl-selecting call with a projection | 1.03 kB | `obl` minus `ctrl`, 51072 calls, 51.1 MB |


A body with no generic content costs 0.933 kB (body axis: 2500/5000/10000 bodies, largest residual 0.46 MB); the tier's own bodies cost 18.03 kB each, 19.3x that, so the difference is their generic content and not their size.
Unattributed per body: 1.5 kB (4.78 MB over 3192 bodies).

| lines | window | MB per Mloc | basis |
|---|---:|---:|---|
| 100000 | 118.11 MB | 1181.1 | this directory (device, no-trim) |
| 250000 | 179.9 MB | 719.6 | map.json (Colab, trim on) |
| 500000 | 284.6 MB | 569.2 | map.json (Colab, trim on) |
| 1000000 | 659.4 MB | 659.4 | map.json (Colab, trim on) |

At 1M, by that composition: impl coherence, inside the same boundary pair 276.9 MB, the type checker on items and signatures 67.9 MB, and the type checker on bodies 313.9 MB of which distinct generic instantiations 162.2 MB, region and borrowing state 85.7 MB, generic calls (inference, substitution) 38.9 MB, per-node `TypeckResults` tables 0.0 MB, unattributed 27.0 MB.

| slope | MB |
|---|---:|
| two-rung fit through 250k and 500k, predicted at 1M (418.8 MB per Mline, intercept 75.2 MB) | 494.0 |
| 1M measured | 659.4 |
| the fit's excess over it | 165.4 (33.48%) |
| that excess against the window's published repeatability at 1M (125.3 MB) | 1.32x |
Droppable when a function's check completes: 38.7 MB of 659.4 MB measured (5.9%), at most 152.1 MB by the layout arithmetic for `TypeckResults` (23.1%).
<!-- /typeck-window:claims -->

`ctrl` versus `pad` is the load-bearing negative result. On the type checker's own part of
the window (`proper`) it is negative — three hundred and forty-four thousand added HIR nodes
come out *below* the `pad` arm — and the arm's own rep spread is wider than that delta, so
the arm's answer is "no per-node cost resolved", not "no per-node cost". `TypeckResults`' layout arithmetic — the
per-entry figure `m3-typeck-residency.md` publishes — sits above that band, and this crate
does not reproduce it. On the whole window the same pair is a different number and a wider
one, because coherence's own share moves with the crate; the block's row names `proper` as
the part it is measured on.

The body axis says the same thing from the other side, and the block prints both operands of
it: a plain six-statement body with no generic content costs about a kilobyte, the tier's
generic-heavy bodies cost more than an order of magnitude more, and the difference between
those two numbers is what a body's *content* costs. Bodies are not expensive because there
are many of them, or because they have many nodes; they are expensive because each one
instantiates distinct generic types.

## What a rewrite can drop when a function's check completes

The parts a per-function drop removes are the inference and substitution state (freed the
moment a body's check ends, which is why the call knob is small) and `TypeckResults`, which
no codegen path reads (`m3-typeck-residency.md`'s grep of the two codegen crates) and which
only diagnostics name, one node per diagnostic. Everything else in the window — the type
interner and the generic instantiations MIR and mono read, the region and borrowing data
the types carry, and impl coherence — has to survive the check or be rebuilt later.

So the drop is a small fraction of the window measured, and its upper estimate is still under
a quarter of it by the layout arithmetic; the headline rows print both. **A rewrite should not look here for
its type-checking budget.** What this window offers instead is its *position*: it is the
last front-end phase, so every window after it carries its state, and shortening how long
that state lives lowers the peak more than thinning the state does.

## The slope

The map's rung series is in the block above with its sources, and so is the arithmetic of
the misfit: a least-squares line through the first two Colab rungs predicts the third, and
misses, and the block prints the excess against the only repeatability figure published for
that window — which itself is the *profiled versus unprofiled arm* difference at 1M, not two
reps of one arm.

Three readings, in order of how much they are worth:

1. **Not reproduced and not refuted.** This session ran no rung above 100k: `colab new` was
   refused every time it was tried (`Allocation refused (precondition failed)`), with the
   two sibling sessions `cg4` and `astw` live throughout; CI cannot hold 1M; 1M is forbidden
   on the device. There are therefore no rung pairs of my own, and that is the honest state
   of the slope question.
2. **The window's level is the wrong quantity to fit.** At a fixed rung the window moves
   between its own reps by the spread the block prints for each arm — small for the arms that
   add nothing, larger for the ones that move state — and it is *not* a stable
   function of type checking's content either: the same crate with three hundred and
   forty-four thousand more nodes reads the window no higher. A series whose per-node response
   is zero and whose per-item response tracks generic content can misfit a two-point line
   without any superlinear term in type checking.
3. **The device rung is not comparable to the Colab rungs per line.** Two things differ at
   once: the host (this box reports the window larger for the same crate shape) and the
   allocator basis (this directory disables trim, the map's rungs did not). Its per-Mloc
   figure is therefore a different measurement, not a slope.

The plan sentence is therefore corrected rather than confirmed: the window's composition is
now measured and its slope is a fit whose misfit is the same size as its own published
repeatability. Settle it with a 250k and a 500k arm recorded under the same allocator basis
as this directory's arms — `reproduce.sh` runs exactly that.

## What could not be run

* **Colab.** `colab new -s <session>` was refused every time it was tried this session with
  `Allocation refused (precondition failed)`; `colab ls` shows the two sibling sessions
  `cg4` and `astw` active. No 250k, 500k or 1M arm exists here, so every ladder row
  above 100k is the map's, quoted as such, and no slope claim is made from them beyond the
  arithmetic of the misfit.
* **1M anywhere.** CI's memory job has a memory ceiling the tier exceeds, and the device has
  less memory than a 1M build needs.
* **A rung pair for the slope.** `TIERS="250k 500k" ./reproduce.sh` on a thirteen-gigabyte
  host produces exactly the arms that settle it, under the same no-trim basis; add 1m for the
  third point if the host holds it.

## Reproduce

```
./reproduce.sh                    # the arms this host can hold, then split.py --check
./reproduce.sh --check-only       # re-derive split.json and the README block from the cells
TIERS="250k 500k" ./reproduce.sh  # the rungs that settle the slope, on a 13 GB host
```

`reproduce.sh` exits 2 when a generated tree's digest is not the one a cell was measured on,
and 3 when a cell's build failed (the cell keeps its exit code in the artifact). The gates
that run in `./busty selftest` are `harness/tests/test_typeck_window.py`: the split
re-derives from the committed cells, the README block re-renders character for character, a
single edited number fails the check, no number is published outside the block, the `base`
arm is the repository's fixture byte for byte, and every knob lands exactly once per body.

## Files

* `split.json` — the artifact: every cell with its reps, the per-unit costs, the composition,
  the 1M attribution, the body axis, the ladder and the misfit arithmetic.
* `cells/` — one JSON per arm: pass table, boundary readings, node counts, the `VmRSS`
  series statistics, and the digest of the tree and of the stderr.
* `scripts/` — `gen_variant.py` (the arms), `window.py` (one cell), `sweep.py` (a rung),
  `body_axis.py` (the body axis), `split.py` (this artifact and this block), `fingerprint.py`.
