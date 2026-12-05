<!-- e1-dictionary-cost:rendered from experiments/generics-cost/results/ by experiments/generics-cost/report.py; re-derived and compared by `report.py --check` -->

# E1 — what the dialect costs at runtime

The 10× programme's remaining language decision is polymorphic generics: dictionary
passing instead of monomorphisation. BUST-11 put the type index at 15–29 MB at 1M lines
(upstream, not re-measured here — ledger FS-17), so the index no longer forces that call,
which makes the runtime price the only price left to weigh. Nobody had measured it here.
This is that measurement.

**Headline: the dialect costs up to 2.58× on dispatch-dominated loops,
1.27–1.54× when allocation dominates, and at most 3% when
each generic operation does real work — and the cost is not the vtable. A
static-target call that the optimiser simply does not inline costs the same, measured:
1.43× (full pipeline) and 2.58× (dispatch-only) against
1.36–1.48× and 1.54–2.40× for the dictionary arm.
Devirtualisation buys almost none of it back; only re-inlining does, which is
specialisation, which spends the code size the dialect exists to avoid.

Claim labels as usual: **measured** = this crate, on poopmachine, today;
**judgement** = arithmetic on a measured number, ±2×, never load-bearing alone. Every
figure here is rendered from `experiments/generics-cost/results/` by
`experiments/generics-cost/report.py --check`, which fails on a page cell or an artifact
cell that moves without the other.

---

## 1. What was measured, and under what conditions

| | |
|---|---|
| Host | poopmachine, Intel(R) Core(TM) i3-1005G1 CPU @ 1.20GHz, 2 cores / 4 threads |
| Kernel | 7.2.15-4-omarchy |
| Compiler | rustc 1.96.1 (31fca3adb 2026-06-26), LLVM 22.1.2 |
| Flags | `-Copt-level=3 -Clto=thin -Ccodegen-units=16` (cargo `--release`, set in `Cargo.toml`) |
| Noise | `busty doctor`: `noise.level: busy`, `can_claim_differences: false`; `powersave` governor, clock 3400 MHz at the start of the one session whose record is kept (section 7). The load across sessions and the device-drop count of the measurement thread are in no committed artifact: the rows here span load1 5.41–6.56, and ledger row GC-12 records the gap |
| Pinning | every run `taskset -c 2` |
| Repeats | interleaved rounds, variant order flipped each round, each call the minimum of that variant's inner repeats in the round (3 in every session but the three short ones, which used 1); 24–86 paired samples per cell, pooled over the sessions |
| Memory | peak RSS per cell from a fresh process (`VmHWM`) |

**The wall numbers here are not claimable on this host.** They are reported because the
question asked for them, and because the paired design makes the *ratio* far more stable
than the absolute times. Read every factor below as "this magnitude, on this box, ±25%
between sessions". RSS and byte counts are claimable and are exact.

## 2. Shapes and arms

**Shape `A` — generic collection pipeline.** Push 250k two-word records into a `Vec`,
transform each in place against its predecessor with a running mix, fold a weighted sum,
and keep a 64-entry sorted window using the kind's comparator. Four kind types
(`sum`, `xor`, `fp`, `rot`), so four instantiations in the monomorphised arm. Phase
`full` includes the push and the `Vec` growth; phase `proc` runs the transform over a
prebuilt slice, which isolates dispatch from allocation.

Why this shape: `push → iterate → transform → compare` is exactly the work
monomorphised inlining is supposed to win, and the four instantiations make the code-size
side of the trade visible. Measured per element at 250k in the push+transform phase:
`mono` 6.8 ns, `dict` 10.2 ns, `dyn` 10.6 ns;
in the transform-only phase at kind `sum`, 1.7 / 3.9 / 4.2 ns per element for mono / dict / dyn.

