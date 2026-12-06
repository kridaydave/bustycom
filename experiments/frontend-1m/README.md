# frontend-1m — what rustc holds before codegen, at 1,000,000 lines

The 1M-line fixture peaks at **8,393.9 MB** on a plain build (`ru_maxrss`, `wait4`, kB/1024) and at
8,492.5 MB with the pass table on, which is the arm this map is measured from (both inside the 2.30%
rep spread below). Resident **before `codegen_crate` starts** is **5,787.5 MB**; the pre-codegen
*peak* is **6,093.5 MB**, reached at the end of the CGU partition 305.9 MB later, and that is 71.75%
of the ledger arm's peak. Everything after that boundary — the **2,606.4 MB** from codegen's start to
the process peak — is `codegen_crate` and the LLVM work inside it, which BUST-47 (its own pull
request) measures and this directory does not touch. The pre-codegen 6 GB is what this directory
decomposes, by phase and, where an instrument can name them, by object class.

Every row's bytes are measured; nothing here is carried in from a projection. Where a number is a
difference of two measurements it says so, and every row says which instrument took it. The one model
in the table (the `-Zinput-stats` node bytes inside two windows) is fitted on the rungs below 1M and
its held-out error is printed beside it.

The one row that carries someone else's split is the expanded AST's residual: `-Zinput-stats` names
only the node structs in that window, so what the rest of it holds was measured in
`experiments/ast-window/` — container and allocator backing, attribute token streams, source text and
interned names — and that artifact's shares are rendered into the row's label and its instrument
says whose they are. `map.py` refuses to build if that split no longer reconciles to this map's own
expand window.

**noise.level: busy (shared vCPU: free Colab CPU runtime, 2 cores, one rep per arm).
can_claim_differences: false.** RSS (kB/1024) and byte counts are claimable and are what this file
quotes; wall is recorded in the arms JSON and never claimed. The rep-to-rep spread of the same rung
on this host shape is 2.30% (8,318.6 → 8,509.6 MB, two reps, `experiments/1m-baseline/logs/`), and
this map's own `rlib` arm lands at 8,393.9 MB inside that range, so no row here is read as a
difference smaller than that. The sampler agrees with `wait4` to within 0.6% on every rung (0.003% at
1M).

A *window* is coarser than the peak, and the arms measure that coarseness: the same rung run twice,
with and without the profiler, moves an individual window by at most 37.3 MB at 500k and 125.3 MB at
1M — the typeck and MIR windows, where parallel analysis threads finish at different times. The peak
moves by 59.3 MB and 1,901.6 MB on the same pairs. Every window's pair is in `repeatability` in
`map.json`.

## The instruments, and one that had to be dropped

| instrument | what it reads | basis |
|---|---|---|
| `-Ztime-passes -Ztime-passes-format=json` | a boundary RSS as each named pass ends, so consecutive boundaries give one window per phase | measured, same process |
| `-Zinput-stats` | every expanded-AST and HIR node class as `count × size_of` in the running compiler | measured |
| `-Zmeta-stats` | the rmeta encoder's section bytes | measured (not a residency: the encoder frees its sections) |
| `wait4 ru_maxrss` + a 20 ms `VmRSS` sampler | the process peak and its curve | measured |
| `-Zself-profile` | an event per query | **dropped from the map**: see below |

`-Zself-profile` was in the first 1M arm and is not in the map, for a reason that is in the artifact:
at 1M it writes a **1,710 MB** profile file and costs **+1,901.6 MB of peak** (10,394.1 MB against
8,492.5 MB without it). A map measured with it is a map of a perturbed process. It is also not a
completeness witness: at every rung its inventory has **55 of the 57 pass names** and is missing
exactly `codegen_to_LLVM_IR` and `total` — `codegen_crate`, `LLVM_passes`, `serialize_dep_graph` and
`finish_ongoing_codegen` are all there — so a check against its inventory would report a boundary row
missing that the table has. `map.json` carries that count per rung. The arms hold both measurements:
`frontend` has the profiler, `frontend_no_profile` does not, and the map is built from the second —
which is also the pair the window repeatability is read from.

## The capture size that makes the table complete

A `-Ztime-passes` table at tier scale is not 200 KB. On the memory job's 4-thread runner the 500k
table is **20,334,402 B and 228,548 rows**, because lowering prints one `drop_ast` row per module;
the 4 MB head capture the tier case allows sees **44,947 rows and `codegen_rows_in_table: 0`**.
`capture-cut-500k.json` is that measurement, re-derived from the whole table the run kept
(`runs/20261205T081752Z-costs10x/artifacts/500k_time_passes/stderr_full_rep1.txt`, CI run
47497980635, `sha256 8089fd1c…`): the defect reproduces exactly, and the fix is to keep the whole
stderr as its own artifact rather than size a capture.

