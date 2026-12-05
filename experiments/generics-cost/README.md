# generics-cost — what polymorphic generics cost at runtime

What dictionary passing costs against monomorphisation, in plain stable Rust: one algorithm
per shape, compiled four ways, and the only variable is how a generic operation is reached.
The published page is [`docs/e1-dictionary-cost.md`](../../docs/e1-dictionary-cost.md), rendered
from this directory's `results/` by `report.py`; this README is the crate and the artifact map
behind it. KRI-21 is the question it answers; the ledger rows are in `docs/claim-ledger.md` §7.

Every number below is rendered from `results/` by `derive.py` and re-derived on every check:
a figure that drifts, a cell that disappears or an artifact that goes missing fails
`python3 derive.py --check`.

<!-- generics-cost:figures (rendered from results/ by derive.py; re-derived and compared by `python3 derive.py --check`) -->
### Headline, re-derived

Dispatch-dominated generic loops pay up to **2.58×** (the transform-only phase, `A/proc`); when allocation is inside the timed loop the same arms pay **1.27–1.54×** (`A/full`, every kind). Trait-heavy serialisation moves by at most **3%**, which is inside this host's resolution.

### F1 — paired ratio against `mono`, same round, same kind (report §3)

Artifact: `results/raw.jsonl` (rows, paired per round) pooled into `results/summary.json` — both are re-read here and must agree.

| Stage | Kind | `dyn` median [p25, p75] | `dict` median [p25, p75] | rounds |
|---|---|---:|---:|---:|
| A/full | sum | 1.54 [1.43, 1.77] | 1.48 [1.34, 1.72] | 45 |
|  | xor | 1.50 [1.29, 1.68] | 1.40 [1.20, 1.61] | 45 |
|  | fp | 1.27 [1.17, 1.54] | 1.40 [1.18, 1.70] | 45 |
|  | rot | 1.44 [1.24, 1.88] | 1.36 [1.23, 1.74] | 45 |
| A/proc | sum | 2.58 [2.40, 2.76] | 2.40 [2.25, 2.56] | 86 |
|  | xor | 2.43 [2.31, 2.68] | 2.23 [2.11, 2.39] | 86 |
|  | fp | 1.57 [1.50, 2.06] | 1.54 [1.46, 1.83] | 86 |
|  | rot | 2.17 [2.09, 2.28] | 2.00 [1.87, 2.14] | 86 |
| B/mix | — | 0.99 [0.92, 1.06] | 1.00 [0.92, 1.05] | 44 |
| B/thin | — | 1.03 [0.96, 1.13] | 1.03 [0.97, 1.16] | 65 |

### F2 — the `noinline` control against the dictionary arms (report §4)

Artifact: `results/summary.json` `A/full-ni`, `A/proc-ni` rows; the written figure is the median paired ratio, `mono` is 1.00 by construction.

| Stage | mono | noinline | dyn | dict | rounds |
|---|---:|---:|---:|---:|---:|
| A/full | 1.00 | 1.43 [1.30, 1.54] | 1.54 | 1.48 | 45 |
| A/proc | 1.00 | 2.58 [2.38, 2.78] | 2.58 | 2.40 | 24 |

### F3 — per-call medians and per-element cost (report §2, §3)

Artifact: `results/raw.jsonl`, per-call `ns` rows (the minimum of the inner calls per round), median over every call; per element is that median divided by the stage's `n`.