**Shape `B` — trait-heavy serialisation.** Four record types, each implementing
`Encode`, which writes a tag and its decimal fields into a `String`. `B/mix` interleaves
50k items across all four types; `B/thin` is 200k single-field items. This is what
`bench/mid` represents: the metadata encode path and `fmt`-driven diagnostics, one
dynamic-looking call per item that does real work behind it. Shared work per item is
about 222 ns (`B/mix`, measured across the three arms at 199–222 ns) and
64–66 ns on `B/thin` —
decimal conversion plus `push_str` — and that is the point of measuring it.

| Arm | Mechanism |
|---|---|
| `mono` | Type parameter known at compile time, static dispatch, operations inlined into the loop. |
| `dyn` | `&dyn Kind` / `&[&dyn Encode]`, real vtable. |
| `dict` | `struct Ops { mix, weigh, order }` of function pointers passed as a value; tagged `Item` + `ENCODE_OPS` table for the codec. |
| `noinline` | Control: static target, `#[inline(never)]`. Call boundary without indirection. |

Each shape's loop body is a single `macro_rules!` expansion shared by every arm, so
storage, iteration order and arithmetic cannot drift; only the call expression
differs. Every arm is `#[inline(never)]` at entry, so no arm gains from crossing that
boundary.

**Verification that the arms do the same work** (all measured):

- every arm of every stage produces the same result: a byte digest of the encoded string for `B` (2651305016158394887 on `B/mix`, 8298670831701292294 on `B/thin`, one value per stage across every call), and the fold checksum for `A` — checked per stage, all AGREE
  (k0 2,167,954,974,507,207,696, k1 17,229,845,492,455,256,670, k2 1,849,070,082,443,009,580, k3 7,344,924,686,209,062,994 for the four pipeline kinds in the full phase, the driver's `sink`, which is twice
  the per-call fold result because the warm-up call and one timed call both add it;
  `mono`, `dyn` and `dict` print the same value for each kind);
- `nm` on the mono-only binary finds exactly 4 `full_mono` instantiations;
- `objdump` finds 14 indirect calls inside `full_dyn`, so the vtable is real and not
  devirtualised;
- `ni_mix` exists exactly once as an out-of-line symbol, so the control arm really is
  not inlined;
- zero SIMD instructions inside any pipeline function, in every arm and every binary (0 across all five); the 2,724–2,726 vector instructions each binary does
  contain are all outside them, in `std`'s `memcpy`/`memset`. **The gap is inlining,
  not vectorisation.**

## 3. Results

Paired ratio against `mono`, same round and same kind. `median` is the median of the
per-round ratios; `[p25, p75]` is the interquartile spread of those ratios.

| Stage | Kind | `dyn` median [IQR] | `dict` median [IQR] |
|---|---|---:|---:|
| A/full — push + transform | sum | 1.54 [1.43, 1.77] | 1.48 [1.34, 1.72] |
|  | xor | 1.50 [1.29, 1.68] | 1.40 [1.20, 1.61] |
|  | fp | 1.27 [1.17, 1.54] | 1.40 [1.18, 1.70] |
|  | rot | 1.44 [1.24, 1.88] | 1.36 [1.23, 1.74] |
| A/proc — transform only | sum | 2.58 [2.40, 2.76] | 2.40 [2.25, 2.56] |
|  | xor | 2.43 [2.31, 2.68] | 2.23 [2.11, 2.39] |
|  | fp | 1.57 [1.50, 2.06] | 1.54 [1.46, 1.83] |
|  | rot | 2.17 [2.09, 2.28] | 2.00 [1.87, 2.14] |
| B/mix — 4 types | — | 0.99 [0.92, 1.06] | 1.00 [0.92, 1.05] |
| B/thin — 1 field | — | 1.03 [0.96, 1.13] | 1.03 [0.97, 1.16] |

Absolute medians, for scale (ms per call, 250k records for A): A/full mono 1.70–4.70 across kinds, dyn 2.65–6.48, dict 2.54–6.66;
A/proc mono 0.42–1.79, dyn 1.05–2.90, dict 0.99–2.88. B/mix ≈ 11 ms per 50k items, B/thin ≈ 13 ms per 200k.

Three things fall out:

