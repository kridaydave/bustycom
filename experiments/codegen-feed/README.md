# codegen-feed — one bundle item at a time through real LLVM

The codegen measurement (`experiments/codegen-1m/`, `bustycom#26`) prices **just
over half of the codegen phase's footprint at the codegen-unit split's own
duplication**: one module and one worker against sixteen. That number says what
holding the crate's IR costs; it does not show that a per-item feed avoids it.
This directory drives **real LLVM** one bundle item at a time and measures the
alternative directly.

Two arms over the same bundle:

- **`feed`** reads one item's block, builds a module for that item, verifies it,
  runs the pass pipeline, emits an object, and disposes the module before the
  next item is read.
- **`batch`** builds every item's functions into one module, then verifies,
  optimises and emits once. It is the control: rustc's one-CGU shape and the
  direct analogue of the 16-way split's duplicated IR.

`feedfresh` is the same feed with a fresh `LLVMContext` per item. It separates
LLVM context retention from IR held by the feed, and it is the row that turns the
feed's small residual slope from a mystery into a mechanism.

## What is claimed, and what would falsify it

The claim: **the feed's peak is constant in item count while the batch arm's
grows with it.** Falsifiers, all reported below:

- a feed slope that is not small against the batch slope;
- the two arms consuming different rows or building different functions (their
  `row_fold` and `function_hash` must be equal, and the feed must emit exactly
  one object per item);
- an arm that consumes zero items or zero statements — the gate fails on an
  empty rung, never passes it.

The measured answer is: the feed is **near-constant, not perfectly so**. With one
reused context its slope is 0.2092 MiB per 1,000 items — **28.8x below batch's
6.021 MiB per 1,000 items** — and with a fresh context per item it is 0.033 MiB
per 1,000 items, **182x below batch**. So LLVM's own context retains a small
table per module; the feed does not hold the crate's IR. That is the finding, and
it is worth more than the claim it qualifies.

## The published block

Rendered from `results/feed.json` by `scripts/measure.py` and re-derived,
character for character, by `scripts/check_render.py`, which also edits one
published figure at a time and requires the block to move. Every figure **in the
block below** is a block field or arithmetic on the block; the same check also
scans every figure outside it, which must appear inside it (version identifiers
are the only exception, and only on a line naming their source).

<!-- codegen-feed:claims (rendered from results/feed.json by scripts/measure.py; re-derived by scripts/check_render.py) -->
| rung | LLVM | lines | items | empty context | 1 module | feed, one context | feed, fresh context | batch | feed − floor | batch / feed |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 100k | 23.1.3 | 100000 | 18086 | 28.0 | 52.6 | 56.5 | 55.1 | 162.2 | 3.9 | 2.87 |
| 250k | 23.1.3 | 250000 | 45258 | 28.0 | 52.7 | 62.2 | 56.0 | 325.8 | 9.5 | 5.24 |

LLVM 23.1.3: feed, one context: **0.2092 MiB per 1,000 items**; feed, fresh context: **0.033 MiB per 1,000 items**; batch: **6.021 MiB per 1,000 items** — over 100k, 250k, one basis (MiB = KiB / 1024). Batch is 28.8x the reused-context slope and 182x the fresh-context one.

Stage-max VmRSS at 250k (MiB), feed and batch, from the bin's 1 ms sampler:

| arm | init | read | decode | build | verify | opt | emit | drop |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| feed | 26.9 | 61.6 | 61.6 | 61.8 | 61.6 | 61.6 | 61.6 | 61.6 |
| batch | 23.1 | 116.5 | 116.4 | 116.5 | 116.5 | 326.0 | 312.1 | 312.1 |
<!-- /codegen-feed:claims -->

Read against the plan's floor table (`experiments/target-shape/`): the front
half's read pass at 1M is measured in that experiment's own artifact, and the
LLVM that receives one item adds the constant in the `1 module` column plus the
feed's own few MiB. The batch column is what the CGU split pays per module, held
once per module at a time.

## The design

```
bundle (header, one fixed-width index entry per item, one small block per item)
  └─ pread one entry ─► read one block into one reusable buffer
        └─ decode one ItemBlock ─► build one module for this item
              └─ verify ─► default<O2> ─► emit one object ─► dispose module
                                     (next item reuses one context, or not)
```

The item is one definition, as `experiments/target-shape/` writes it: its def, HIR
rows, its bodies' statement/local/scope rows, strings and types with item-local
ids. The feed uses the item's `bodies` and `stmt_rows`:

- one LLVM function per body, named `i<item>_b<body>`, returning i64 and taking two
  i64 arguments;
- one statement becomes three integer ops (multiply by the row hash, xor the span,
  add an item anchor), so the module has a real instruction stream to optimise;
- an item with no bodies gets one trivial `i<item>` function, so **every item**
  goes through module create, verify, optimize and emit.

