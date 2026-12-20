# Derived artifacts: one writer, and what a branch may not touch

Six threads land compiler features in parallel on this repository. Over the twenty
merges from 2026-12-08 04:55:27Z to 13:25:49Z — eight and a half hours, PRs 85, 83,
84, 86, 82, 90, 88, 89, 81, 92, 91, 87, 93, 94, 96, 95, 99, 98, 102, 100 — those
landings had overlapping open windows in **64 pairs**, and **50 of those 64 (78%)**
touched at least one file that is a *generated copy* of something the tree already
holds rather than the code being changed.

Method, because the history cannot answer this directly: every landing is a squash
merge, so `git log --merges` has one merge in its whole life and the conflict itself
is not recorded. The figures are reconstructed from PR metadata — each PR's
`createdAt`/`mergedAt` (a pair overlaps when one opened before the other merged) and
its file list — and the rebases from the `head_ref_force_pushed` events on each PR's
timeline. There were **16 rebase events across 9 landings**: `#100` four times, `#88`
three, `#93` and `#99` twice each, and `#81`, `#82`, `#86`, `#95`, `#96` once. A
rebase is the trace a conflict leaves; the conflict itself is not in the log.

| file | landings out of 20 | overlapping pairs that share it | why every one of them wrote it |
|---|---:|---:|---|
| `compiler/corpus/README.md` | 17 | 50 | a row in the program table, and the word "fifty" in the prose |
| `compiler/crates/busty-driver/tests/corpus_diff.rs` | 14 | 35 | three exact counts (51, 165, 80) |
| `README.md` | 14 | 39 | the conformance block, rendered from the scoreboard |
| `compiler/corpus/refusals.tsv` | 13 | 26 | a row appended at end of file |
| `conformance/scoreboard.json` | 12 | 22 | the artifact `--write` regenerates |
| `conformance/floor.json` | 11 | 19 | `min_cases` and `min_passed`, exact in both directions |
| `compiler/slice/phase-stamps{,-core}.json` | 4 each | 6 each | re-measured by any branch that changes the slice |

None of these is a code change. Each is a *copy* of something the tree already holds
— a count, a table row, a rendering — and a copy that every branch writes is a line
every pair of branches writes. That is the whole cause: **the numbers that a merge
can recompute were in the diff, where a merge cannot recompute them.**

## The rule

> A generated file may change in a branch only when the thing that generates it
> changes in the same branch.

A *rendering* is stricter than that: it may move with its **renderer** and never with
its data. A block carried alongside the script that produces it is a block that would
otherwise no longer match the tree; a block carried alongside the table it is rendered
from is the copy that two branches then conflict over, and the writer renders that on
master within the hour.

