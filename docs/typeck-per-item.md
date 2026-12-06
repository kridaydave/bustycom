# What type checking must keep crate-wide in a per-item pipeline

The rewrite's premise is that a compiler holds one item at a time. The type-checking window is
where that premise is least obviously true: 659.4 MB at 1M lines, 42.0% of it `coherence_checking`,
and coherence compares impls against each other. This note answers three questions the plan has been
carrying as an expectation — what the 42% is memory *of*, what a per-item checker cannot drop, and
what the floor is — from the artifacts that exist, with each number labelled **measured**,
**derived** (arithmetic on measured rows, both operands named), **extrapolated** or **judgement**.

Scope: memory only. No speed claim is made or implied anywhere below.

## 1. The window, and what the 42% is

| number | value | basis |
|---|---|---|
| the map's typeck window at 1M | **659.4 MB** | measured, `experiments/frontend-1m/map.json` (`type_check_crate` start→end, Colab, trim on) |
| `coherence_checking`'s share of it | **42.0%** → 276.9 MB at 1M | measured at 100k (its own pass row, every rep of every arm), share carried to 1M by `split.json` |
| coherence's own growth, 50k / 100k / 250k | **28.64 / 49.65 / 121.56 MiB** | measured on the device (`experiments/typeck-window/cells/`), no-trim at 50k/100k, default allocator at 250k |
| impls those rungs contain | **1,592 / 3,192 / 7,992** items, each with one `impl Kernel` | measured: counted in the generated trees (`grep -c '^impl'`), 3,194/1,594/7,994 including each crate's prelude impls |
| growth per impl | **18.4 / 15.9 / 15.6 kB** | derived: the row above divided by the item count |

Coherence at 1M has two routes and they agree to within the basis they are correcting for. **Carried
by share: 276.9 MB.** **Extrapolated from the per-impl ladder**: a least-squares fit through the three
device rungs (14.98 kB per impl, intercept 4.3 MB, held out at 250k to −7.3%) predicts 471.2 MB on the
device's basis, which is 299.3 MB once rescaled by the **1.574×** that the *same* 250k crate reads
above the map's own 250k reading (283.23 against 179.9 MiB, measured, both in `split.json`'s ladder).
The two differ by 8%, so coherence at 1M is **277-299 MB** and the share is not the weak part of the
attribution. What this is *not*: the device basis cannot be carried per line at all (the two 250k
readings disagree by 1.574×), and the device's coherence figures are no-trim windows — what the phase
*added*, including pages the allocator kept rather than returned.