The function names and bodies are a pure function of the rows, so the feed's
per-item modules and the batch's one module build byte-identical function IR —
that is what the `function_hash` equality gate checks. This is a stand-in
workload, not Rust semantics: the question is how much LLVM holds, not what the
program computes.

### The binding

Phase 1 was a time-boxed probe on this box (`llvm-config` 23.1.3, headers under
`/usr/include`, `libLLVM-23.so` in `/usr/lib`):

- `llvm-sys 231.0.3` matches the major exactly. `LLVM_SYS_231_PREFIX=/usr` builds
  a module, verifies it, runs `default<O2>` and emits an object. Nothing was
  installed.
- The crate came from crates.io on first build (the registry had no vendored
  copy); one network fetch, then `--offline` works. `inkwell` and a hand-written
  C API binding were not needed.
- The Colab image used for the 1M attempt has LLVM 20 and no headers; there the
  same code builds against `llvm-sys 201.1.1` after `llvm-20-dev`, and every row
  carries the LLVM version it ran on.

## Measurement

Every arm is its own process, one at a time.

- **Peak**: the binary's own `VmHWM` from `/proc/self/status` at exit. `VmHWM`
  resets at `exec`, so no driver image rides on it.
- **Per stage**: a 1 ms thread samples `VmRSS` and keeps the maximum inside each
  stage; `VmHWM` at each stage boundary is also in the artifact. The stage table
  above is that sampled maximum at 250k.
- **`ru_maxrss`** from `wait4` is recorded on every row beside `VmHWM`. It
  survives `exec` and therefore carries the driver image's mark; it is printed,
  never used as the basis.
- **Basis**: MiB = KiB / 1024 everywhere; no mixed-basis ratio.
- **Rungs**: 100k and 250k on `poopmachine`, LLVM 23.1.3. The 1M rung was
  attempted on the free Colab CPU runtime (LLVM 20.1.2 via `llvm-sys 201`), whose
  session was reclaimed before it wrote an artifact; it is therefore **not in the
  table**, and no 1M number is claimed here.
- **Not claimed**: wall time. It is recorded in the artifact (`elapsed_s`) and the
  host is busy; only RSS, item counts and byte counts are read.

## Reproduce

```bash
# the device rungs: fingerprints first, then the block, then fresh peaks beside
# the committed ones (never compared)
./experiments/codegen-feed/reproduce.sh                 # 100k,250k, one rep
TIERS=250k REPS=1 ./experiments/codegen-feed/reproduce.sh

# the 1M attempt on the free Colab CPU runtime (LLVM 20; sessions get reclaimed)
python3 experiments/codegen-feed/scripts/remote_run.py --session cf2 --detach
python3 experiments/codegen-feed/scripts/remote_run.py --session cf2 --poll
python3 experiments/codegen-feed/scripts/remote_run.py --session cf2 --fetch

# the measured arms directly, one at a time
cargo build --release --offline          # LLVM_SYS_231_PREFIX=/usr
./target/release/codegen-feed stats  --bundle /path/to/x.bundle
./target/release/codegen-feed feed   --bundle /path/to/x.bundle --object /tmp/o.o
./target/release/codegen-feed batch  --bundle /path/to/x.bundle --object /tmp/o.o
./target/release/codegen-feed floor  --trivial 1 --object /tmp/o.o
```

`reproduce.sh` checks the tier's source digest, the bundle's digest, its
item/body/statement counts and the row fold **before** it measures anything; a
drift exits 2 and names the field. The bundle is deterministic from the tier, so
a changed bundle means the committed rows no longer describe this tree.

## Files

| file | what it is |
|---|---|
| `src/main.rs` | the arms: `feed`, `batch`, `floor`, `stats`; the reader, the IR builder, `VmHWM` + 1 ms stage sampler |
| `scripts/measure.py` | generates each tier and bundle, runs every arm as its own process, writes `results/feed.json`, renders the block and the slopes |
| `scripts/check_render.py` | re-renders the block from the artifact and runs the mutation test |
| `scripts/remote_run.py` | the 1M attempt on the Colab CPU runtime, with the LLVM 20 binding swap |
| `reproduce.sh` | fingerprints first, then the block, then the peaks |
| `results/feed.json` | the artifact every figure above is rendered from |

## What this is not

- **Not rustc.** The IR is a stand-in built from the bundle's rows, not Rust
  semantics, MIR or metadata. The comparison is between two LLVM feeding shapes,
  not against rustc's absolute codegen footprint.
- **Not a wall-time result.** The host is busy; wall is recorded and never
  claimed.
- **Not a claim about final object quality.** Both arms run the same
  `default<O2>`; the object bytes differ because one is per item and the other is
  one module.
- **Not a 1M result.** The two device rungs are measured; the 1M attempt is
  reported as attempted and lost, not as a number.