`scripts/check_derived.py --check` enforces it, from the files themselves: a
rendered region's marker names its renderer (`<!-- name:key (rendered from A by B)
-->`), and a whole-file artifact is listed with its producer. One rule over every
marked block in the repository, with one exemption: the publisher. There is no
exemption *list* in the rule — the only paths it will let through are the six
`scripts/derive_publish.py` commits, named once in `PUBLISHED`, and a change set
holding one path outside them is refused however its caller was named. The publisher
says so with `--writer` rather than by titling its commit `chore(derived):`, and the
workflow names it two ways — the push job's actor, and the `capy/derive` branch of
the pull request it opens when master refuses that push — because a branch writes its
own commit titles, so a title-matching exemption would be a branch exempting itself.
The branch name is safe only because the path set is checked: naming `capy/derive`
buys the six files and nothing else.

**The six are not one measurement, and the push rule says so.** A landing that carries
`conformance/scoreboard.json` must carry `README.md`, because the record and the block
rendered from it are written together; `distance/floor.json` — the crate census's floor, a
compiler run over 22 crates that no branch can take — is a group of its own, so a census
raise lands **alone** and a corpus re-measure lands without one. A push carrying half a group
is the hand edit the rule is about, in either group, and a push carrying a publisher path and
no complete group at all is still refused: that is what makes "the corpus floor alone" a hand
edit and a census raise a measurement.

**Two of the five are pages, and a page is not generated end to end.** `README.md` and
`compiler/corpus/README.md` carry prose a branch writes around the one region the writer
renders. The push rule therefore counts a page only where a *rendered region* moved, and
names that region when it refuses: a landing that documents its own corpus surface beside
its code is ordinary work, while a line added **inside** a region is still the hand edit the
rule is about. #354 was refused on master for a paragraph outside `corpus:programs`, after
its own branch rule — which judges regions, not paths — had allowed it.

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

**The scoreboard, its block and the rungs have one writer, and a green master push
starts it.** The `derive` workflow (`.github/workflows/derive.yml`) listens for the
`completed` event of a `busty` run and runs only when that run was a push to master whose
`build` job produced a build and whose `selftest` did not fail on anything but the record
this writer rewrites — asked of the run by name,
not inherited from its conclusion: `memory` judges a ratio this writer does not publish,
and a run whose `hello` row reads 9.9x concludes `failure` with the writer's
preconditions green. It checks out *that run's head sha* — never `master` as it stands
when the job starts, because the numbers must describe a tree somebody landed — takes the
build that run uploaded rather than compiling a second time, runs the
corpus, raises both floors, writes `conformance/scoreboard.json`, re-renders the
README block, renders the corpus page's table, raises `distance/floor.json` when the
landing's own `census` artifact measured a crate it does not name, and commits those
paths as `chore(derived):` — or does nothing when master is already what it measured. That
commit's first door is `git push origin HEAD:master`, which a `GITHUB_TOKEN` cannot
get through (`GH006`: the required checks are expected), so the ordinary door is the
`capy/derive` pull request `scripts/derive_publish.py` opens or updates with the same
files, merged by hand after each landing. `--write`
refuses to run without `--as-writer`, so the habitual `./scripts/conformance.py
--write` an agent reaches for is a message naming the writer rather than a fifth copy
of the numbers. The hourly `derived-write.yml` this replaces is gone: a master nobody
has pushed to has no new measurement to make, and a second writer was one more thing
measuring a tree that had moved.

**The race is retried once, and the door that cannot open is not retried.** A
measurement is ten minutes and master took twenty landings in one eight-hour window, so
the commit this run makes is behind the master it asks to enter nearly every time: git
answers `non-fast-forward` before branch protection is ever consulted, and the same two
words in a log read like the `GH006` that no token can clear. `derive_publish.py` tells
them apart by the words, re-applies its own single commit on the master as it stands
(`--onto`, one commit, no merge — the five files are generated artifacts describing the
tree just measured), and asks once more. A retry refused as well is `GH006` or a second
landing, and it lands as the pull request either way; a rebase that conflicts is a
landing that carried these same five files, which is a pull request and not a hand
merge.

**One landing at a time on the record's own branch.** A cut is a new head on
`capy/derive`, and its `busty` run is keyed on the ref: the cut that arrives while the
previous gate is still queued *cancels* that gate, so the head a person is asked to merge
carries no conclusion at all. Measured on #1390 on 18 Dec — three cuts, each evicting the
gate before it, and the merge happened with the required checks `pending` — and six record
pull requests in a row read as 1 h 29 m to 6 h 54 m of waiting that was a race, not six
slow merges. So `derive_publish.py` reads the open pull request before it publishes. While
master has not moved since that cut's own tree, the record is a function of that tree and
this run has nothing to add: it publishes nothing and says so, which leaves the gate on
that head free to finish. When master *has* moved, the open cut describes a tree nobody is
on any more, so it is closed first and the new cut is the record's only target. A state
that cannot be read — no `gh`, no token, no JSON — publishes, because a record that cannot
be landed is worse than one that is early.

**A red for the record says so, and names the repair.** The trunk's `record_covers_corpus`
failure is the one red a change set cannot produce and no branch reads as its own (a branch
holds the same cases as `unrecorded`, which no rule fails), so the sentence now says that in
those words and names the writer's open pull request — `#1390 on \`f0074ce6a\`` when one is
open, the `capy/derive` branch when none is. Six unrecorded cases cost three threads an
evening of looking at their own diffs on 18 Dec for want of that clause.

**A rehearsal needs no run.** `workflow_dispatch` names a tree, and the lookup under it
prefers the sha's successful `busty` push run and takes the newest otherwise. It used to
require a successful one, which on a landing night is a tree that has no such run at
all: `settle` stands down, the next push supersedes, and the dispatched rehearsal
refused the tree the operator had just named. An absent run is the path the cancelled
door already has — build it here, inherit no verdict — which is what the dispatch is
for.