1. **The factor tracks how much work each generic operation does.** The `fp` kind does a
   `splitmix` per operation and pays 1.6×; the `sum` kind does an `add` and pays 2.6×.
   The codec does a decimal conversion per item and pays 1%–3%.
2. **Allocation dilutes it.** The same dispatch, with the `Vec` push and growth inside
   the timed region, drops from 1.5–2.6× to 1.3–1.5×: the allocation is shared work that both arms pay.
3. **`dyn` and `dict` are indistinguishable**, repeatedly. The manual dictionary is not
   cheaper than the compiler's vtable, which means the cost is not in the indirection.

## 4. What the cost is made of

The `noinline` control answers it. Same static target as `mono`, same algorithm, just not
inlined:

| Stage | `mono` | `noinline` | `dyn` | `dict` |
|---|---:|---:|---:|---:|
| A/full (250k records) | 1.00 | **1.43** [1.30, 1.54] | 1.54 | 1.48 |
| A/proc (250k records) | 1.00 | **2.58** [2.38, 2.78] | 2.58 | 2.40 |

A call that the optimiser declines to inline costs the same as a dictionary call, on both
phases, within the spread. So of the ~2.6× dispatch-only cost, **essentially all of it is
the lost inlining** — the register allocation, constant folding and loop-level
simplification that stopping at a call boundary throws away — and the vtable's extra
indirection is inside the noise.

That is the finding that matters for the bar, because the two are bought back by different
mechanisms at different prices: devirtualisation costs nothing and buys nothing here;
re-inlining costs one specialised copy per hot instantiation, which is monomorphisation
again.

## 5. Memory

**Peak RSS is the same across arms in every shape** — the widest spread is 1.013 and the widest gap 84 kB, which is allocator page traffic, not an effect of the arm (measured, `VmHWM`):

| Stage | mono | dyn | dict | noinline |
|---|---:|---:|---:|---:|
| A/full (250k records) | 9.94 MB | 9.94 MB | 9.93 MB | 10.00 MB |
| A/proc | 6.12 MB | 6.10 MB | 6.18 MB | 6.18 MB |
| B/mix (50k items) | 9.94 MB | 9.94 MB | 9.94 MB | — |
| B/thin (200k items) | 20.52 MB | 20.59 MB | 20.58 MB | — |

Shape A moves by at most 0.9% cell by cell on a fresh build (`experiments/generics-cost/results/reproduce-2026-12-05/` measures 9.94 MB on `A/full` and 6.11–6.13 MB on `A/proc`); shape B's
absolute values do not, and are a recorded reading rather than a reproducible one — the
same rows measured 8.52–8.58 MB (`B/mix`) and 18.99–19.05 MB (`B/thin`) where the table has 9.94 and 20.52.
What the table is used for, that the arms are equal, does reproduce: the fresh spread is
1.007 across `B/mix`'s arms and 1.003 across `B/thin`'s.

So the dialect's runtime cost is pure CPU. It costs the compiled program no heap here,
and it saves none either: these programs' memory is their payload, not their dispatch.
**The memory a dictionary-based compiler saves is the compiler's type index, not the
compiled program's working set.** That is worth stating plainly, because it means the 10×
argument and the runtime argument are not in tension within a single build — they are paid
in different places, and the thing that moves both is specialisation.

**Code size** (measured, `size -A`, one arm per binary):

| Binary | `.text` | Instantiations of the pipeline |
|---|---:|---:|
| `only-mono1` | 256,223 B | 1 |
| `only-mono` | 261,183 B | 4 |
| `only-mono16` | 270,959 B | 16 |
| `only-dyn` | 258,655 B | 1 loop, no per-type copies |
| `only-dict` | 258,559 B | 1 loop, +fn-pointer tables in `.data.rel.ro` |