The artifact reports two counts, each carrying the pattern set it counts, so neither name can drift
into the other's meaning (D-13):

* **`codegen_rows_in_table`** — the map's set, the same name and the same meaning `map.json` carries
  per rung. The whole 500k table reads **4** of these, which is what the map's 500k rung reads.
* **`codegen_boundary_rows`** — only `codegen_crate` and `codegen_to_LLVM_IR`, the two rows this map
  reads a codegen window from. The whole table reads **2**.

The 4 MB capture reads **0** of both: it ends before codegen starts.

On the 2-thread runtime the map itself was measured on, lowering prints one `drop_ast` at the end
instead of one per module, so the whole 1M table is 14,505 B and 57 rows. The size of a complete
table is a property of the host's thread count — which is exactly why it cannot be sized in advance
and has to be kept whole.

Completeness is asserted in the artifact, not assumed. For every rung `map.json` carries:

* `rows_present` and `rows_in_file` — equal, or a row silently failed to parse;
* `codegen_rows_in_table` — the count of codegen-phase rows (`codegen_crate`, `codegen_to_LLVM_IR`,
  `LLVM_passes`, `finish_ongoing_codegen`, `codegen_module`; 4 at every rung, because nothing on this
  toolchain emits a `codegen_module` row), non-zero, so the table provably reached
  the boundary this map is about. `capture-cut-500k.json` counts the same set under the same name;
* `stderr_bytes` and `stderr_sha256` — the table is the whole stderr the process wrote, so no size
  cap decided what is in it;
* the full `pass_names` list, so a rung's inventory can be compared with another's.

That last check is the one that would have caught 500k's `codegen_rows_in_table: 0`: the 57 pass
names at 1M contain every name the 250k and 500k tables have. What is *not* here is a row count from
`-Zself-profile`, and that is a finding rather than an omission: the only second writer of that
inventory is missing exactly `codegen_to_LLVM_IR` and `total` at every rung — the first of which is a
boundary this map reads — and it costs 1.9 GB of peak, so it can neither confirm nor be paid for. Its
own event stream would also need measureme's `summarize` decoder, which is not in this toolchain.

## The map

Rows are MiB (kB/1024). `live at peak` marks the rows that are in the stack when the pre-codegen peak
is reached; the others are transients that are freed before it. `named class` marks the rows an
instrument attributes to object classes; the rest are measured windows whose composition no
instrument on this toolchain names, and they are listed as windows rather than dressed up as classes.
The 1M rung is measured on the Colab runtime; 250k and 500k are measured on the same runtime with the
same arm, so the slope is one series.

### 1,000,000 lines: pre-codegen peak 6093.5 MB (71.75% of this arm's 8492.5 MB peak; the plain build of the same tier peaks at 8393.9 MB)

#### The ledger (measured, telescopes to the peak)

| boundary (`pass`) | MB | window | Δ MB | its own growth | what the window holds |
|---|---:|---|---:|---:|---|
| process start | 32.5 |  |  |  | the floor every window grows from |
| `parse_crate` end | 34.2 | parse | +1.7 | +1.7 | source text, token streams, the source map's line tables |
| `macro_expand_crate` end | 1458.4 | expand | +1424.2 | +1419.4 | expanded AST: node structs, then container backing, attribute token text, source and names (`experiments/ast-window/` splits it) |
| `resolve_postprocess` end | 1806.3 | resolve | +347.9 | +0.0 | name resolution: def maps, imports, and the decoded std metadata it loads |
| `type_check_crate` start | 2161.8 | lower | +355.5 | +659.4 | HIR lowering, net: the AST is dropped module by module as HIR is built |
| `type_check_crate` end | 2821.1 | typeck | +659.4 | +659.4 | type checking: `Ty` interner, inference tables, `TypeckResults` |
| `MIR_borrow_checking` end | 4839.8 | mir | +2018.7 | +2018.7 | MIR build and borrow checking: bodies, CFGs, borrow sets |
| `misc_checking_3` end | 4941.1 | misc | +101.2 | +101.2 | lints, privacy, and the leftover analysis passes |
| `monomorphization_collector_graph_walk` end | 5935.5 | mono | +994.4 | +485.8 | monomorphisation collection: instances, symbol names, mono items |
| `partition_and_assert_distinct_symbols` end | 6093.5 | symbols | +158.1 | +146.7 | symbol table and CGU partition |
| `generate_crate_metadata` end | 5787.6 | metadata | -305.9 | +846.6 | rmeta encode: sections built, then freed |