**Why a workflow of its own, and not the push job's last job.** The writer used to be a
job of `busty`, behind `build` and `selftest`, and `busty`'s concurrency group is
`busty-${{ github.ref }}` with `cancel-in-progress: true`: a landing that arrived inside
that window cancelled the measurement behind it. Seven master runs produced two writer
completions in one night, and the workaround was the manual freeze-and-refresh cycle.
`derive.yml` has a group keyed on the sha it measures —
`derive-${{ github.event.workflow_run.head_sha }}` — with `cancel-in-progress: false`, so
a later landing queues behind a measurement instead of discarding it and two events for
one tree collapse into one run.

**One writer lane, serialised, never cancelled.** The group is `derive-master`, not one
group per measured sha. Per sha, a landing night started a self-building writer for every
cancelled push — four were queued or running at 10:18Z, fifteen minutes each, all writing to
the same pull request. GitHub keeps exactly one *pending* run per group, so with one group a
newer trigger replaces the pending run and the newest tree is always the one measured, while
a measurement already in flight is never discarded. Skipping a run whose sha master had
already moved past was the other candidate, and it can starve exactly like the tail job this
unit removed; queueing costs latency and converges.

A **rehearsal is the exception**: `workflow_dispatch` is keyed to its own run id and shares
nothing. A dispatch names the tree it measures and is run precisely when the automatic lane
is jammed, and in the landing group it never started — the dispatch on master's tip at
14:02Z was cancelled two minutes later by the next landing's trigger, before it reached a
runner. The rehearsal is the one trigger whose tree is a person's decision rather than the
newest landing's, so it does not compete for the pending slot; two rehearsals at once meet
only at `capy/derive`'s leased push, which is what that lease is for.

**The landing pull request's gate is started by the writer.** A `pull_request` run caused by
a `GITHUB_TOKEN` push is created **approval-required**, and an approval-required run reports
no check at all — not a red one. So `build` and `selftest` never appeared on the landing head,
master's two required checks stayed "expected", and `capy/derive` sat `BLOCKED` however
correct its numbers were. That, and not the trunk's concurrency, is why `conformance/floor.json`
did not move after #402: derive run 49532579656 wrote 1,731 cases and 1,624 passes with no
slack, and the door it needed could not open. The job's last step now approves the waiting
run on its own landing head (`actions: write`), which is the run the landing needs anyway;
when a token is refused an approval of a run it caused, it falls back to dispatching `busty`
on `capy/derive`, the documented exception to "events from `GITHUB_TOKEN` start no runs" —
which costs a landing-shaped ladder, so it is second. The merge stays a person's: the writer
starts the gate, it does not merge.

`harness/tests/test_derived.py`'s `WriterWorkflowTest`
walks both workflow files and holds that shape: nothing else can assert it, since no
test in this repository can raise a `workflow_run`.

**The artifact is optional, and the verdict is not invented.** A landing cancels the
push run before it, so on a night of twenty-six landings almost no push run survives to
upload `busty-build-<run>`. The writer owns the sha and a group that cannot cancel it, so
a missing artifact is answered by compiling the tree itself — ten minutes, paid only on
that path. What it must never do is carry a verdict it does not have: a tree built here,
or a build whose run was cancelled before `selftest` concluded, produces a pull request
body that says *no `selftest` verdict came with this measurement*, and the job summary
names the path on its first line. The numbers are a measurement either way; only one of
the two paths can also say the gate accepted the tree.

A consequence of measuring shas: the workflow is the default branch's copy, and the
scripts are the measured tree's. A cancelled tree can therefore be older than the file
that measures it, and a flag added to `derive_publish.py` since is one that tree's copy
refuses. The landing step reads the script's `--help` and matches it with a shell `case`
(no pipe: under `-o pipefail` a `grep -q` that exits at the match makes the pipeline read
as a failure, which would land a measurement without its provenance), then lands without
the provenance rather than losing a measurement to an argument name — the first real
writer run after the provenance flags were added died on exactly
`unrecognized arguments: --built self --verdict cancelled`, having already measured. An
old tree's body still says the numbers came from its own run's artifact, so that path
also emits a `::warning` naming the build and the verdict it actually had.