| Cell | calls | median ms | ns/item |
|---|---:|---:|---:|
| `A/full/k0/mono` | 45 | 1.70 | 6.78 |
| `A/full/k0/dyn` | 45 | 2.65 | 10.61 |
| `A/full/k0/dict` | 45 | 2.54 | 10.18 |
| `A/full/k1/mono` | 45 | 1.91 | 7.65 |
| `A/full/k1/dyn` | 45 | 2.67 | 10.69 |
| `A/full/k1/dict` | 45 | 2.56 | 10.22 |
| `A/full/k2/mono` | 45 | 4.70 | 18.80 |
| `A/full/k2/dyn` | 45 | 6.48 | 25.92 |
| `A/full/k2/dict` | 45 | 6.66 | 26.65 |
| `A/full/k3/mono` | 45 | 2.05 | 8.19 |
| `A/full/k3/dyn` | 45 | 3.07 | 12.26 |
| `A/full/k3/dict` | 45 | 2.83 | 11.31 |
| `A/proc/k0/mono` | 86 | 0.42 | 1.68 |
| `A/proc/k0/dyn` | 86 | 1.05 | 4.22 |
| `A/proc/k0/dict` | 86 | 0.99 | 3.95 |
| `A/proc/k1/mono` | 86 | 0.45 | 1.82 |
| `A/proc/k1/dyn` | 86 | 1.08 | 4.32 |
| `A/proc/k1/dict` | 86 | 0.99 | 3.97 |
| `A/proc/k2/mono` | 86 | 1.79 | 7.15 |
| `A/proc/k2/dyn` | 86 | 2.90 | 11.61 |
| `A/proc/k2/dict` | 86 | 2.88 | 11.53 |
| `A/proc/k3/mono` | 86 | 0.55 | 2.21 |
| `A/proc/k3/dyn` | 86 | 1.18 | 4.71 |
| `A/proc/k3/dict` | 86 | 1.09 | 4.35 |
| `B/mix/k0/mono` | 44 | 11.12 | 222.45 |
| `B/mix/k0/dyn` | 44 | 9.94 | 198.80 |
| `B/mix/k0/dict` | 44 | 10.96 | 219.23 |
| `B/thin/k0/mono` | 65 | 12.85 | 64.23 |
| `B/thin/k0/dyn` | 65 | 13.17 | 65.85 |
| `B/thin/k0/dict` | 65 | 13.27 | 66.34 |

Across the four kinds, per call: `A/full/mono` 1.70–4.70 ms; `A/full/dyn` 2.65–6.48 ms; `A/full/dict` 2.54–6.66 ms; `A/proc/mono` 0.42–1.79 ms; `A/proc/dyn` 1.05–2.90 ms; `A/proc/dict` 0.99–2.88 ms.

### F4 — peak RSS per cell (report §5)

Artifact: `results/raw.jsonl` `rss` records (`/proc/self/status` VmHWM, kB / 1024), median into `results/summary.json` `rss_mb`.

| Stage | mono | dyn | dict | noinline |
|---|---:|---:|---:|---:|
| A/full | 9.94 MB | 9.94 MB | 9.93 MB | 10.00 MB |
| A/proc | 6.12 MB | 6.10 MB | 6.18 MB | 6.18 MB |
| B/mix | 9.94 MB | 9.94 MB | 9.94 MB | — |
| B/thin | 20.52 MB | 20.59 MB | 20.58 MB | — |

### F5 — code size (report §5)

Artifact: `results/generics-cost.json` `code_size` (one `size -A` per binary), re-checked against the binaries `reproduce.sh` builds in `results/inspection.json`.

| Binary | `.text` | instantiations |
|---|---:|---:|
| `only-mono1` | 256,223 B | 1 |
| `only-mono` | 261,183 B | 4 |
| `only-mono16` | 270,959 B | 16 |
| `only-dyn` | 258,655 B | 1 loop, no per-type copies |
| `only-dict` | 258,559 B | 1 loop, +fn-pointer tables |

Per extra instantiation: **1653 B** for the first four, **982 B** for instantiations 2–16 (`(270,959 − 256,223) / 15`).

### F6 — the arms do the same work (report §2)

Artifact: byte digests per stage in `results/raw.jsonl`; the shape-A fold checksums and the binary-inspection counts in `results/inspection.json`, written by `reproduce.sh` from the binary it builds.

- `B/mix` digest: **2651305016158394887** across 44 calls — every arm the same string.
- `B/thin` digest: **8298670831701292294** across 65 calls — every arm the same string.
- shape A fold, `sink` per kind (the driver adds the warm-up call and one timed call, so this is twice the per-call fold result): k0 **2,167,954,974,507,207,696**, k1 **17,229,845,492,455,256,670**, k2 **1,849,070,082,443,009,580**, k3 **7,344,924,686,209,062,994** — `mono`, `dyn` and `dict` print the same value, so the arms agree.
- `nm --defined-only only-mono | grep -c full_mono` = **4** instantiations; `objdump -d only-dyn` inside `full_dyn` = **14** indirect calls; `ni_mix` appears **1** time, so the control really is out of line.
- Vector instructions inside any `collect::full_*`/`proc_*` pipeline function, across all five binaries: **0**. The same five hold **2,724** in `only-mono1`, **2,726** in `only-mono`, **2,724** in `only-mono16`, **2,726** in `only-dyn`, **2,726** in `only-dict` instructions that mention `%xmm`/`%ymm`/`%zmm`, all of them outside those functions.

### F7 — host, as recorded by the artifacts