**The window's superlinearity is not coherence's.** The map's window goes 179.9 → 284.6 → 659.4 MB
across 250k → 500k → 1M, a turn of +33.5% over a two-rung fit; coherence's own growth, measured at
three rungs on one host, is linear in impls at 15.6-18.4 kB each. No rung above 250k was measured on
the device, so this says the turn is elsewhere (the bodies' generic content), not that coherence is
flat to 1M. It also says nothing about a crate whose trait has a blanket impl (§2): this fixture's
linearity is a property of its shape, not of coherence — the shape with a blanket impl is measured
in `experiments/typeck-blanket`, and what it adds is a few megabytes that do not scale with the impls
or with their pairs — a band, not a per-impl cost.

### The structures, keyed and timed

Coherence is not one map. On rustc master (source read 2026-12-05 at `rust-lang/rust`; this box's
toolchain is 1.96.1 and field layouts may differ in detail — this block is an **argument** about
structure, not a measurement) `coherent_trait` reads `tcx.local_trait_impls(trait)`, forces
`specialization_graph_of(trait)` and runs `check_impl` per impl:

| structure | keyed by | populated | alive until | measured or argument |
|---|---|---|---|---|
| `TraitImpls { blanket_impls: Vec<DefId>, non_blanket_impls: FxIndexMap<SimplifiedType, Vec<DefId>> }`, one per trait (`rustc_middle/src/ty/trait_def.rs`) | `SimplifiedType` — a 16 B self-type *head* (ADT `DefId`, scalar, ref, tuple arity…), `rustc_type_ir/src/fast_reject.rs` | when the trait's graph is built, during `coherence_checking` | end of the compilation: a query result, kept in the query cache | structure argument; **cost measured** as the window below |
| `Graph { parent: DefIdMap<DefId>, children: DefIdMap<Children> }`, one per trait (`rustc_middle/src/traits/specialization_graph.rs`) | impl `DefId` (`parent`), impl `DefId` → its children (`children`) | same query | same | structure argument |
| `CrateInherentImpls { inherent_impls: FxIndexMap<LocalDefId, Vec<DefId>>, incoherent_impls: FxIndexMap<SimplifiedType, Vec<LocalDefId>> }` (`rustc_middle/src/ty/mod.rs`) | ADT `DefId` / `SimplifiedType` | the `crate_inherent_impls` query, inside coherence | end of the compilation | structure argument |
| `impl_trait_header` / `impl_trait_ref` results, and the `Ty` interner entries they create | impl `DefId` → interned `TraitRef` | one per `check_impl` | end of the compilation | structure argument; the interner's cost is the store's `types` row (§3) |
| per-pair `InferCtxt`/`ObligationCtxt` and the per-impl-item WF and region checks | n/a — scratch | per overlap pair, per impl item | freed at the end of each; **the pages are what a no-trim arm sees retained** | argument for the split; the total is measured |

**So the 42% is mostly not these maps.** Priced as the retained rows §2 lists, the structures in that
table come to **7.2-9.1 MB at 1M** — judgement, layout arithmetic on 31,920 impls — about 3% of the
277-299 MB coherence share. What the window
actually charges is the per-impl work of building each header, comparing it, and checking each impl
item's signature against the trait's: 15.6-18.4 kB per impl (derived, above). What those kilobytes
are is an **argument** — a trait with two methods costs a few `InferCtxt` snapshots and their
unification tables per impl, plus the interner entries — and no artifact here splits it. A window measured with trim disabled cannot separate freed-but-retained scratch from live
state, and no instrument on this toolchain can — that separation needs an allocator-tagged build,
which is the falsifier `reports/m3-typeck-residency.md` in the Busting Bro captain drive
already asks for.

**One correction to a published label, found while doing this.** The `stub` arm is described as "the
same crate with every `probe_*` body replaced by `unimplemented!()`", and the split uses it as "the
type checker on items and signatures". `scripts/gen_variant.py:stub_bodies` matches the item's
whole `_ITEM` template — 26 lines of text carrying the `MarkN` struct, the `impl Kernel for MarkN`
and the `probe_N` body — and replaces it with a 3-line `pub fn probe_N` stub, 24 lines gone per item.
Re-running the generator on the fixture reproduces the arm's own cell (`gen.lines: 23392`,
`files: 858`, 3,192 replacements), and 3,192 × 24 = 76,608 is exactly the difference between the base
crate's 100,000 lines and the arm's 23,392: the arm is **23,392 lines with no `Mark` structs and no
per-item impls**, and its `-Zinput-stats` count of `Item` is 7,309 against the base arm's 23,269. The split's arithmetic still closes (it is nested differences), and the coherence
row is measured on `base`, so **42.0% is unaffected**. What moves is the reading of the other two
rows: the **12.21 MB** "items and signatures" row is a thinner crate's proper cost, not the base
crate's signature cost, and the **56.2 MB** "bodies" row contains the checker's work on 3,192 ADTs
and 3,192 impls that the stub arm removed. No number in this note depends on either row.

## 2. What must stay crate-wide

A pipeline that checks one item at a time and drops its state still needs, for coherence to be
*correct* rather than merely cheap. The byte counts in the table are **judgement** (the prose below
says how they were computed); the type surface is measured.

| # | retained structure | bytes at 1M | per item or crate-wide | why it cannot be dropped |
|---|---|---:|---|---|
| R1 | impl key table: `(SimplifiedType, impl DefId)` per non-blanket impl, one `Vec<DefId>` per blanket impl | **84 B/impl → 2.7 MB** | crate-wide | overlap is a relation between two impls; the second one's check needs the first one's key, and E0119 needs the first one's span |
| R2 | per-trait impl list: trait `DefId` → impl `DefId`s | **12 B/impl → 0.4 MB** | crate-wide | method selection and coherence both start from the trait |
| R3 | impl spans for E0119/E0117 labels | **8 B/impl → 0.3 MB** | crate-wide | a conflicting-implementation diagnostic names both spans |
| R4 | specialization `Graph` (`parent`, `children`) | **120 B/impl → 3.8 MB** | crate-wide | needed only where specialization is used; without it `default fn` cannot be checked at all |
| R5 | inherent-impl index (ADT → impls) | **60 B/impl → 0-1.9 MB** | crate-wide | inherent method resolution; the tier's only inherent impl is the prelude's single `impl<T: Copy + Kernel, const N: usize> Cell<T, N>` block, so this map holds one entry there and up to one per ADT on a real crate |
| R6 | the type surface: every type an impl header or item signature mentions | **3.41 MB** | crate-wide | two items' obligations are compared through the same interner; measured as the store's `types` row at 1M (63,982 types, 53 B each) |
| R7 | one body's check state and its MIR, transiently | **18.03 kB** typical, **201.1 kB** at the largest measured body | per item | freed when the body's MIR is built; this is the part the premise is about |
| R8 | per-pair overlap scratch | not measured | per pair | freed at the end of each pair |