**A gate conclusion is a statement about the merge ref it started on.** GitHub computes
`refs/pull/N/merge` when a pull request's run starts and does not recompute it while the
run is in flight, so a landing that arrives during those ten minutes is not part of what
passed. Two pull requests can therefore each be green against their own ref and be jointly
red on master — on 2026-12-13, `#418` implemented the format surface's `char` width and
`#422` added the refusal case for that surface forty minutes later against a ref cut before
`#418` existed; both were green, both merged, and the first run to see the pair was the
master push run, which is now the writer's own trigger. That is the system working rather
than failing: the only place the combination is ever tested is the tree it lands on. It
also means a sub-bar `selftest` on a pull request is weaker evidence than it looks, and
the fix belongs in the flow (merge refs stay current, or a landing re-gates) rather than in
a check — while the one half a repository *can* assert lives in `busty`'s own `build` job:
a source newer than `compiler/target/debug/bustc` after the compile means the binary was
restored from the cache and not produced from this checkout, and the job refuses to package
it.

**A row the compiler outgrew is promoted by the writer, not by a person.** A `refuse`
case exists to say the surface is missing; when the run finds the case compiling and
matching `rustc` byte for byte, the corpus is stale rather than the compiler wrong, and
`--write` used to exit 2 over it — a state only a person could clear, which happened three
mornings in a row (`char_width_refused`, `debug_hex_refused`, `std_ffi_cstring`). The
writer now promotes every such row itself: it rewrites the case's header (`kind = "pass"`,
`stdout`/`exit` from rustc's own observation in that run, the `code` line gone), appends the
row to `compiler/corpus/promotions.tsv`, leaves the prose and the source untouched, and
carries the case *and* the record in the same commit that raises `min_passed` over it. A
branch that outgrows a row flips the header itself and says why in its commit — it may not
write the record, which is the writer's file precisely because two branches appending to one
shared line conflict on GitHub whatever `.gitattributes` says. A row that stopped *matching* rustc is not promoted — that is a
mismatch for a person — and a row whose rustc arm did not run is left alone.

**The tree the writer is handed is its input, not its claim.** A landing may add a corpus
case and nothing else, so until the writer runs, master holds a corpus one over its floor
and a page one row behind its corpus. Those are the two files the writer's own first steps
write (`scripts/compiler_corpus.py --write`, `check_derived.py --raise-floors`), and they
are the only two it is allowed to disagree with: `check_derived.py --writer-input` asks
that question, and the `derive` workflow runs it as its first gate. `test_derived`'s whole-tree
check used to ask such a tree for the publisher's answer instead, so `selftest` went red on
exactly the masters whose floor needed raising, and `derive` (`needs: [build, selftest]`)
cannot run on a red `selftest` — the writer that repairs a stale floor was gated behind the
floor, and four `chore(derived):` cycles in one night were run by hand to break the loop.
`--raise-floors` still only raises: a floor above its corpus is a finding in every context
including this one, an absent rung is still a finding everywhere but here, and no branch's
gate runs in this context, so a branch that moves a floor is still refused by name.

**The same loop, one rule further in.** `--gate` refuses a record that is not the
corpus, which is the rule that makes a writer which never runs visible instead of
silent. Read together with "a tree whose `selftest` failed is never measured", it says:
the record must cover the corpus, `selftest` is red while it does not, and the only job
that can re-record is refused by the red. On 2026-12-15 that is not a supply of reds to
work through, it is every tree there is — a corpus of 1,927 cases against a record of
1,807 rows, and no `chore(derived):` run that could be started. The writer is now
admitted when every problem in the refusing run's own conformance record is one
`--write` clears: the count, in either direction, and a record written by a different
reference rustc. `scripts/derive_admit.py` decides it; an unreadable record refuses, and a
row that stopped passing, a rung that fell, a shard that disagrees with
its union are all still refused by name. The two rules are not being relaxed: a
measurement of a tree that failed a case is what the first of them prevents, and it does
not change what the corpus says.

**The same loop one step further in, and the instrument that answers it.** The conformance
lane runs after `check_derived.py --check` in `selftest`, so a master whose floor or corpus
page lags the corpus never writes a record at all: the failing step skips the lane, the
lane writes nothing, and `derive` — which could rewrite exactly those two files — was
refused for the missing record (run 50042344417, on master `cfa27073`, whose floor lagged
by one case). An absent record is now admitted on the gate the writer runs itself:
`check_derived.py --writer-input` accepts a tree whose floor rungs and corpus page are
behind, because the writer's own next steps write them, and refuses every other
disagreement, so its exit code is the evidence the record cannot supply. A record that
*arrived* is still judged on the record alone, and the pull request body names which of
the two grounds admitted it (`--verdict` `failure` against `unrecorded`) because a tree
admitted without its record is a description of the tree, not a certificate that it
passes.