Artifact: `results/raw.jsonl` per-stage `load`, and the `host` block of `results/generics-cost.json`.
- load1 seen in the committed timing rows: **5.41–6.56** on 4 threads; the one bench session kept in `generics-cost.json` started at **1.70**. rustc **1.96.1**, kernel **7.2.15-4-omarchy**, clock **3400 MHz** at the start of that session and **630 MHz** at its end.
- The fresh build `reproduce.sh` ran: `rustc 1.96.1 (31fca3adb 2026-06-26)`, LLVM `22.1.2`, governor `powersave`, `busty doctor` noise `busy`.

### F8 — the record against a fresh run (what reproduces, and what does not)

Artifact: `results/reproduce-2026-12-05/summary.json` (one full run of `reproduce.sh` on 2026-12-05, `ROUNDS=7`, its `inspection.json` carrying the head sha) beside the record. Peak RSS first, because it is the part this host can claim:

| Stage | record mono / dyn / dict | fresh mono / dyn / dict | record spread | fresh spread |
|---|---|---|---:|---:|
| A/full | 9.94 / 9.94 / 9.93 | 9.94 / 9.94 / 9.94 | 1.000 | 1.000 |
| A/proc | 6.12 / 6.10 / 6.18 | 6.11 / 6.13 / 6.13 | 1.013 | 1.003 |
| B/mix | 9.94 / 9.94 / 9.94 | 8.58 / 8.52 / 8.58 | 1.000 | 1.007 |
| B/thin | 20.52 / 20.59 / 20.58 | 19.05 / 19.05 / 18.99 | 1.003 | 1.003 |

Shape A moves by at most **0.9%** between the record and the fresh run, cell by cell; shape B does not reproduce at all (`B/mix` and `B/thin` both come out lower), which is why the report's §5 shape-B rows are marked recorded rather than reproduced. In both runs the arms agree, which is the claim the table is used for.


<!-- /generics-cost:figures -->

## Shapes

| Shape | What it is | Why it is representative |
|---|---|---|
| `A` collect | Push `n` two-word records into a `Vec`, transform each in place against its predecessor, fold a weighted sum, and keep a 64-entry sorted window using the kind's comparator. Four kind types (`sum`, `xor`, `fp`, `rot`). | A generic collection pipeline: `push`, `iterate`, `transform`, `compare`. This is the shape monomorphised inlining is supposed to win. Four kinds mean four instantiations, so code growth is visible. |
| `B` codec | Four record types, each implementing `Encode`, which writes a tag and its decimal fields into a `String`. `B/mix` interleaves all four; `B/thin` is single-field records. | The trait-heavy formatting/serialisation path — what `bench/mid`'s metadata encode and `fmt`-driven diagnostics do: one dynamic-looking call per item that does real work. |

## Arms

| Arm | Mechanism |
|---|---|
| `mono` | Type parameter known at compile time, static dispatch, operations inlined into the loop. |
| `dyn` | `&dyn Kind` behind a vtable; `&[&dyn Encode]` for the codec. |
| `dict` | Manual dictionary: `struct Ops { fn pointers }` passed as a value; tagged `Item` plus an `ENCODE_OPS` table for the codec. |
| `noinline` | Control: static target with `#[inline(never)]`. Separates the cost of the call boundary from the cost of the indirection. |

Each shape's loop body is one `macro_rules!` expansion used by every arm, so storage,
iteration order and arithmetic cannot drift; only the call expression differs. Every arm is
`#[inline(never)]` at its entry point, so no arm benefits from crossing that boundary. The
selector for `dyn` and `dict` is `#[inline(never)]` too, so the optimiser cannot devirtualise
it: `objdump` finds indirect calls inside `full_dyn` (F6 counts them).

## What the committed artifacts cannot carry

Re-deriving the report's figures from `results/` turned up things its artifacts either do not
hold or do not agree with. Every correction is listed with its numbers in
`docs/claim-ledger.md` §9 (D-23…D-28) and in the report's own §9, so this section says *what*
changed and points at the rows above rather than restating figures outside the checked block.
One full reproduction is committed at `results/reproduce-2026-12-05/` — its `inspection.json`
carries the head sha and the round count — so a reader can see exactly what the checks
reproduce (F8) and what they do not.

