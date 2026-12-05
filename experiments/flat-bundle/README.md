# flat-bundle

The prototype for M5 (`reports/m5-flat-bundle.md`, in the Busting Bro drive): does feeding a backend one
item at a time from a flat per-item bundle keep the worker pool's own peak `P`
under the frontend `X` it replaces?

Two crates, no third-party dependencies, no dependency on `rustc_middle` and no
dependency on `harness/` from the measured arms:

| crate | what it is |
|---|---|
| `bundle` | source generator, line-oriented recogniser, flat per-item IR (typed rows, 32-bit item-local ids, `(file, lo, width)` spans), and the slice dump writer |
| `worker` | the bundle reader (`pread` into one reusable block buffer), the per-item materialiser, and a backend stand-in that walks one body and allocates its machine graph |

`scripts/sweep.py` runs the grid: `frontend`, `build` and `stream` across item
counts and worker counts, each arm its own process, measured with `wait4`
`ru_maxrss` and the 10 ms whole-tree VmRSS sampler in `harness/core/sampler.py`.

## The three arms

- **`frontend`** — parse and lower every item into one global store, then stop.
  Its peak is `X`, the state the codegen phase inherits. One process, no workers.
- **`build`** — the same, then optimise every body with `W` workers holding their
  machine graphs at once. This is rustc's shape: all IR resident, codegen on top.
- **`stream`** — hold the bundle's index once (40 bytes an item) and feed `W`
  workers one item at a time, each materialising a block and dropping it.

`artifact_hash` must be identical across `build` and `stream` for one item count
or the sweep fails: a streaming arm that did less work would otherwise report a
cheap number.

## The dump

`[header 32 B][index 40 B/item][file table][one block per item]`, all offsets
absolute, little-endian. Item-local ids only, so an item decodes with no other
item read — that is the property the streaming arm spends and the reason the
index is `O(items)` with no cross-item edges. Item blocks are written streaming
and the index is patched in afterwards, so the writer holds one item at a time.

## The backend stand-in

`Backend::run` resolves each statement's local and type through the id arenas,
interns a machine-op key in a dedupe table, and pushes an op, a register slot and
an artifact record. It is deliberately thin: it measures `K` — the working set per
body as a multiple of that body's IR — rather than asserting it, and `K` is the
one number in the comparison that a real LLVM would set higher. LLVM's is a ratio
of backend working set to the IR share it replaces: `39 MB` per module over the
`7.4 MB` MIR share is `1 + K = 39 / 7.4 ≈ 5.3`, so **`K ≈ 4.3`**. This stand-in
measures **`K ≈ 0`**: its `build` arm's peak equals its `frontend` arm's peak to
within 0.3% at 64 and 256 items, for one, two and four workers
(`results/sweep-raw.json`). The verdict is therefore stated as a function of `K`:

```
P/X  =  W (1 + K) / n          (plus the process floor)
```

so the feed stops paying below `n ≈ W (1 + K)` items.

## Running

```bash
cargo build --release --offline
./target/release/bundle-write --source out/items256.rs --bundle out/items256.bundle \
    --items 256 --stmts 4000 --seed 20261204
./target/release/flat-bundle --arm frontend --source out/items256.rs
./target/release/flat-bundle --arm build    --source out/items256.rs --workers 4
./target/release/flat-bundle --arm stream   --bundle out/items256.bundle --workers 4

# the grid: 4 item counts x 3 worker counts x 2 arms, median of 3
python3 scripts/sweep.py --items 1,16,64,256 --workers 1,2,4 --reps 3

# the crossover slice: big items, few of them, to locate n* = W(1+K)
python3 scripts/sweep.py --items 1,2,4,8,16 --stmts 20000 --workers 1,2,4 --reps 3 --out out/cross
```

Wall is recorded and never claimed: the host is busy. RSS and byte counts are
facts on this instrument, and every peak is reported beside the instrument's own
fork floor, measured with `/bin/true` through the same `fork` + `wait4` path in
the same session.

## The committed sweep

`results/sweep-raw.json` and `results/cross-raw.json` are the two runs the `K`
above is read from: the grid (`--items 1,16,64,256 --workers 1,2,4 --reps 3`,
4,000 statements an item, seed 20261204) and the crossover slice (`--items
1,2,4,8,16 --stmts 20000`). Each carries its own `noise` block (both `busy`,
`claimable: false`, load 7.02 on 4 threads), the fork floor measured in the same
session (12,704 kB), and every arm's `maxrss_kb`, `gap_kb` and `artifact_hash`, so
`P/X` re-derives without re-running anything:

```bash
python3 -c "import json;d=json.load(open('results/sweep-raw.json'));f={(r['items'],r['arm'],r['workers']):r['maxrss_kb'] for r in d['rows']};print([round(f[(i,'build',w)]/f[(i,'frontend',0)],3) for i in (64,256) for w in (1,2,4)])"
# [1.0, 0.998, 0.998, 1.0, 1.0, 1.0]
```

## What this is not

- No real Rust: `parse` accepts exactly the grammar `source` emits and rejects
  everything else with a line number.
- No LLVM: the backend is a deterministic stand-in whose `K` is measured, not
  LLVM's.
- No cross-item reference graph, which is the hypothesis under test and not a
  proven compiler design.
- Decode is a copy from a page-cache-hot file: no compression, no `mmap`, no
  network filesystem.
