# mir-split — the MIR window's two halves

The front-end map's largest window before codegen is `MIR_borrow_checking`: **2,018.7 MB** at
1,000,000 lines, 33.1% of the 6,093.5 MB pre-codegen peak (`experiments/frontend-1m`). Two
different problems live inside that one number, and a rewrite treats them differently:

* the MIR **bodies** are compiler state that every later phase reads — monomorphisation, drop
  elaboration, codegen — so something has to hold them;
* the borrow checker's **per-function state** — region graph, constraints, dataflow bitmaps — is
  also per function, but it is only needed until that function has been checked.

No instrument on rustc 1.96.1 separates them. The pass table reports one window for both,
`-Zself-profile` does not record at tier scale, and there is no arena counter for either. The
candidate flags were tried rather than assumed, one per row in the block below: `-Zunpretty=mir`
runs the whole window (it reports a borrow error) and then prints its output; `-Zalways-encode-mir`
keeps MIR in the metadata *after* the window; `-Zdump-mir` and `-Znll-facts` write the state to
disk rather than away from memory; `-Zpolonius=next` substitutes a different borrow-check state;
`-Zno-analysis` removes the window's opening boundary too. None of them measures one half.

## Method: separate by construction

1. **One crate, two shapes.** `scripts/gen_shape.py` writes a module tree of N bodies with M
   statements each. Every statement is one call. In the `loan` shape the body lends `&m`; in the
   `noloan` shape the same call takes `m` by value (`Mark` is `Copy`). Same arithmetic, same
   result, same type: the reference is the only difference.
2. **Counted, not assumed.** `scripts/mir_count.py` dumps MIR with `-Zunpretty=mir` for a 64- and
   a 128-body crate of the same shape and takes the difference, so a body's MIR statements, basic
   blocks and text bytes are measured per body. The two shapes have identical block counts and
   differ by exactly one MIR statement per source statement — the borrow operand — which is the
   correction the contrast table prices.
3. **Crossed, not assumed linear.** Each rung sweeps the body count at fixed statements per body,
   the statements per body at a fixed body count, and cells that hold the total statement count
   constant while the ratio moves.
4. **Then on the crate the map measured.** The sweep's bodies are the experimenter's; the tier's
   are not. So `harness/core/fixture.py` grew a `loans=False` switch that generates the repository's
   own tier fixture with every `&m` in its item template replaced by a by-value copy of a `Copy`
   marker — same items, same statements, same arithmetic, references only. The two renders of the
   250,000-line tier are the split's primary measurement (`scripts/tier_probe.py`); the default
   `loans=True` path is byte-identical to the committed fixture, verified against the recorded tree
   digest `a44cd17a…`.
5. **Everything named.** The tier's window comes from the front-end map's own ledger and the store's
   body rows from its own ingest; `split.json` names both under `inputs`.

Every cell records its host, its `noise.level` and whether its differences are claimable
(`can_claim_differences`). All of them were measured on the device — 2 cores, 4 threads, 7.7 GB — one arm at a
time: the 250k rung peaks at 2,584 MB and the 500k rung at 2,554 MB, and the 500k rung's 52,000-body
pair was dropped rather than measured because the next-largest cell predicts a 5,108 MB peak, over
the 4,500 MB cap. The artifact names that pair.

A *window* here is `MIR_borrow_checking`'s end boundary minus `type_check_crate`'s end boundary,
both read from the same rep of the same process: never one rep's boundary against another's, and
never a peak minus a boundary (the map's standing rule — `time-passes` prints a pass's RSS when it
*ends*).

<!-- mir-split:rendered from split.json by experiments/mir-split/scripts/split.py; re-derived and compared by `split.py --check` -->
### The sweep, cell by cell

`window` is `MIR_borrow_checking`'s end reading minus `type_check_crate`'s end reading, both from the same rep of the same process (kB/1024 = MB). `MIR stmts/body` is counted from a `-Zunpretty=mir` dump of the same shape, not from the source.