#### The classes

| class | MB | share of pre-codegen peak | live at peak | named class | instrument | label |
|---|---:|---:|---|---|---|---|
| the rustc process itself: loader, argv, the driver's own allocations | 32.5 | 0.53% | yes | no | time-passes boundary at `parse_crate` start | measured |
| source text, token streams, the source map's line tables | 1.7 | 0.03% | yes | no | time-passes boundary window | measured |
| expanded AST -- nodes | 381.1 | 6.25% | yes | yes | -Zinput-stats: count x size_of over every AST node | measured |
| expanded AST -- the rest of the window: container and allocator backing 53.1-63.4%, source text 1.8%, interned identifier and attribute text 0.5%, attribute token streams 7.5-17.8% (1M composition, `experiments/ast-window/`) | 1043.1 | 17.12% | yes | no | expand window (time-passes) minus the AST node row | measured (difference of two measured readings); its split inside is `experiments/ast-window/`'s, not this directory's |
| name resolution: def maps, imports, and the decoded std metadata it loads | 347.9 | 5.71% | yes | no | time-passes boundary window | measured |
| HIR -- nodes | 487.1 | 7.99% | yes | yes | -Zinput-stats: count x size_of over every HIR node | measured |
| HIR -- storage the node count does not name, net of the AST freed in the same window | -131.6 | -2.16% | yes | no | lower window (time-passes) minus the HIR node row; a negative value means the AST freed here was larger than that storage, and the two cannot be separated further | measured (difference of two measured readings) |
| type checking: `Ty` interner, inference tables, `TypeckResults` | 659.4 | 10.82% | yes | no | time-passes boundary window | measured |
| MIR build and borrow checking: bodies, CFGs, borrow sets | 2018.7 | 33.13% | yes | no | time-passes boundary window | measured |
| lints, privacy, and the leftover analysis passes | 101.2 | 1.66% | yes | no | time-passes boundary window | measured |
| monomorphisation collection: instances, symbol names, mono items | 994.4 | 16.32% | yes | no | time-passes boundary window | measured |
| symbol table and CGU partition | 158.1 | 2.59% | yes | no | time-passes boundary window | measured |
| rmeta encode: sections built, then freed | -305.9 | -5.02% | no | no | time-passes boundary window | measured |

Rows live at the peak sum to 6093.6 MB against the 6093.5 MB peak: remainder -0.1 MB. Of the peak, 5225.4 MB is measured by phase but not by object class. The -305.9 MB of rows not live at the peak are transients freed before it.