The reason the corpus and the record may diverge at all is the one `--writer-input`
exists for on the other two files: between a landing that adds a case and the next
writer run, the corpus is ahead of its record, and that is the writer's *input*. What
`--gate` refuses there is a true statement about a master nobody has re-recorded yet —
it is not a case that broke, and it is not a reason to refuse the job that re-records.

**Which side of that divergence is a failure is the tree's, not the flag's.** Refusing
the divergence on every head made every case-adding pull request red for being one: a
branch may not write the record and may not raise a rung, so on 2026-12-15, the hour
master's record reached exact parity (1,840 rows, 1,840 cases), `#1044` and four other
case-adding heads failed `selftest` on that one line and nothing else, where `#1034` —
the only head of the hour that added no case — was green. So the rule splits by head.
A **case added** and not recorded is a failure on master that is read as master, which
is where the writer raises the record, so a stalled writer is still visible and
`#999`'s silence stays closed; on a branch the same cases are `unrecorded` in the
artifact and fail nothing, because the row they wait on is the writer's and arrives
after they land. A **push** to the trunk is the branch's case read on master: the lane
is not the writer's and can close nothing, so since 20 Dec the count is reported
(`unrecorded`) and does not fail it — at twenty landings an hour the record trailed
the corpus within minutes of every one, and the required check was red in its normal
state rather than as a signal. What a landing can produce still fails there: a case
deleted while the record counts it, a case that failed, and a floor under the record's
own census. A **case
deleted** while the record still counts it fails on every head — that is the
anti-shrink direction, and a branch falling behind master is the same shape. The
comparison is over *sets of cases*, not counts, so the message can name the case.
`conformance.py::on_masters_history` decides the head by `git` (`HEAD` equal to, or an
ancestor of, `origin/master`), and refuses rather than guesses when it cannot: it is
deliberately not the `--writer` exemption, which admits `capy/derive`'s own pull
request — a branch, judged like one. `conformance.py::trunk_push` then decides whether
the lane that is asking is the one that reports the gap instead of failing it, from
`GITHUB_EVENT_NAME`; absent, the rule is the stricter one it always was.

