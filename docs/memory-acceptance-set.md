# The acceptance set: which rows the 10x claim is graded on

The claim is "10x lower peak memory than `rustc`, uniformly, no exceptions". A ratio
is meaningless without saying **which rung**, **which shape**, **which host class**
and **which basis** — an empty program is 8.36x on this host, and a rung that links a
binary cannot reach 10x on the whole-tree basis at all, because `cc`/`ld` are the
host's and not the compiler's. This page is the set. If a row is not here, no number
taken on it is a claim about the compiler.

Everything below is enforced by `scripts/check_bar.py`, run by the `memory` job on the
`GRADED_RUNNER` (`ubuntu-24.04`). The tables in that file are the machine-readable
form of this page; `tests` in `scripts/test_check_bar.py` hold the two in step.

## The basis

**`own`** — the compiler process's page-table resident peak (`smaps_rollup` `Rss`),
paired rep to rep against `rustc` on the same input in the same session. The whole
tree is recorded beside it (`ratio`, and each row's `tree_ten_x`) and is never
asserted, because on a link rung it is the linker's number: `hello`'s tree is 7.04x
with 9.8 MB of `cc`/`collect2`/`ld` in it on one host and 5.43x with 14.9 MB on
another. `VmHWM` is carried beside the page peak and is not judged.

A ratio is only read when the run's own noise reading, taken **before** the sweep,
says `quiet`, and only when its paired difference clears the instrument's floor.

## The rows

Every row is a single-file compile of one source path, both arms, identical argv.
`--reps` is per arm.

| row | shape | lines | walked by | reps | class |
|---|---|---:|---|---:|---|
| `bin:hello` | hand-written bin | 3 | every pull request | 10 | **bar** |
| `bin:workload` | hand-written bin | 18 | every pull request | 10 | **bar** (own only; its tree carries the linker) |
| `tier:10k` | fanout, module tree ×8 | 10,000 | every pull request | 10 | **bar** |
| `portable:2k` | flat, one module per 8 items | 2,110 | every pull request | 10 | **bar** |
| `portable:20k` | flat | 21,068 | every pull request | 10 | **ratchet** (9.70x, recorded below the bar) |
| `crate:unicode-ident` | **real crate**, 1.0.27 | 976 | nightly, dispatch, `heavy` | 3 | **ratchet** |
| `tier:200k` | fanout | 200,000 | nightly, dispatch, `heavy` | 3 | **bar** |
| `portable:200k` | flat | 211,543 | nightly, dispatch, `heavy` | 3 | **ratchet** |

**Bar** rows are the merge block: a reading under 10x on the own basis is a red run and
a blocked landing. A bar row whose *reading* meets the bar while its own spread crosses
it is `short`: printed with the spread, nothing merges on it, and a reading under the
bar is what fails it, not one rep — `bin:hello` and `portable:2k` read this way, because
their spread is the host's reclamation of the compiler's own file-backed text and not a
branch the tree takes (BUST-905: identical arm counts and identical bytes in both
modes). **Ratchet** rows — the class `SHORT_START` in `scripts/check_bar.py` calls a
*start* — are priced from a reading recorded below the bar: every run measures them,
every run prints the shortfall from the bar beside them, and a run fails when one falls
below its recorded start by more than that run can resolve. `short` is a verdict in its own right —
nothing prints "every priced rung clears 10x" over a short row — and it is not a pass.

A row a lane did not walk is reported **skipped, not passed**, by name and rung. A row
that is refused by `bustc` is data on its row with the first diagnostic that stopped
it: it is not a ratio and never a zero.

## The host class

A ratio carries the machine it was taken on. The graded class is the GitHub-hosted
`ubuntu-24.04` four-vCPU runner the `memory` job runs on (`GRADED_RUNNER` in
`.github/workflows/busty.yml`), against the rustc `compiler/rust-toolchain.toml`
pins — the `head_to_head.py` `rustc` arm runs with `cwd=compiler/` so it resolves to
that pin and not to whatever is first on `PATH`. The same rung reads ~10.1x against
rustc 1.96.1 at ~84 MB and ~12.5x against 1.99.0 at ~116 MB.

### The ratchet's rule, in one place

A row below the bar is:

1. **measured on every run**, like any other row — a row that cannot be measured is a
   failure, not an absence;
2. **printed with its shortfall from the bar** in words, on the row and in the note;
3. **failed only on a regression** — a reading below its recorded start by more than the
   run's own observed spread resolves;
4. **unverified, never compared**, on a host class or reference compiler it has no start
   for: the row is still measured and printed, and the note names the classes it saw;
5. **retired when it clears the bar on every rep** — the run says so and the entry is
   deleted, after which the row is priced absolutely like the rest. A row that clears
   the bar on its reading while its spread still crosses it keeps its entry: retiring
   there would price a coin flip absolutely.

And the summary line **cannot read "every priced rung clears 10x" over one**: it names
the short rows and says nothing there passes on a short row. That sentence is the whole
guarantee — a green lane that says "every priced rung clears 10x" while a 6.7x row sits
in it is the failure this class exists to prevent.

### The starts

A start is a reading on **one host class**, and a row carries one per class it has been
read on; a run is compared only with the start whose class, thread count and reference
rustc all match. The three below were taken on a two-thread AMD EPYC cloud box
(`cox.local`, kernel 6.1.158+, `transparent_hugepage` `madvise`), host `quiet` before the
sweep, and each names the build it was read from:

| row | bustc own | rustc own | ratio | spread | misses 10x by |
|---|---:|---:|---:|---|---:|
| `crate:unicode-ident` | 13,596 kB | 92,616 kB | **6.74x** | 6.30–6.87x | 5,855 kB |
| `portable:200k` | 71,580 kB | 668,088 kB | **9.33x** | 9.32–9.33x | 5,140 kB |
| `portable:20k` | 14,792 kB | 143,430 kB | **9.70x** | 8.92–10.31x | 1,799 kB |

The first two were taken with release `md5 ba92a5860ee9e58723f88f2cdafb827d` at the merge
of `c6c16f9` into the coverage branch (manifest head `5ae9d36f`, 810 sources,
`sources.sha256 6da016906a2f2b8c`), 18 Dec, 3 interleaved reps + 1 warmup.
`portable:20k`'s was taken with release `md5 46d022e5507b2e57355a3bd1fdba1737` at head
`18458a69f11559b2f8612c6281606d07535a933e` (822 sources), 19 Dec, **40 interleaved reps +
1 warmup with an A/A in the same session**.

`portable:20k` is the row the mode was found on: it reads two stable resident sets 1.5 MB
apart on one binary — 13.0 and 14.6 MB of page for the same 21,068 lines — and in both
the compiler executes the same 29,887 expressions, 4,608 method calls and 512 module
renders and writes byte-identical output. What moves is how much of its own clean
file-backed text the kernel leaves resident to the sampled peak (0–288 pages,
`majflt = 0`); a start is the right price for such a row, and the recorded reading is the
floor a fall is measured against.

The same session read `tier:200k` at **15.76x** [15.57–15.88] — 122,812 kB against
1,935,868 kB — which clears the bar and is therefore a bar row, asserted absolutely.

At the smallest rung the reference arm itself is the loud one: `rustc`'s page peak on
`unicode-ident` ranged 85,332–93,424 kB (8 MB) over three reps, which is why that row's
ratio spans 0.57x. It is a row for a ratchet, not for a tenth of a decimal place.

Read on any **other** class, both rows are still measured and printed, and the ratchet
says *unverified* rather than comparing across machines. Recording a class's start is
one run of that lane: `scripts/check_bar.py --cover all --text` prints the rows, and
its `memory/bar/head-to-head.json` carries the kB both arms read. **Retiring a row
from this table** is what reaching 10x does: delete the entry and it is priced
absolutely like the rest.

## What the set licenses, and what it does not

Licensed: **10x on the own basis, dev profile, one pinned toolchain, single-file lib
compiles on the rows above**, and below 10x on the two ratchet rows, which are work
items and not footnotes. That is the honest sentence today, and it is a narrower
sentence than "uniformly 10x".

Not licensed, and each named because it was claimed before:

- **Any claim on the whole-tree basis.** A link rung's ceiling is arithmetic: `hello`
  reads 6.1x there and the ceiling with a zero-byte compiler is 9.09x.
- **`tier:500k` and `tier:1m`.** Defined in `fixtures/tiers.json` and measured by
  `experiments/denominator`, but `bustc`'s peak at that size has never been taken here
  (5 GB and 10 GB of `rustc`), so no row prices them.
- **`bench/app` and `bench/mid`.** Their entry points need their own library built
  first; `scripts/cargo_plumbing.py` prices those through cargo instead.
- **Speed.** No lane here measures wall time on a large crate, and this instrument
  cannot: it freezes the child to read its page tables, so its clock is the sampler's.

## Adding a row

1. A real crate goes in `CRATE_SOURCES` in `scripts/head_to_head.py`, pointing at a
   pinned copy of its sources (the corpus case's own vendored copy, where one exists:
   a rung compiled from a different copy is a different crate). A synthetic size goes
   in `fixtures/tiers.json` (fanout) or in `--portable` (flat).
2. Add it to `TIERS`/`PORTABLE` (the merge block) or to `COVER_TIERS`/`COVER_PORTABLE`/
   `CRATES` (the coverage sweep) in `scripts/check_bar.py`.
3. Take its reading, and if it is under the bar, add it to `SHORT_START` with the kB
   both arms read, the host class, the reference rustc, the binary's md5 and the date.
4. Add it to `the rows` table here.