| rung | cell | MIR stmts/body | window MB | kB/body | rep spread | noise.level | can_claim_differences |
|---|---|---:|---:|---:|---:|---|---|
| 100k | `loan-1250x6` | 29.0 | 26.8 | 22.0 | 0.07% | busy | false |
| 100k | `loan-1250x48` | 197.0 | 126.6 | 103.7 | 0.07% | busy | false |
| 100k | `loan-2500x6` | 29.0 | 39.3 | 16.1 | 0.04% | busy | false |
| 100k | `loan-2500x24` | 101.0 | 82.7 | 33.9 | 0.02% | busy | false |
| 100k | `loan-2500x96` | 389.0 | 491.0 | 201.1 | 1.11% | busy | false |
| 100k | `loan-5000x6` | 29.0 | 68.3 | 14.0 | 0.02% | busy | false |
| 100k | `loan-5000x12` | 53.0 | 93.3 | 19.1 | 0.01% | busy | false |
| 100k | `heavy-loan-10000x6` | 47.0 | 376.9 | 38.6 | 0.04% | busy | false |
| 100k | `loan-10000x6` | 29.0 | 121.4 | 12.4 | 0.04% | busy | false |
| 100k | `noloan-1250x6` | 23.0 | 20.5 | 16.8 | 0.08% | busy | false |
| 100k | `noloan-1250x48` | 149.0 | 87.8 | 71.9 | 0.85% | busy | false |
| 100k | `noloan-2500x6` | 23.0 | 26.8 | 11.0 | 0.33% | busy | false |
| 100k | `noloan-2500x24` | 77.0 | 50.0 | 20.5 | 0.02% | busy | false |
| 100k | `noloan-2500x96` | 293.0 | 336.5 | 137.8 | 0.02% | busy | false |
| 100k | `noloan-5000x6` | 23.0 | 44.0 | 9.00 | 0.00% | busy | false |
| 100k | `noloan-5000x12` | 41.0 | 61.9 | 12.7 | 0.11% | busy | false |
| 100k | `heavy-noloan-10000x6` | 41.0 | 314.7 | 32.2 | 0.01% | busy | false |
| 100k | `noloan-10000x6` | 23.0 | 71.2 | 7.30 | 0.05% | busy | false |
| 250k | `loan-3250x6` | 29.0 | 46.7 | 14.7 | 0.43% | busy | false |
| 250k | `loan-3250x48` | 197.0 | 332.7 | 104.8 | 0.02% | busy | false |
| 250k | `loan-6500x6` | 29.0 | 82.1 | 12.9 | 0.32% | busy | false |
| 250k | `loan-6500x24` | 101.0 | 193.2 | 30.4 | 0.14% | busy | false |
| 250k | `loan-13000x6` | 29.0 | 149.5 | 11.8 | 0.02% | busy | false |
| 250k | `loan-13000x12` | 53.0 | 217.1 | 17.1 | 0.04% | busy | false |
| 250k | `heavy-loan-26000x6` | 47.0 | 1061.7 | 41.8 | 3.83% | busy | false |
| 250k | `loan-26000x6` | 29.0 | 283.5 | 11.2 | 0.02% | busy | false |
| 250k | `noloan-3250x6` | 23.0 | 30.2 | 9.50 | 0.04% | busy | false |
| 250k | `noloan-3250x48` | 149.0 | 255.4 | 80.5 | 0.06% | busy | false |
| 250k | `noloan-6500x6` | 23.0 | 49.5 | 7.80 | 0.14% | busy | false |
| 250k | `noloan-6500x24` | 77.0 | 108.8 | 17.1 | 0.17% | busy | false |
| 250k | `noloan-13000x6` | 23.0 | 84.2 | 6.60 | 0.19% | busy | false |
| 250k | `noloan-13000x12` | 41.0 | 135.9 | 10.7 | 0.03% | busy | false |
| 250k | `heavy-noloan-26000x6` | 41.0 | 826.8 | 32.6 | 3.25% | busy | false |
| 250k | `noloan-26000x6` | 23.0 | 153.6 | 6.00 | 0.00% | busy | false |
| 500k | `loan-6500x6` | 29.0 | 82.3 | 13.0 | 0.01% | busy | false |
| 500k | `loan-6500x48` | 197.0 | 382.2 | 60.2 | 0.59% | busy | false |
| 500k | `loan-13000x6` | 29.0 | 149.4 | 11.8 | 0.09% | busy | false |
| 500k | `loan-13000x24` | 101.0 | 373.7 | 29.4 | 0.06% | busy | false |
| 500k | `heavy-loan-26000x6` | 47.0 | 1056.1 | 41.6 | 0.65% | busy | false |
| 500k | `loan-26000x6` | 29.0 | 283.6 | 11.2 | 0.14% | busy | false |
| 500k | `loan-26000x12` | 53.0 | 415.7 | 16.4 | 0.00% | busy | false |
| 500k | `noloan-6500x6` | 23.0 | 49.6 | 7.80 | 0.09% | busy | false |
| 500k | `noloan-6500x48` | 149.0 | 429.9 | 67.7 | 1.91% | busy | false |
| 500k | `noloan-13000x6` | 23.0 | 84.3 | 6.60 | 0.07% | busy | false |
| 500k | `noloan-13000x24` | 77.0 | 204.9 | 16.1 | 0.09% | busy | false |
| 500k | `heavy-noloan-26000x6` | 41.0 | 835.1 | 32.9 | 0.09% | busy | false |
| 500k | `noloan-26000x6` | 23.0 | 153.6 | 6.10 | 0.09% | busy | false |
| 500k | `noloan-26000x12` | 41.0 | 252.4 | 9.90 | 0.20% | busy | false |