R1-R3 are the **smallest set that keeps coherence correct: 3.3 MB**. R4-R5 are what rustc's own
shapes add (9.1 MB at the worst of R5, 7.2 MB when the crate has no inherent impl per ADT). The
per-impl bytes are **judgement**: `size_of` arithmetic on the upstream structs with a 1.5× hash-map
capacity factor, over counted impls (`31,920` at 1M — the fixture's 3,192 items per 100k rung carried
ten times; the store's real 1M-line ingest counts `impls: 31,986`). They carry ±2×, and the band is
load-bearing for what may be claimed: at the centre the index is 3.3-9.1 MB, **2-6% of the 150 MB
target**; at the ±2× ceiling it is 6.6-18.2 MB, **4-12%**. What survives the band is that the index is
single-digit-to-low-teens megabytes and that the floor is set by the store, not by coherence.
The one term that would not is R6, if a resolved type is retained at what the window charges to
create one — **3.11 kB per distinct instantiation, measured** — rather than what an interned record
costs — **54.5 B per type**, measured in the flat-store's own `bytes` test at 1M. The store's 63,982
types are 3.49 MB at the second rate and **194.3 MiB** at the first, and the 31,920 impl headers
alone are 97.0 MiB at the first. That **57×** is the per-item premise in one number, and it is a
design decision, not a measurement of the new design.

**The one structure that could have broken the floor is a blanket impl, and it has now been
priced: it moves nothing this note retains.** `TraitImpls.blanket_impls` is a flat `Vec<DefId>`, so
every impl of a trait that has a blanket impl is a candidate pair with it. The tier implements
`Kernel` for one marker per item and gives `Kernel` no blanket impl — its only blanket impl,
`impl<K: Kernel> Carrier<K> for u64`, is over a different trait — so **the measured 15.6 kB per impl
is the non-blanket path only**. `experiments/typeck-blanket` builds the other path: a fixture whose
trait has one blanket impl and one concrete impl per item, with three arms that differ in nothing but
that impl — the cells record the same digest for the crate with its prelude removed — so the delta
between them *is* the pairing.

**It is bounded, not proportional to the pairs.** Across the five claimable rungs, 4,336 to 43,312
concrete impls, the paired `coherence_checking` delta between the arm with the pairs and the arm
without them stays inside a band of **+6.5 MiB and +14.5 MiB** — a band, not a value: it swings
between rungs by about twice its own within-rung spread — and it does not grow as the pair count
rises tenfold. The per-pair rate the same rows imply falls from 2.56 to 0.26 kB/pair over that
range, which is the opposite of a per-pair cost. The sixth rung, 1M, reverses sign by more than two
hundred megabytes on a 6,072 MiB process on a 12,975 MB host and is published but not used. The mechanism is that
`coherent_trait` does not compare impls at all — it forces `specialization_graph_of`, whose per-pair
`overlapping_trait_impls` fast-rejects on `DeepRejectCtxt` before building an `InferCtxt`, and whose
scratch is freed as each pair ends, so a window measured with the allocator's trim off reports one
pair's high-water mark rather than the sum over pairs.

**What that leaves the floor is R1 unchanged.** A blanket impl adds one `Vec<DefId>` of children,
eight bytes per non-blanket impl, which R1's 84 B per impl already covers, so the 3.3 MB smallest
set and the 6.7-12.5 MB floor are unchanged — both on §3's judgement — and the budget they arrive at
is §3's measured composed reading, not the withdrawn 0.66 MB subtraction. What a `SimplifiedType`
index cannot do is prune these pairs: a blanket impl's self type is a type parameter, whose head is
the parameter, so it is a candidate against every impl of the trait however the non-blanket impls are
keyed — measured, the pair count is the concrete impl count at every rung. The index itself costs
**1.15 MB** at the 31,920 impls of a 1M crate (16 B key, 8 B impl, 1.5x capacity) and **0.26 MB**
as a per-trait sorted `Vec<DefId>`, both inside R1's 2.7 MB. A stored impl header is still unpriced:
the pair checks here never need one retained, and the 3.11 kB per instantiation this note prices
elsewhere is still the only figure for what storing one would cost.

## 3. The floor, and what does not fit

At 1M lines, in MiB on the window and decimal MB on the store rows, each labelled:

| term | size | basis |
|---|---:|---|
| crate-wide index (R1-R3) | 3.3 MB | judgement, layout on 31,920 counted impls (84 + 12 + 8 B) |
| crate-wide index, rustc's shapes (R1-R5) | 7.2-9.1 MB | judgement, same (adds 120 B + 0-60 B) |
| the type surface (R6) | 3.41 MB | measured, store's `types` row at 1M |
| one body's state (R7) | 18.03 kB | measured, the tier's own per-body cost |
| **the window it replaces** | **659.4 MB** | measured, `map.json` |

**Floor: 6.7-12.5 MB live at the centre** — the **judgement** index (3.3-9.1 MB, so 6.6-18.2 at the
±2× ceiling) plus the **measured** 3.41 MB type surface it is keyed in — of which **3.3 MB** is the
index coherence cannot do without. That is 1.0-1.9% of the
window at the centre and 3.3% at the ±2× ceiling (21.6 MB), so the window is **at least 96.7%
removable as a window, and 98.1-99.0% at the centre** — a much larger fraction than the
5.9% `experiments/typeck-window` publishes, and the difference is the phase order, not a
disagreement. 5.9% is what can be dropped *after* a whole-crate type check while MIR build and
codegen still wait behind it; 98% needs the check fused to the item's MIR build so that
`TypeckResults`, the inference state and the body's region data can go when the item's MIR exists.
The fused order is the structural requirement, and the retained index is its price.

**Against the 150 MB internal target, with the composed pipeline measured at 1M on the device:**

| term | MB | source |
|---|---:|---|
| ingest+lower, composed at 1M (the flat store resident, one file at a time) | 106.06 | measured, 101.145 MiB in `experiments/pipeline/results/pipeline.json` (`summary.per_rung`, tier `1m`, `arms.join.ingest_mib`), converted at 1.048576 MB/MiB |
| *of which* the flat store's counted arenas | 71.06 | measured, `experiments/flat-store/README.md` 1M tier rows (0.07 + 9.13 + 39.14 + 3.41 + 0.00 + 14.00 + 5.31); inside the row above and not added to it |
| **left of 150, before any per-item feed or crate-wide index** | **43.94** | derived, 150.00 − 106.06 |
| the crate-wide typeck index, **only** the rows the store does not already hold | 3.3-9.1 (6.6-18.2 at the ±2× ceiling) | §2, R1-R5 |

**The per-item premise survives coherence, and the 150 MB target survives the store plus a per-item
feed on the arm the design specifies — a fresh context per item — from a measured composed pipeline
rather than a subtraction across rungs.** Coherence's retained set is 3.3-9.1 MB — 2-6% of the target,
4-12% at the ±2× ceiling — and it arrives at a budget with 43.94 MB left after the composed front half.
The composed pipeline in `experiments/pipeline` peaks at **166.97 MB at 1M** with one reused LLVM
context (159.234 MiB) and **139.60 MB** with a fresh context per item (133.133 MiB) — 16.97 MB over
and **10.40 MB under** the 150 MB target, one basis throughout (MiB x 1.048576). The reused-context
arm is not the design: it holds LLVM's per-module context table, which a pipeline that gives every
item its own `LLVMContext` does not have. The term that decides the margin is the store: 71.06 MB of
the 150 MB is the flat store's own arenas, and the front half that holds them is 106.06 MB before any
codegen. The store's largest row is the HIR node, and it is 12 B where it was 16 — a span plus one
packed kind/definition word instead of a byte of kind and three bytes of alignment padding — which is
**13.05 MB** of the store — the first lever in the programme that closes a target rather than
describing one. The front half
measured on its own in `experiments/target-shape` reads 93.291 MiB at 1M, but that process has no
LLVM behind it and its row is the Colab CPU runtime's, so it is carried here as a different process
and not used as the composed term. An earlier version of this section subtracted the 250k feed peak
(62.219 MiB) from the 1M budget and published 0.66 MB of headroom; that was a subtraction across
rungs and across bases, and it is withdrawn. The 3.41 MB type surface is **not** part of the index
addition: it is the store's own `types` row, already inside both 71.06 MB and 106.06 MB, and counting
it twice is the one double-count this arithmetic can make.

## 4. What a per-item checker cannot do

Correctness, not cost. Each row names the check and what it degrades to if the structure is not
retained.

| check | what it needs crate-wide | degrades to, without it | acceptable? |
|---|---|---|---|
| E0119 conflicting implementations | R1 + R3 | the conflict is **missed**, so a crate rustc rejects compiles: a semantic divergence, not a diagnostic regression | **no — this is why R1-R3 are the floor** |
| E0117 orphan rule | nothing beyond the impl's own header and its trait's locality | nothing | yes, no degradation |
| E0371 impl for `dyn Trait` vs the automatic impl | the impl's own header + supertrait closure | nothing | yes |
| E0599 no method / E0283 ambiguity / E0034 multiple applicable items | a **complete** impl index (R1, R2, R5) before any body is checked | a call resolving through an impl declared later in the crate fails or resolves differently: false E0599 and wrong inference | yes, by making the pipeline two-phase: register every signature and impl header first, then check bodies |
| specialization (`default fn`, `rustc_specialization_trait`) | R4 | cannot be checked at all | yes, by retaining R4 where specialization is used |
| E0038 object safety | the trait's full item set | nothing — trait item signatures are retained anyway | yes |
| `dead_code`, `unused`, `private_interfaces`, `private_bounds` | a crate-wide reachability and visibility summary, ~1-4 B per item (0.2-0.8 MB at 181,069 items) | the lint is silently absent, which changes what compiles clean under a default-on lint | yes, at 0.2-0.8 MB |
| `-Zunpretty`, rustdoc, MIR dumps | every body | re-derive from the store on request: time, not memory | yes, for a compiler that does not serve `rustc_private` consumers |

**Nothing has to degrade.** Every check above has a bounded summary, and the largest bound (R4) is
3.8 MB of a 150 MB target. What the pipeline cannot keep is the *order*: coherence cannot run inside
the per-item body pass, because the resolution a body's call needs depends on impls that a fused
per-item pass has not seen yet. The pipeline is therefore a registration pass, coherence, and then a
per-item pass of check → MIR → drop. That is one more phase boundary than rustc has, and it is where
the per-item premise has to be argued rather than assumed.

## What this corrects in the programme plan

`plans/rustc-memory-speed-plan.md` (the Busting Bro captain drive copy, corrected in this thread) introduced the
streaming floor as "the floor, from measured rows and arithmetic on them", and its table held the
store, the source being lowered, one body, one CGU or one item's IR — no crate-wide type or impl term.
The sentence now reads:

> ... with no new measurement (and it is not only the store plus one item: a per-item pipeline also
> keeps a crate-wide impl/coherence index, **3.3 MB** smallest and **3.3-9.1 MB** in rustc's shapes at
> 1M, because coherence compares impls that are never checked together — `docs/typeck-per-item.md`,
> judgement on 31,920 counted impls — which is 2-6% of the target but is exactly why the typeck
> window's 42% coherence share cannot be removed wholesale: the index is the megabytes above, and the
> 659.4 MB is what building it costs):

and the floor table gains one row for the index. Nothing else in the plan's type-checking paragraph
changed: it already says the droppable share after a whole-crate check is 5.9%, and this note agrees
with that reading and explains why the fused pipeline's 98% is a different quantity.

## What this note does not establish

* No rung above 250k was measured on the device, so coherence's linearity to 1M is extrapolated, and
  the 277-299 MB agreement is one share carried from the 100k composition and one extrapolation of the
  device ladder rescaled through the 250k basis ratio — neither is a 1M measurement.
* The 3.3-9.1 MB index is layout arithmetic on counted impls, ±2×. The only instrument that would settle
  it is an allocator-tagged build reporting the five structures' bytes at exit — the same falsifier
  `m3` asks for.
* A stored impl header has never been priced. The blanket-impl case is now measured
  (`experiments/typeck-blanket`), and what it shows is that the pair checks do not retain one: their
  scratch is transient. Whether a pipeline that had to *store* a header per impl — to answer an
  overlap after the fact rather than while building the graph — would stay inside the floor is a
  different question, and 3.11 kB per instantiation is the only rate this note has for it.
* The blanket ladder's per-pair cost is not measured. Its pair term is smaller at its largest
  claimable rung than at its smallest, so the band is wider than the slope; what is measured is that
  no version of the term is big enough to be a per-impl resident cost.
* The `stub` arm's mislabelled composition (§1) is recorded in `docs/claim-ledger.md`; no figure in
  this note uses the two affected rows.

Reproduce every figure here with `./busty selftest` (`harness/tests/test_typeck_per_item.py`
re-derives the rows above from `split.json`, the cells, `map.json`, the flat-store README, the
codegen feed and `experiments/typeck-blanket/artifact.json`, and fails if one moves).