1. **The host's history between sessions.** The report's load range across sessions, its one
   early contended session at a lower factor, and its device-drop count are in no kept
   artifact: F7 shows the load range the committed rows actually record and the load the one
   kept bench session started at; that session's log was not kept. Marked unverified in the
   report and as ledger row GC-12. The readings a reader needs in order to judge the host —
   toolchain, LLVM, governor, `busty doctor` noise level — are re-recorded by `reproduce.sh`
   (F7).
2. **The shape-A fold checksums.** `raw.jsonl` records the shape-B digest per stage but writes
   `0` for shape A, so the per-kind fold checksums had no artifact until `results/inspection.json`,
   which `reproduce.sh` writes from the binary it builds (F6). Re-deriving them found the
   report's `k1` value out by a decade against the build; all four arms print one value, so the
   claim — the arms do the same work — is untouched.
3. **One RSS cell and two rounded ratios.** The report's `A/proc` `noinline` RSS cell carried a
   neighbouring arm's value, and two ratio cells were rounded up against
   `summary.json`. F4 and F1 render the artifact's values; both are corrected in the report.
4. **Shape B's absolute RSS does not reproduce.** F8 puts the fresh run beside the record: the
   arms agree in both, which is what the table is used for, but shape B's absolute numbers come
   out lower on a rebuild of the same source. The report's §5 shape-B rows are therefore marked
   a recorded reading, not a reproducible one.
5. **The clock.** The report's clock caveat claimed the clock at maximum "before and after every
   session". The kept session record ends with the governor idling (F7), and the per-stage rows
   carry no frequency at all; the report now claims the start reading only.
6. **`B/mix`'s work per item.** The report's figure was smaller than the rows give; F3 carries
   the measured one, and it strengthens the argument the report was making — real work behind
   the call is what hides the dispatch.

The wall-time factors are the same kind of caveat rather than a hole: they are paired and
repeat, but this host reports `can_claim_differences: false`, so `reproduce.sh` prints the
fresh ratios beside the record and gates only what the host cannot move — the fingerprints
above, RSS parity across arms, and the signed magnitude of the dispatch cost.

## Build and run

```bash
cd experiments/generics-cost
cargo build --release          # -Copt-level=3 -Clto=thin -Ccodegen-units=16, no dependencies
./reproduce.sh                 # fingerprints, then the whole matrix at 7 rounds (~10 s)
ROUNDS=41 ./reproduce.sh       # the record's longest session, ~1 min
SKIP_MEASURE=1 ./reproduce.sh  # fingerprints only
python3 derive.py --check      # the README against the artifacts
python3 derive.py --mutate     # proof the check fails on a one-number edit
```

`reproduce.sh` exits **2** when the build does not reproduce the record's fingerprints (a
different `rustc` is a different fingerprint, so it declines rather than writes numbers that
cannot match) and **3** when the measurement produces no rows or the fresh run does not carry
the record's claims. `collect.py --out` and `analyse.py --raw/--out` write to `results/work/`
so a reproduction never overwrites the record.

`collect.py` appends after each stage, so a host that drops mid-run loses one stage. Wall
timing is per-call inside one process with the variant order flipped every round; the paired
ratio (arm / mono, same round, same kind) is the drift-free quantity. Peak RSS comes from a
fresh process per cell (`VmHWM`), which host load cannot distort.

## Layout

- `src/lib.rs` — both shapes, every arm.
- `src/main.rs` — driver: `paired` (interleaved timing) and `single` (one cell, for RSS and
  for the fold checksums).
- `src/bin/only-{mono1,mono,mono16,dyn,dict}.rs` — one arm per binary, for `size -A`.
- `bench.py` — the original single-session bench; it writes one report per session
  and its `code_size` block is the record the code-size table reads.
- `collect.py`, `analyse.py` — the durable collection that produced `results/raw.jsonl` and
  `results/summary.json`, pooled over sessions.
- `derive.py` — re-derives every published figure; owns the block above.
- `report.py` — renders `docs/e1-dictionary-cost.md` from the same `figures()` dict, and
  `--check --mutate` fails on a page cell edited alone or an artifact cell edited alone.
- `reproduce.sh`, `results/inspection.json` — the fingerprint gate and its record (with the
  head sha and round count of the run that wrote it).
- `results/reproduce-2026-12-05/` — one full reproduction: its rows, its summary and its
  inspection, which is what F8 compares the record against.
- `results/` — `raw.jsonl` (the rows), `summary.json` (the pool), `analysis.txt` (its text
  render), `generics-cost.json` (a bench session, for `code_size`), `inspection.json` (the
  build's fingerprints). `results/work/` is scratch and gitignored.