Host, per rung: every cell above was measured on the same machine and the field is on every cell in the artifact.

| rung | host | threads | memory MB | cells | cells claimable |
|---|---|---:|---:|---:|---:|
| 100k | poopmachine | 4 | 7725 | 18 | 0 |
| 250k | poopmachine | 4 | 7725 | 16 | 0 |
| 500k | poopmachine | 4 | 7725 | 14 | 0 |

Cells dropped rather than measured — a partial split with its denominator named:

* 500k `loan-52000x6`: the next-largest measured cell predicts a peak over the 4500 MB cap (predicted 5107.6 MB).
* 500k `noloan-52000x6`: the next-largest measured cell predicts a peak over the 4500 MB cap (predicted 5107.6 MB).

### Rates

The body sweep at `M=6` (the tier's own density) and the statement sweep at the rung's fixed body count. The statement sweep is not linear — the per-body cost turns up with body size — so its marginal is read between the two smallest `M` cells and never from a straight line through the whole sweep; the whole sweep is printed so the turn is visible.

| rung | shape | anchor kB/body | N-sweep slope kB/body | N-sweep residual | marginal kB/source stmt (M 6-24) | kB per MIR stmt | per-body at M=24, 96 |
|---|---|---:|---:|---|---:|---:|---|
| 100k | loan | 12.4 | 11.1 | +0.8%, -2.1%, +1.3%, -0.2% | 0.99 | 0.25 | 33.9, 201.1 |
| 100k | noloan | 7.29 | 5.99 | -0.1%, -3.6%, +3.6%, -0.7% | 0.53 | 0.18 | 20.5, 137.8 |
| 250k | loan | 11.2 | 10.6 | -2.0%, +0.9%, +0.4%, -0.1% | 0.97 | 0.24 | 30.4 |
| 250k | noloan | 6.05 | 5.52 | -3.1%, +1.7%, +0.6%, -0.2% | 0.52 | 0.17 | 17.1 |
| 500k | loan | 11.2 | 10.6 | +0.0%, -0.0%, +0.0% | 0.98 | 0.24 | 29.4 |
| 500k | noloan | 6.05 | 5.46 | -0.1%, +0.1%, -0.0% | 0.53 | 0.18 | 16.1 |

### The loan contrast

The same crate in both shapes differs by one thing: whether the body lends `&m`. `correction` is the one MIR statement a borrow itself adds (counted per body from the dump, times the body count) priced at the noloan shape's marginal statement cost; what remains is borrow-check state.

| rung | cell | loan MB | noloan MB | delta MB | delta % | correction MB | borrow MB | borrow kB/body | noise floor kB | clears |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| 100k | `loan-1250x6` | 26.8 | 20.5 | 6.30 | 23.5% | 1.30 | 5.00 | 4.12 | 20 | yes |
| 100k | `loan-1250x48` | 126.6 | 87.8 | 38.8 | 30.7% | 10.3 | 28.5 | 23.4 | 760 | yes |
| 100k | `loan-2500x6` | 39.3 | 26.8 | 12.5 | 31.8% | 2.60 | 9.90 | 4.07 | 92 | yes |
| 100k | `loan-2500x24` | 82.7 | 50.0 | 32.6 | 39.5% | 10.3 | 22.3 | 9.15 | 16 | yes |
| 100k | `loan-2500x96` | 491.0 | 336.5 | 154.5 | 31.5% | 41.2 | 113.3 | 46.4 | 5584 | yes |
| 100k | `loan-5000x6` | 68.3 | 44.0 | 24.3 | 35.5% | 5.20 | 19.1 | 3.91 | 12 | yes |
| 100k | `loan-5000x12` | 93.3 | 61.9 | 31.4 | 33.7% | 10.3 | 21.1 | 4.33 | 68 | yes |
| 100k | `heavy-loan-10000x6` | 376.9 | 314.7 | 62.2 | 16.5% | 10.3 | 51.9 | 5.32 | 136 | yes |
| 100k | `loan-10000x6` | 121.4 | 71.2 | 50.3 | 41.4% | 10.3 | 40.0 | 4.09 | 44 | yes |
| 250k | `loan-3250x6` | 46.7 | 30.2 | 16.4 | 35.2% | 3.30 | 13.2 | 4.14 | 204 | yes |
| 250k | `loan-3250x48` | 332.7 | 255.4 | 77.3 | 23.2% | 26.4 | 51.0 | 16.1 | 152 | yes |
| 250k | `loan-6500x6` | 82.1 | 49.5 | 32.6 | 39.7% | 6.60 | 26.0 | 4.10 | 268 | yes |
| 250k | `loan-6500x24` | 193.2 | 108.8 | 84.4 | 43.7% | 26.4 | 58.0 | 9.14 | 276 | yes |
| 250k | `loan-13000x6` | 149.5 | 84.2 | 65.2 | 43.6% | 13.2 | 52.0 | 4.10 | 164 | yes |
| 250k | `loan-13000x12` | 217.1 | 135.9 | 81.2 | 37.4% | 26.4 | 54.9 | 4.32 | 84 | yes |
| 250k | `heavy-loan-26000x6` | 1061.7 | 826.8 | 234.9 | 22.1% | 26.4 | 208.5 | 8.21 | 41684 | yes |
| 250k | `loan-26000x6` | 283.5 | 153.6 | 129.9 | 45.8% | 26.4 | 103.6 | 4.08 | 48 | yes |
| 500k | `loan-6500x6` | 82.3 | 49.6 | 32.7 | 39.7% | 6.70 | 26.0 | 4.10 | 48 | yes |
| 500k | `loan-6500x48` | 382.2 | 429.9 | -47.8 | -12.5% | 53.6 | -101.4 | -16.0 | 8392 | **no, wrong sign** |
| 500k | `loan-13000x6` | 149.4 | 84.3 | 65.0 | 43.5% | 13.4 | 51.6 | 4.07 | 144 | yes |
| 500k | `loan-13000x24` | 373.7 | 204.9 | 168.8 | 45.2% | 53.6 | 115.1 | 9.07 | 240 | yes |
| 500k | `heavy-loan-26000x6` | 1056.1 | 835.1 | 221.0 | 20.9% | 26.8 | 194.2 | 7.65 | 7020 | yes |
| 500k | `loan-26000x6` | 283.6 | 153.6 | 130.0 | 45.8% | 26.8 | 103.2 | 4.06 | 408 | yes |
| 500k | `loan-26000x12` | 415.7 | 252.4 | 163.3 | 39.3% | 53.6 | 109.6 | 4.32 | 512 | yes |

### The crossing

Cells held at a constant total statement count while bodies and statements per body move in opposite directions, against the two-term model fitted on the sweep cells only (`window = a + p*N + q*N*MIR stmts`).

| rung | cell | measured MB | model MB | residual |
|---|---|---:|---:|---:|
| 100k | `loan-1250x48` | 126.6 | 120.0 | 5.50% |
| 100k | `loan-5000x12` | 93.3 | 120.9 | -22.8% |
| 100k | `noloan-1250x48` | 87.8 | 82.8 | 6.03% |
| 100k | `noloan-5000x12` | 61.9 | 78.1 | -20.8% |
| 250k | `loan-3250x48` | 332.7 | 178.1 | 86.9% |
| 250k | `loan-13000x12` | 217.1 | 223.4 | -2.81% |
| 250k | `noloan-3250x48` | 255.4 | 101.3 | 152.2% |
| 250k | `noloan-13000x12` | 135.9 | 123.8 | 9.77% |
| 500k | `loan-6500x48` | 382.2 | 343.9 | 11.1% |
| 500k | `loan-26000x12` | 415.7 | 433.1 | -4.03% |
| 500k | `noloan-6500x48` | 429.9 | 190.3 | 125.9% |
| 500k | `noloan-26000x12` | 252.4 | 234.1 | 7.85% |

### The split, on the tier's own fixture

The repository's own tier fixture at 250000 lines, generated twice — as it is, and with every `&m` in the item template replaced by a by-value copy of a `Copy` marker (`harness/core/fixture.py`, `loans=False`; the loans-on tree is the recorded digest a44cd17a635f). Same items, same statements, same arithmetic; the references are the only difference.

| the tier fixture at 250000 lines | MB | share of the window |
|---|---:|---:|
| window, items borrowing `&m` | 403.4 | 100.0% |
| window, items passing `m` by value | 393.3 | 97.5% |
| borrow-check state, **upper bound**: the raw delta | 10.1 | 2.50% |
| of that, the borrows' own MIR statements | 6.90 | 1.70% |
| borrow-check state, **estimate**: the delta minus them | 3.30 | 0.80% |
| **MIR bodies**: at least | **393.3** | **at least 97.5%** |

34141 bodies counted from the dump (the store's own ingest counts 26132 for this fixture's rung: it does not count derived `clone` bodies or the module `run`s), 12.1 kB per body. The delta is 10.1 MB against a rep spread of 9.00 MB on the two cells — it clears its own floor 1.13 times, so it is a small effect measured at the edge, not a large one.

The front-end map's own 250k window is 483.0 MB for the same crate, so this measurement sits -79.6 MB (-16.5%) from it — the map's arm ran on a Colab host with the profiler's neighbours, this one on the device.

| at 1M, the share applied to the 2018.7 MB window | MB | |
|---|---:|---|
| MIR bodies | 1968.2 | 97.5% |
| borrow-check state | 50.5 | 2.50% |

The 1M row is a share transfer, not a measurement at 1M: the split was measured at 250000 lines and the window at 1M is the map's. The sweep below is what supports carrying a share across scales — the anchor per-body rate moves 0.00% between the highest two rungs.

### The split, from the construction

The same two halves from the synthetic sweep, at its own body weights: a lean body (one call per statement) and a heavy body (a `Cell` construction per statement). This is the mechanism, not the published split — its bodies are not the tier's, so its total lands where its weights put it.

| construction | MB | kB/body | share of its own window |
|---|---:|---:|---:|
| MIR bodies | 858.4 | 33.6 | 80.5% |
| borrow-check state | 208.3 | 8.16 | 19.5% |
| total | 1066.7 | 41.8 | 100.0% |

Read at the 26000-body heavy cell of the 250k rung (the tier's own body count at 250000 lines is 26132), no fit and no extrapolation in N. From the N-sweep slope instead of the anchor cell: bodies 167.4 MB, borrow 103.9 MB.

**The share moves with the body.** Borrow state is ~0.7 kB per reference and each body also pays a fixed region-graph cost, while a body's MIR costs tens of kB per body once it carries real work. A lean body (one loan per statement, 29 MIR statements) is 36.5% borrow state; a heavy one (47 MIR statements) is 19.5%; the tier fixture's own bodies, with ~1.6 references each over ~52 MIR statements, are 0.80%.

### What a rewrite removes

At 1M the window is at least 1968.2 MB of bodies and at most 50.5 MB of borrow-check state (97.5% / 2.50%), from the bound measured on the tier's own fixture at 250000 lines. The flat store's body rows for that same fixture are **9.13 MB** (`store-1m.json`: `body_arena_bytes` 9129628 over 104526 bodies).

**(a) MIR stored per function in the flat store and read on demand.** The 1968.2 MB of body residency becomes the store's 9.13 MB of rows plus one function's working set (12.1 kB at the tier's own weight): **removes 1959.1 MB, 97.0% of the window** — if the rows replace the bodies rather than sit beside them, which is a design decision this measurement does not make.

**(b) borrow-check state not retained past its function's check.** **Removes at least 16.1 MB and at most 50.5 MB, 0.80-2.50% of the window.** The lower end prices the MIR statements the marker references materialise; the upper end is the raw window difference, all of the state those references create. The temporary reborrows inside `Cell::total` are in both arms and are not separated, so the *whole* borrow-check half is larger than either end by an amount this measurement does not resolve — and even the upper end is two orders of magnitude smaller than the body half.

**(c) both.** **Removes at least 2009.6 MB, 99.5% of the window.** The design sentence this measurement supports: at the tier's own density the MIR window is body storage — at least 97.5% of it — so a rewrite that keeps bodies in the flat store and reads them on demand removes nearly all of it, and dropping borrow-check state per function is worth at most a few percent. The construction says why that share is not a constant: a body that borrows on every statement pays 20-36% of its window in borrow state, and real bodies do not borrow that often.

### Flags tried

Same crate, one flag each. A split would be a flag that makes the window measure one half without the other.

| flag | ran | window kB | delta kB | what it does |
|---|---|---:|---:|---|
| `baseline` | yes | 39276 | 0 | no extra flag: the measurement's own control |
| `always-encode-mir` | yes | 39288 | 12 | keep the MIR of every function in the crate metadata, i.e. past borrow checking |
| `dump-mir-all` | yes | 54548 | 15272 | write every body's MIR at every pass to disk; keeps MIR, adds I/O |
| `nll-facts` | yes | 40872 | 1596 | dump the NLL borrowck facts (the borrow-check state's inputs) to disk |
| `polonius-next` | yes | 40592 | 1316 | the datalog borrow checker: a different borrow-check state, not a split |
| `mir-opt-level-0` | yes | 39324 | 48 | no MIR optimisation passes; they run after this window, not inside it |
| `no-analysis` | yes | -- | -- | skip type checking and analysis: the window's opening boundary disappears |
| `unpretty-mir` | yes | 39320 | 44 | print MIR after analysis; it runs the whole window and prints its output |

### Noise

* 100k: level **busy**, widest rep spread 1.11%, noise floor 5.45 MB — every delta prints whether it clears the floor of the two cells it compares.
* 250k: level **busy**, widest rep spread 3.83%, noise floor 40.7 MB — every delta prints whether it clears the floor of the two cells it compares.
* 500k: level **busy**, widest rep spread 1.91%, noise floor 8.20 MB — every delta prints whether it clears the floor of the two cells it compares.
<!-- /mir-split -->

## What is not here

* **No 1,000,000-line arm.** The split is measured at 250,000 lines on the tier's own fixture, and
  the 1M row is that share applied to the map's 1M window — a labelled share transfer, not a
  measurement at 1M.
* **No separation of the temporary reborrows.** `Cell::total` takes `&self`, so every arm keeps
  those borrows; the borrow half published here is the state the crate's own marker references
  create, and the rest is a named residual.
* **No claim that a flag splits the window.** The flag table is the evidence for the opposite: each
  candidate either runs the whole window, or writes the state to disk, or removes its opening
  boundary.
* **No wall time.** Recorded in the cells, never claimed.
* **No codegen.** The window ends where `misc_checking_3` begins; codegen's own residency is
  BUST-47's.

## Artifacts

| file | what it is |
|---|---|
| `cells-100k.json`, `cells-250k.json`, `cells-500k.json` | every cell at that rung: the generated tree's digest and size, every rep's command, `ru_maxrss`, sampler peak, whole stderr digest, the complete pass table, and the window read from it |
| `cells-tier-250k.json` | the tier's own fixture at 250,000 lines, generated with and without its marker references: both windows, every rep, the per-item MIR counts from real dumps |
| `flags.json` | the flag probe: one row per candidate flag, its window reading and delta |
| `split.json` | the rates, the contrast, the crossing check, the application and the noise block — the artifact the block above is rendered from |
| `scripts/gen_shape.py` | the two-shape crate generator (deterministic; prints its tree digest) |
| `scripts/mir_count.py` | per-body MIR statement/block/byte counts from a real dump |
| `scripts/arms.py` | one cell's reps, measured with the front-end map's own instrument |
| `scripts/sweep.py` | one rung's grid |
| `scripts/flag_probe.py` | the second witness: every candidate flag on one crate |
| `scripts/tier_probe.py` | the tier's own fixture in both shapes, and its per-item MIR counts |
| `scripts/split.py` | the reducer; `--check` re-derives and diffs the block above |
| `reproduce.sh` | renders every rung, checks each tree digest (**exit 2 on a mismatch**), runs the sweep, rebuilds the split |

```bash
./reproduce.sh                       # 100k, 250k, 500k
RUNGS="100k 250k" ./reproduce.sh     # what a 7.7 GB box can hold
./busty selftest                     # re-derives split.json and the block above
```

`harness/tests/test_mir_split.py` is the check: it re-derives `split.json` from the committed
cells, re-renders the block, and fails if one published number, one cell window or one rung moves
without the other.