≈ **982 B of text per extra instantiation** of this pipeline (1,653 B for the first four,
instantiations 2–16 = (270,959 − 256,223) / 15). That is the measured price of
buying the runtime back one instantiation at a time. Judgement (±2×, arithmetic on that
measured 982 B): specialising 100 hot instantiations costs ~96–161 KB of
text and no heap worth counting; specialising 10,000 costs ~9.8–16.5 MB, the same order as
the metadata this compiler already writes for one crate. The trade is a threshold —
specialise the hot ones, leave the rest polymorphic — not a slope.

## 6. What this means for the bar

- **Where the dialect hurts, and how much.** Dispatch-dominated generic loops over cheap
  operations: up to 2.6× (measured 1.54–2.58× on the dispatch-only phase). Generic
  pipelines where allocation is in the loop: 1.3–1.5×. Trait-heavy serialisation and
  formatting paths, where each item does real work: not measurable, ≤3%.
- **What has to buy it back.** Re-inlining of hot instantiations — specialisation, or a
  polymorphic-then-specialise scheme with PGO choosing the hot set. Devirtualisation alone
  is worth ~0 here (measured: `noinline` 2.58 ≈ `dyn` 2.58), so a design that keeps dictionaries
  but devirtualises the call should not be sold as recovering runtime.
- **What buying it back spends.** Text (~1.0 KB per instantiation measured) and, in a real
  compiler, the type-index entries for exactly those specialised types. Not heap, not the
  compiled program's working set.
- **The honest limit of this measurement.** These are four kinds and four record types in
  a synthetic pipeline, on a busy 2-core box, at `-Copt-level=3 -Clto=thin`. The per-op
  absolute times are tens of nanoseconds and the host's own drift can move a factor by
  25% between sessions; treat the numbers as magnitudes with an order-1 factor, not as
  coefficients to multiply rustc's profile by.

## 7. Caveats worth keeping

- Wall time is not claimable on this host (`can_claim_differences: false` at every
  session). The ratios are internally paired and repeat across sessions in direction and
  rough size, and they are still not a claim the crew can quote as fact.
- The measurement thread also recorded an early urgent session that put the same
  dispatch-only cell at 1.5× instead of the range quoted above, at load 1.85. That
  session's log was never kept, so it is in no artifact here and ledger row GC-12 records
  it as unverified: it is a warning about the host, not a measurement.
- The `mono`, `dyn`, `dict` and `noinline` arms are all compiled into the timing binary;
  no ratio crosses a binary, and each arm is `#[inline(never)]` at entry so none of them
  wins by crossing a call boundary the others cannot.
- Shape `B` at 44–65 paired samples cannot resolve a 5% effect. "Not measurable" means
  "below this host's resolution", not "zero".
- `busty doctor` flagged the `powersave` governor. The clock read 3400 MHz (= max) at the start of
  every session; the one session record kept (`results/generics-cost.json`) shows 630 MHz
  at its end, which is the governor idling after the run, and the per-stage rows record
  no frequency inside a session at all. So the honest claim is the start reading, not
  "before and after".

## 8. Commands

```bash
cd experiments/generics-cost
./reproduce.sh                           # fingerprints (exit 2 on a mismatch), then 7 rounds
ROUNDS=41 ./reproduce.sh                 # the record's longest session, ~1 min
python3 derive.py --check --mutate       # the experiment README's figures
python3 report.py --check --mutate       # this page
cargo build --release                    # -Copt-level=3 -Clto=thin -Ccodegen-units=16
python3 collect.py --rounds 41 --inner 3 --out results/work/raw.jsonl
python3 analyse.py --raw results/work/raw.jsonl --out results/work/summary.json
```

The crate is `experiments/generics-cost/` and is self-contained: no dependencies, so
`cargo build` and the whole matrix are seconds, not minutes.

## 9. What moved when it was committed

Re-deriving this page from the committed rows, when the crate was finally committed,
found six figures that did not match their artifact and one property that does not
reproduce. The was/now table lives in `docs/claim-ledger.md` §9, rows D-23…D-28, with
the artifact behind each, rather than here: a history table inside this page would be
numbers no artifact carries. Nothing above is history — every cell is the artifact's.

<!-- /e1-dictionary-cost -->
