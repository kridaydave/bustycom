# Derived artifacts: one writer, and what a branch may not touch

Six threads land compiler features in parallel on this repository, and in one
eight-hour window (2026-12-08, 04:09–13:25 UTC) they merged twenty pull requests
that overlapped in **64 pairs**. **47 of those 64 pairs (73%) touched at least one
file neither branch was really editing**: the number a run produces, not the code
that produces it. Nineteen landings' worth of timeline shows **12 rebase events
across 8 landings** — `#88` rebuilt three times, `#93` and `#99` twice each — and a
squash-merged history records the rebase, not the conflict that forced it.

The files, out of the last twenty merges:

| file | landings out of 20 | why every one of them wrote it |
|---|---:|---|
| `compiler/corpus/README.md` | 16 | a row in the program table, and the word "fifty" in the prose |
| `compiler/crates/busty-driver/tests/corpus_diff.rs` | 13 | three exact counts (51, 165, 80) |
| `README.md` | 13 | the conformance block, rendered from the scoreboard |
| `compiler/corpus/refusals.tsv` | 12 | a row appended at end of file |
| `conformance/scoreboard.json` | 11 | the artifact `--write` regenerates |
| `conformance/floor.json` | 10 | `min_cases` and `min_passed`, exact in both directions |

None of these is a code change. Each is a *copy* of something the tree already holds
— a count, a table row, a rendering — and a copy that every branch writes is a line
every pair of branches writes. That is the whole cause: **the numbers that a merge
can recompute were in the diff, where a merge cannot recompute them.**

## The rule

> A generated file may change in a branch only when the thing that generates it
> changes in the same branch.

`scripts/check_derived.py --check` enforces it, from the files themselves: a
rendered region's marker names its renderer (`<!-- name:key (rendered from A by B)
-->`), and a whole-file artifact is listed with its producer. There is no exemption
list — one rule over every marked block in the repository, plus the artifacts a
writer on master owns.

So a branch that adds a corpus case now writes: the case file, and nothing else.

## What replaced each copy

**The counts became minima.** `conformance/floor.json`'s `min_cases` and
`min_passed` are floors a run must meet, not counts it must equal, and
`compiler/corpus/floor.tsv` states the corpus's three counts the same way. Growing
the corpus moves no rung, so two branches that each grow it edit nothing in common.
What the exactness bought — a regression cannot hide under slack — is carried by the
writer: it raises both rungs to what it measured, and is then held to leaving no
slack (`--as-writer` is the only mode that demands an exact count, because it is the
only mode able to make one true). The slack in between is not silent: it is in the
artifact (`gate.slack`) and in the sentence the README publishes.

**The scoreboard, its block and the rungs have one writer.**
`.github/workflows/derived-write.yml` runs hourly: it builds `bustc`, runs the
corpus, raises the floors, writes `conformance/scoreboard.json`, re-renders the
README block, and commits all four paths as `chore(derived):` — or does nothing when
master is already what it measured. `--write` now refuses to run without
`--as-writer`, so the habitual `./scripts/conformance.py --write` an agent used to
reach for is a message naming the writer rather than a fifth copy of the numbers.

**The one-line-per-item records merge by union.** `compiler/corpus/refusals.tsv`, the
corpus page's table and the corpus manifest are marked `merge=union` in
`.gitattributes`: two branches that each append a row produce a merge with both rows,
which is the correct answer and needs nobody. Correctness is not left to the merge —
the corpus test asserts the bijection between the table's rows and the files in
`refusals/`, and between the page's table and `src/bin`, so a union that duplicated
or dropped a row fails the test rather than the review.

**Whole-file artifacts take the newer side.** `conformance/scoreboard.json`, the two
phase-stamp files, the inventory and the macro-host cost artifact are
`merge=busty-generated`, a shipped driver (`scripts/merge_generated.py`) that keeps
the side with the later `measured_at` instead of writing conflict markers. A merge of
two regenerations is never meaningful; the driver is what makes that merge stop
asking a person, and the writer is what makes the result true again. Register it in a
clone with `scripts/install_merge_drivers.sh` — `busty.yml` runs it before the gate,
so CI has the same git configuration a person does.

**A merge marker in a tracked file fails the build.** Master carried one for eleven
minutes at `compiler/corpus/README.md:75` — a hand-resolved rebase left `>>>>>>>` in
the middle of a table, where it reads as a row and no test looked. The same gate now
fails on `<<<<<<<` and `>>>>>>>` anywhere in a tracked file, and on a bare `=======`
only beside one of those, because a setext heading underline is exactly seven `=`.

## The proof, and how to re-run it

`scripts/check_derived.py --simulate` builds two branches from the tree under test,
each adding one conformance case, one refusal (with its table row), one corpus
program (with its page row and its `[[bin]]` block), and merges them in both orders:

| | conflicts, a into b | conflicts, b into a |
|---|---|---|
| the layout before this change (`--legacy`) | 4 files | 4 files |
| this change | **0** | **0** |

`Cargo.toml`, the corpus page, `refusals.tsv` and `floor.json` conflicted in the old
layout and none of them does now, in either order, with no human resolution. The
simulation also asserts that both cases survive the merge and that the page and
`src/bin` still agree, and the CI job runs it in both layouts — a simulation that
passed in both would be proving nothing.

## What this does not cover

**The phase stamps.** `compiler/slice/phase-stamps*.json` are `VmHWM` readings, and a
reading is a property of the host that took it; `scripts/compiler_slice.py` says so
and the README block says so. They stay branch-writable, so two branches that both
change the slice can still both re-measure — the `merge=busty-generated` driver is
what keeps that from stopping a person, and the next slice branch's measurement is
what makes the number true again.

**A floor that must fall.** A corpus that genuinely shrank is a decision: lower the
rung in the branch that says why. The gate refuses a *rise* (the writer's job) and
allows a fall, which then shows in the diff as exactly what it is.

## Adding a case

Add the file. Nothing else — no count, no rung, no rendering. The writer measures
master within the hour and moves the numbers; until it does, the numbers describe the
last measurement, which is what they say they do.