The ledger telescopes: every window is a difference of two boundary readings of one process, and a
window that shrinks (the rmeta encoder's, `-305.9 MB` at 1M) is a measured free, not a gap. Rows live
at the peak sum to the peak with a rounding remainder only; the peak itself is `wait4`'s, from the
same tier's `rlib` arm.

**What the front end's 6 GB is, in one sentence:** a third of it (2,018.7 MB, 33.1%) is MIR build and
borrow checking, a quarter of it (1,424.2 MB, 23.4%) is the expanded AST of which only 381.1 MB is
node structs — the rest is the tree's own container and allocator backing, its attribute token text,
and the source and interned names resident beside it, per `experiments/ast-window/` — and
after those two, monomorphisation collection (994.4 MB, 16.3%) and type checking (659.4 MB, 10.8%) are
the only other windows above 250 MB — HIR is 487.1 MB of nodes inside a lowering window that nets to
355.5 MB because dropping the AST pays for most of it.

## Slope per class

MB per million lines, least squares through 250k/500k/1M on one host with one arm; `flat` means the
slope is under 1% of the 1M pre-codegen peak per MLOC. The held-out column fits the rungs below 1M and
prints what that fit says about 1M — an extrapolation's error is a property of the series, so it is
printed and never gated on.

| class | 250k | 500k | 1M | MB per MLOC | flat? | held-out top rung |
|---|---:|---:|---:|---:|---|---|
| the rustc process itself: loader, argv, the driver's own allocations | 32.5 | 32.5 | 32.5 | 0.0 | yes | 32.5 MB predicted, 32.5 measured (+0.00%) |
| source text, token streams, the source map's line tables | 1.7 | 1.7 | 1.7 | 0.0 | yes | 1.7 MB predicted, 1.7 measured (+0.00%) |
| expanded AST -- nodes | 95.2 | 190.6 | 381.1 | 381.2 | no | 381.4 MB predicted, 381.1 measured (-0.08%) |
| expanded AST -- the rest of the window: container and allocator backing 53.1-63.4%, source text 1.8%, interned identifier and attribute text 0.5%, attribute token streams 7.5-17.8% (1M composition, `experiments/ast-window/`) | 280.0 | 527.4 | 1043.1 | 1019.5 | no | 1022.2 MB predicted, 1043.1 measured (+2.04%) |
| name resolution: def maps, imports, and the decoded std metadata it loads | 91.3 | 178.1 | 347.9 | 341.8 | no | 351.7 MB predicted, 347.9 measured (-1.08%) |
| HIR -- nodes | 121.7 | 243.6 | 487.1 | 487.2 | no | 487.4 MB predicted, 487.1 measured (-0.06%) |
| HIR -- storage the node count does not name, net of the AST freed in the same window | -9.6 | -9.3 | -131.6 | -174.4 | no | -8.7 MB predicted, -131.6 measured (+1412.64%) |
| type checking: `Ty` interner, inference tables, `TypeckResults` | 179.9 | 284.6 | 659.4 | 655.1 | no | 494.0 MB predicted, 659.4 measured (+33.48%) |
| MIR build and borrow checking: bodies, CFGs, borrow sets | 483.0 | 1011.1 | 2018.7 | 2043.0 | no | 2067.3 MB predicted, 2018.7 measured (-2.35%) |
| lints, privacy, and the leftover analysis passes | 26.7 | 53.7 | 101.2 | 98.7 | no | 107.7 MB predicted, 101.2 measured (-6.04%) |
| monomorphisation collection: instances, symbol names, mono items | 260.3 | 505.6 | 994.4 | 978.6 | no | 996.2 MB predicted, 994.4 measured (-0.18%) |
| symbol table and CGU partition | 45.3 | 88.5 | 158.1 | 148.8 | no | 174.9 MB predicted, 158.1 measured (-9.61%) |
| rmeta encode: sections built, then freed | -53.7 | -137.7 | -305.9 | -336.3 | no | -305.7 MB predicted, -305.9 measured (+0.07%) |

Three things the series says that a single rung cannot.

**The two biggest classes are linear, and the slope is the class's identity.** The MIR window fits
483.0 / 1,011.1 / 2,018.7 MB with a held-out miss of −2.35% and a worst fit residual of 10.4 MB; the
AST's non-node storage fits 280.0 / 527.4 / 1,043.1 MB at held-out +2.04%. At 2,043 and 1,020 MB per
MLOC, those two are what a rewrite has to beat, and they behave like storage, not like phase
overhead.

**The typeck window is the one that breaks linearity.** 179.9 → 284.6 → 659.4 MB: a two-rung fit
predicts 494.0 MB for 1M and the measurement is +33.5% over it (worst fit residual 35.4 MB). That is
larger than the window's own repeatability — the same 1M rung measured with and without the profiler
moves this window by 125.3 MB — so it is a real superlinear turn between 500k and 1M, not noise, and
a slope taken from 250k→500k would have missed two thirds of it.

**Only two rows are flat:** the process floor (32.5 MB at every rung) and the parse window (1.7 MB).
Everything else in the front end is paid per line, so no fixed-cost saving moves the 6 GB. The HIR
storage row is a balance rather than a class — it is negative at every rung, meaning the AST freed
inside the lowering window is larger than the HIR storage the node count does not name — so its
"slope" column is not a slope and the row is read through its two neighbours, the HIR node row above
it and the AST residual far above that.

## What the flat store already covers

The store's own arenas for the same 1,000,000-line ingest are 91.57 MB reserved / 79.76 MB payload
on its path-per-node HIR basis and 71.05 MB reserved on its scaled one (`store-1m.json`, re-measured
at this head from the `memory` job's tier point); this table uses the first because it is the upper
bound, and it is rendered from that artifact and the rows above rather than typed in:

| front-end class | rustc at 1M (MB) | store row | store (MB) | rustc / store | what a rewrite must newly design |
|---|---:|---|---:|---:|---|
| the rustc process itself | 32.5 | none | -- | -- | the store's process is a separate program; this floor is rustc's |
| source text, token streams, the source map's line tables | 1.7 | `files_bytes`, `strings_bytes` | 5.38 | 0.3x | `files` holds the file table and `strings` the text; token streams are not held at all |
| expanded AST | 1424.2 | none | -- | -- | the expanded AST is a rustc front-end object; a flat store keeps no AST, so the rewrite must either stream the parse or give the AST its own row |
| name resolution | 347.9 | `def_index_bytes` | 14.0 | 24.8x | `def_index` holds defs, signatures and impl headers, with spans resolved through it |
| HIR lowering, net | 355.5 | `hir_arena_bytes` | 59.66 | 6.0x | HIR is the store's own row (`hir_arena_bytes`), but the lowering pass and its transient AST-drop envelope exist only in rustc |
| type checking | 659.4 | `type_arena_bytes`, `preds_bytes` | 3.41 | 193.4x | `types` + `predicates` cover the interned types and bounds; inference tables and `TypeckResults` are absent and must be designed as a per-body row |
| MIR build and borrow checking | 2018.7 | `body_arena_bytes` | 9.13 | 221.1x | `body_arena_bytes` covers MIR bodies as statements, locals and scopes; borrow sets and dataflow state are not stored |
| lints, privacy, and the leftover analysis passes | 101.2 | none | -- | -- | lint and privacy state is rustc's, and has no store row |
| monomorphisation collection | 994.4 | none | -- | -- | monomorphisation instances and symbol names are codegen-side state; nothing in the store models them |
| symbol table and CGU partition | 158.1 | none | -- | -- | CGU and symbol tables belong to the codegen phase a rewrite moves out of process |
| rmeta encode | -305.9 | none | -- | -- | decoded metadata has a store row; the encode buffers here are rustc's own and are freed before codegen starts |

Store totals for the same 1,000,000-line ingest: **91.57 MB reserved / 79.76 MB payload** on the path-per-node HIR basis this table uses, and **71.05 MB reserved** on the scaled (folded-path) basis; HIR row 59.66 MB over its own 3,261,385 counted nodes (18.3 B per node), bodies 9.13 MB over 104,526 bodies (87.0 B per body).

Read the ratio column as "how many times the store's row is thinner than rustc's residency for that
class", not as a per-object comparison: the store counts a folded path root per expression
(3,261,385 counted nodes) where `-Zinput-stats` counts every HIR node (10,112,036), so its 24.4 B per
counted node and rustc's 50.5 B per HIR node are different denominators and the whole-row ratio is the
honest one. One sentence per class is the last column: **covered** means the store has a row and the
work is re-encoding; **new design** means it has none and the rewrite has to invent one.

## Artifacts, and how to reproduce them

| file | what it is |
|---|---|
| `arms-250000.json`, `arms-500000.json`, `arms-1000000.json` | every arm at every rung: command, `ru_maxrss`, sampler peak, whole-stderr bytes and digest, the parsed pass table, the input-stats tables, the metadata sections |
| `map.json` | the ledger, the class rows, the slopes and the noise block — the artifact the README block above is rendered from |
| `store-1m.json` | the flat store's per-arena rows at 1M, with the CI run it came from |
| `../ast-window/split.json` | the 1M composition of this directory's expanded AST window; the residual row's label is rendered from it, and the build fails when the two windows disagree |
| `capture-cut-500k.json` | the whole 500k table against the same table cut to a 4 MB capture |
| `scripts/arms.py` | runs the three arms on one rendered tier and writes one JSON |
| `scripts/map.py` | reduces the arms into `map.json`; `--check` re-derives and diffs it |
| `scripts/capture_cut.py` | re-derives the capture control from a whole table |
| `reproduce.sh` | renders the tiers, checks each tree digest (**exit 2 on a mismatch**), runs the arms, rebuilds the map |

```bash
./reproduce.sh                        # 250k, 500k, 1M; needs ~9.5 GB free for the 1M arm
TIERS="250000 500000" ./reproduce.sh  # what a 7.7 GB box can hold
./busty selftest                      # re-derives map.json and the block above
```

The fixture is the repository's own generator at seed 20261203, fanout 8, leaf_items 8: 250,000
lines / 2,144 files / `a44cd17a…`, 500,000 / 4,287 / `7ce42942…`, 1,000,000 / 8,570 / `cc9105bc…`.
The 1M digest is the one `experiments/1m-baseline/` recorded, so this map and that baseline measured
the same bytes.

**Not here:** `codegen_crate` and the LLVM work after it (BUST-47), the store's own process peak
(another thread), any attribution inside the MIR and typeck windows beyond what `-Zinput-stats`
names, and any number taken from a table that stopped before codegen.

[BUST-47]: https://github.com/kridaydave/bustycom/pulls