**A branch writes none of them, and its gate does not read them either.** Three files
are master-only — `conformance/scoreboard.json`, `conformance/floor.json`,
`compiler/corpus/floor.tsv` — and `scripts/check_derived.py` fails a branch that moves
one, naming the rule. Its `--gate` reads `origin/master`'s floor and record with `git
show` and holds the head to what they claim, row by row: a case master passes must
still pass, a case master refuses must still be refused, no case may vanish, and the
totals may not fall below master's rungs. That is what makes a branch independent of
the master it forked from — a landing rewrites artifacts in no branch's diff, so a
landing cannot conflict with them.

Measured on the open queue before this rule, rendered-and-shared files per pull
request's diff: five of seven open pull requests carried three to six each —
`README.md`, `conformance/floor.json` and `conformance/scoreboard.json` in two of
them, the corpus page and `compiler/corpus/Cargo.toml` in others — and two landings in
one hour turned four of them `CONFLICTING`. Measured on the two simulated branches
below, the same pair under the same merge: **eight files per branch and four
conflicting files before, five files per branch — three new cases and two
`merge=union` rows — and zero conflicts after.**

**A table's rows left the page they are shown on.** The corpus page held its
per-program rows in the middle of its prose, and `.gitattributes` cannot merge one
region of a file by a different rule than the rest: `merge=union` kept two branches'
rows, and it would equally have kept *both* versions of a sentence two branches had
edited, silently, with nothing to catch it. So the rows live in
`compiler/corpus/programs.tsv`, one row per program, and the page's table is rendered
from that file by `scripts/compiler_corpus.py` (the writer's, hourly). A branch adds
its row to the tsv — union, both survive — and leaves the prose alone. For up to an
hour the page's table is one row behind its file, and `compiler_corpus.py --check`
says so in `stale` rather than failing: a branch that was made to re-render the page
is a branch rendering the worst file of the census, which is what this arrangement
removes.

**The one-line-per-item records merge by union.** `compiler/corpus/refusals.tsv` and
`compiler/corpus/programs.tsv` are marked `merge=union` in `.gitattributes`: two
branches that each append a row produce a merge with both rows, which is the correct
answer and needs nobody. Correctness is not left to the merge — the corpus test
asserts the bijection between the table's rows and the files in `refusals/`, and
between the page's table and `src/bin`, so a union that duplicated or dropped a row
fails the test rather than the review.

**A grouped table cannot use union, and the corpus manifest was the proof.** The
manifest held one `[[bin]]` block per program and merged by union. Union merges at
line granularity, and both branches adding a program add the *same* `[[bin]]`
header: the identical header merges once and both `name =` keys land under it, so two
programs became one block, one binary was never built, and the manifest still parsed
— a merge with no conflict and no marker. #107 lost its green to it twice and #109
once, by hand-resolving a rebase. The table was redundant, since cargo discovers
`src/bin/<name>.rs` and `src/bin/<name>/main.rs` as binaries by itself and
`cargo metadata` reports exactly the 53 targets the directory holds, so it was
deleted rather than merged: a branch that adds a program does not touch the manifest
at all, and `scripts/compiler_corpus.py --check` fails on a `[[bin]]` table, on one
header carrying two `name =` keys, and on a manifest that does not parse. The
diagnosis is general — union is right only where every line is an independent record
— and it is the third time in this change that a rule had to be narrowed to the
files it is true of.

**Whole-file artifacts take the newer side.** `conformance/scoreboard.json`, the two
phase-stamp files, the inventory and the macro-host cost artifact are
`merge=busty-generated`, a shipped driver (`scripts/merge_generated.py`) that keeps
the side with the later timestamp instead of writing conflict markers. The stamp is
read at any depth — the inventory keeps its own under `provenance` — and a file with
no stamp at all has no order, so the driver keeps the side it was merging into and
says so on stderr; the next measurement replaces it. A merge of two regenerations is
never meaningful; the driver is what makes that merge stop asking a person, and the
writer is what makes the result true again. Register it in a
clone with `scripts/install_merge_drivers.sh` — `busty.yml` runs it before the gate,
so CI has the same git configuration a person does.

**A merge marker in a tracked file fails the build.** Master carried one at
`compiler/corpus/README.md:75` from #100 until this change removed it — a hand-resolved
rebase left `>>>>>>>` in the middle of a table, where it reads as a row and no test
looked. The same gate now
fails on `<<<<<<<` and `>>>>>>>` anywhere in a tracked file, and on a bare `=======`
only beside one of those, because a setext heading underline is exactly seven `=`.

## The proof, and how to re-run it

`scripts/check_derived.py --simulate` builds two branches from the tree under test,
each adding one conformance case, one refusal (with its table row), one corpus
program (with its page row), and merges them in both orders. In `--legacy` each
branch also writes the `[[bin]]` block the old layout demanded, which is the branch
that conflicts.

| | files in one branch's diff | conflicts, a into b | conflicts, b into a |
|---|---|---|---|
| the layout before this change (`--legacy`) | **8** | 4 files: `Cargo.toml`, `programs.tsv`, `refusals.tsv`, `floor.json` | the same 4 |
| this change | **5** (three cases, two `merge=union` rows) | **0** | **0** |

The file counts are the simulation's own measurement of each branch's diff, asserted
by `harness/tests/test_derived.py` rather than quoted from here: eight files per
branch before, five after, and none of the five master-only.

`Cargo.toml`, `programs.tsv`, `refusals.tsv` and `floor.json` conflicted in the old
layout and none of them does now, in either order, with no human resolution. The
simulation also asserts that both cases survive the merge and that the page and
`src/bin` still agree, and the CI job runs it in both layouts — a simulation that
passed in both would be proving nothing.

The `--legacy` run is the **control**, and it is judged by that claim rather than by
the tree it writes: green means each of the four still conflicts in both orders and a
branch still carries `floor.json`, red means one of them stopped and the simulation
above it has nothing left to prove. It prints every line prefixed `control:`. Before
this, the CI step ran it through `|| true` and then `grep -q 'conflicted in'`, which
passed on any conflict at all and — in the same log, three lines under the real
verdict, in the same words a red gate uses — read as a failed `--simulate` on master's
tree to two threads that went looking for one.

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
