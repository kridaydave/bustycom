# Distance to a real tree

The programme's end goal is `bustc` standing where `rustc` stands for a real
dependency graph, at 10x less peak memory. The 500-line corpus does not measure
that distance: its crates have no dependencies, so nothing consumes an rlib,
nothing expands a `derive` written by someone else, and nothing runs a third
party's `build.rs`. `scripts/tree_distance.py` measures it against
[`fixtures/distance-tree`](../fixtures/distance-tree): a pinned JSON-to-CSV CLI
whose lock file resolves 21 crates from crates.io — `serde`, `serde_derive`,
`serde_json`, `csv`, `clap`, `anyhow` and their dependencies.

```
./scripts/tree_distance.py run --text          # the summary line and the table
./scripts/tree_distance.py run --reps 3        # with a noise reading on the reference
```

The CI job `distance` runs it on the nightly schedule, on a `workflow_dispatch`, and on a
pull request labelled `heavy`, and uploads `distance-run.json`. It does not run on every
landing: a landing pays `build` and the corpus gate and nothing else (see the `distance`
job's comment in `.github/workflows/busty.yml`), so the series here is nightly points, not
one per merge.

**How many of the 22 compile is a committed floor**, not a series: `distance/floor.json`
holds the count and the crate names behind it, and the `census` lane measures the tree
against it on every push to master and on a dispatch. §4 is what it is, what it refuses to
publish, and why the number is not quoted from a hand-run any more.

## 0. The summary line, and what pins it

One line per run, comparable by reading it (this one is a real measurement, at
`89968ab60`, whose binary's build manifest names that commit, and whose md5
`c90687fbc1aa8de9b160fd1e176c6db4` is the file `distance-run.json` describes):

```
11 of 22 compiled at 89968ab60 with --cfg fast_arithmetic="64" --cfg feature="alloc" --cfg feature="clone-impls" --cfg feature="default" --cfg feature="derive" --cfg feature="full" --cfg feature="parsing" --cfg feature="printing" --cfg feature="proc-macro" --cfg feature="result" --cfg feature="serde_derive" --cfg feature="std" --cfg if_docsrs_then_no_serde_core --cfg proc_macro_span_file --cfg proc_macro_span_location --cfg wrap_proc_macro --profile release --jobs 1 and bustc c90687fb
```

`summary.line` in `distance-run.json` carries it, and every token in it is
**pinned rather than assumed**, because a count with an unpinned rest is what makes
two censuses incomparable while looking identical:

- **`<sha>`** is the commit the *binary* was built from, read from the build
  manifest `scripts/build_manifest.py` writes beside it (`head_sha`), and accepted
  only when that manifest's `binaries[].sha256` equals the sha256 of the file in
  hand. A binary with no manifest — or one whose manifest describes another build —
  is reported **`unpinned`** with the reason in `summary.sha_source`; it is never
  labelled with the checkout's HEAD, which is exactly the guess that lets a binary
  from one worktree publish the sha of another. The artifact's own `master` field is
  **null** in that case (`master_source` carries the reason), and a `--text` run exits
  2: that line is the one a person pastes into a report as a verdict, so it is refused
  rather than printed beside no commit.
- **`<flags>`** are the flags cargo passed, taken from the argv cargo actually
  used, not from the probe table beside them: the union of `--cfg` values over the
  crates cargo built (so a lock that resolved a crate with a different feature set
  is a different line), then `--profile` and `--jobs`, which decide what a peak
  means. They are recorded per crate in `cargo_flags.cfg` with the crates that got
  each.
- **`<md5>`** is the binary's own, `bustc.md5` without truncation, beside its
  sha256, size and mtime.
- **`tree.lockfile_sha256`** pins the crate *versions* the run measured. Two runs
  at one sha whose locks resolved `memchr 2.8.3` and `2.8.4` are two different
  fields, and nothing else in the artifact says so.

The count itself is split, because a total cannot say whose wall stopped a crate:

```
5 refused this crate's own code, 6 blocked behind another crate's refusal.
```

`summary.refused_own_code` is the compiler reading that crate's source and
stopping; `blocked_behind_refusal` is cargo never handing the crate over, so no
build of it exists and its blocker's wall is the one that matters;
`refused_arguments` is the compiler refusing the argv cargo handed it — the class the
same argv answers when it is replayed over a source that cannot fail and refuses it in
the same words (§ below) — which is neither. `refusals` lists the crates in each class, and every
row carries the same `refusal` field. Counts survive a busy host — this harness
measures no timing and no memory in that line — while a peak or a ratio taken at
load above 2.0 does not, which the row's `noise` field says separately.

## 1. Can cargo drive bustc?

**Yes, today, with no shim.** cargo 1.100.1 drives the tree with `RUSTC=<bustc>`
through all three interactions it uses, and every crate it reaches gets past
argument parsing.

cargo asks a compiler three things before it builds a crate (`distance-run.json`
-> `cargo_probe`, the exact argv observed):

1. `rustc -vV` — a version line. bustc answers it.
2. One probe on stdin carrying the whole artifact question at once:

   ```
   rustc - --crate-name ___ --print=file-names \
     --crate-type bin --crate-type rlib --crate-type dylib --crate-type cdylib \
     --crate-type staticlib --crate-type proc-macro \
     --print=sysroot --print=split-debuginfo --print=crate-name --print=cfg -Wwarnings
   ```

3. One build invocation per crate: `--crate-name X --edition=2021 src/lib.rs
   --error-format=json --json=diagnostic-rendered-ansi,artifacts,future-incompat,unused-externs-silent
   --crate-type lib --emit=dep-info,metadata,link -C embed-bitcode=no
   -C debuginfo=2 --check-cfg cfg(docsrs,test) --check-cfg cfg(feature, values())
   -C metadata=<hash> -C extra-filename=-<hash> --out-dir <dir> -C incremental=<dir>
   --cap-lints allow --cfg feature="std" --force-warn=unused_crate_dependencies`,
   plus `-L dependency=<dir>` and `--extern <name>=<dir>/lib<name>-<hash>.rlib`
   per resolved dependency, and `--emit=dep-info,link` for a `build.rs`.

The flag surface is not asserted from reading the compiler's parser. The script
collects every spec cargo actually passed, then runs each one back through bustc
with a trivial source and classifies the answer from bustc's JSON (a refusal is
an error whose span is the dummy file, which over a trivial source can only be
about the flag). 101 distinct specs over this tree and
**every one is accepted**; the seven marked `not probed` are structural
(`--crate-name`, `--crate-type`, `--out-dir`, `--extern`, `-C metadata`,
`-C extra-filename`, `-L dependency=`), whose values are per-crate paths and
hashes. Nothing refuses with a usage error.

A probe that exits non-zero without saying the *flag* was the problem — no diagnostic
at all, or one whose spans name the source it was handed — is `unproven`, and `unproven`
is never read as acceptance: a compiler that died on a flag never looked at it, and a
table that called that `accepted` would carry an acceptance nobody measured.

What cargo then expects to find, and gets: `lib<stem>.rlib`,
`lib<stem>.rmeta` and `<stem>.d` in `--out-dir` (the dep-info its fingerprint
reads), the JSON diagnostics on stderr, and exit 0. Consumption across the
boundary is proven separately by
`compiler/crates/busty-driver/tests/hashmap_cross_crate.rs`, which builds a
library and a binary that depends on it and compares both binaries' stdout. Those
two crates are this compiler's own, which is a weaker claim than a registry crate:
`conformance/corpus/crate/real_crate_dependency/` is the registry one. It builds
`unicode-ident` 1.0.27 — vendored from the tree's lock file — as an rlib with the
compiler under test, links a binary it also compiles against that rlib, and runs
it against rustc's answer. The other compiled crates have no such row because
their public surface is methods on types their metadata image cannot spell
(`itoa` and `ryu`'s `Buffer`, `heck`'s traits), not because the link failed.

## 2. The scoreboard

**The newest run.** One binary, built from its own checkout with
`scripts/build_manifest.py` written beside it, one locked tree
(`tree.lockfile_sha256` `a1d14de3…`), the same `--cfg` set, `--profile release`
and `--jobs 1`:

```
11 of 22 compiled at 89968ab60 with … and bustc c90687fb   5 refused this crate's own code, 6 blocked
```

The five refusals, each at its own first wall, with the diagnostic the compiler
emitted there:

- `anyhow 1.0.105` — `error.rs:761`, `E0308`: "mismatched types: expected
  `*mut &dyn {trait}`, found `*mut {struct}`".
- `clap_builder 4.6.10` — `util/flat_map.rs:226`, `BUSTY002`: a path to
  `std::slice::IterMut` is not implemented (55 errors behind it).
- `csv 1.4.0` — `reader.rs:3`, `BUSTY002`: an import of `std::io::BufRead`.
- `quote 1.0.47` — `runtime.rs:143`, `BUSTY002`: a trait `impl` for `[T; N]`.
- `serde_json 1.0.157` — `map.rs:493`, `E0053`: `fmt` has an incompatible type
  for trait `Debug` — `Result` against `Result`, which is the two-`Result` face of
  the split `fmt::Result` (8 errors behind it).

Six crates are blocked behind one of those five, and the fanout is `quote`'s: it
gates `syn`, `serde`, `serde_derive` and `clap_derive` at once, while `clap` waits
on `clap_builder` and `json2csv` on `anyhow`. The field moved a long way to get
here: `clap_lex`, `csv-core`, `heck`, `memchr` and `zmij` all compile now where
the last published pair had them refused or blocked, and `proc-macro2` compiling is
what makes `quote` itself reachable at all.

Measured by the harness, not asserted from a build: `./scripts/tree_distance.py run
--jobs 1 --reps 1 --bustc compiler/target/release/bustc`, `bustc` built at
`89968ab60` with `cargo build --release --workspace` (release binary md5
`c90687fbc1aa8de9b160fd1e176c6db4`, mtime 2026-12-18 14:04, build manifest
`head_sha` `89968ab609b9…`), on a 1 vCPU / 3 GiB cloud host at load 0.9, cargo
1.99.0 / rustc 1.99.0 as the reference arm. **One rep**, so the count is the
verdict and the peaks below are not a claim.

The per-crate rows come from cargo's own `--message-format=json`: a status is
whether an artifact was reported, a wall is the diagnostic's code and span.

**A refusal with no span is not a usage error.** The stage a crate stops in has no location to
point at whenever the item it refuses has none: codegen says `BUSTY001` on the dummy span for an
item it cannot lower (an earlier run's `heck` row was exactly that — a store of 12 bytes into an
8-byte destination, def 1447). A refused *argument* is `BUSTY002` on that same dummy span, and a
codegen wall that named its construct is `BUSTY002` too, so neither the code nor the span says
which of the two a refusal is. The harness asks the compiler: the crate's own argv is replayed
with every option intact and only the source swapped for a trivial one — `fn main() {}` and a
plain function, accepted as a lib, a bin and a proc-macro — so an argv the parser refuses is
refused again while a wall inside the crate does not follow it there. `usage` in a row therefore
means the compiler refused the command line it was handed, and a spanless wall it does not call
an argument refusal is filed as `unit: "crate"`.

The table is this run's, one row per crate in the locked tree:

| crate | status | first wall | construct | rlib read by a dependent |
| --- | --- | --- | --- | --- |
| anstyle 1.0.15 | compiled | - | - | unproven |
| anyhow 1.0.105 | refused | error.rs:761 | `E0308` expected `*mut &dyn {trait}`, found `*mut {struct}` | - |
| clap 4.6.10 | blocked (clap_builder) | - | - | - |
| clap_builder 4.6.10 | refused | util/flat_map.rs:226 | `BUSTY002` a path to `std::slice::IterMut` is not implemented | - |
| clap_derive 4.6.9 | blocked (quote) | - | - | - |
| clap_lex 1.1.2 | compiled | - | - | unproven |
| csv 1.4.0 | refused | reader.rs:3 | `BUSTY002` an import of `std::io::BufRead` | - |
| csv-core 0.1.13 | compiled | - | - | unproven |
| heck 0.5.0 | compiled | - | - | unproven |
| itoa 1.0.19 | compiled | - | - | unproven |
| json2csv 0.1.0 | blocked (anyhow) | - | - | - |
| memchr 2.8.4 | compiled | - | - | read (by `csv-core`) |
| proc-macro2 1.0.107 | compiled | - | - | unproven |
| quote 1.0.47 | refused | runtime.rs:143 | `BUSTY002` a trait `impl` for `[T; N]` | - |
| ryu 1.0.23 | compiled | - | - | unproven |
| serde 1.0.230 | blocked (quote) | - | - | - |
| serde_core 1.0.230 | compiled | - | - | unproven |
| serde_derive 1.0.230 | blocked (quote) | - | - | - |
| serde_json 1.0.157 | refused | map.rs:493 | `E0053` `fmt` has an incompatible type for trait `Debug` | - |
| syn 3.0.10 | blocked (quote) | - | - | - |
| unicode-ident 1.0.27 | compiled | - | - | read (by `proc-macro2`) |
| zmij 1.0.23 | compiled | - | - | unproven |

22 crates, 11 compiled, 5 refused, 6 blocked by a refused dependency; 16 attempted.
attempt 9.2 s / reference 20.9 s, one rep each, `--jobs 1`.

**A first wall is not a size.** The five refusals report 1, 55, 1, 10 and 8 errors in this run, and
the wall a crate stops at is not where it would stop next: patch-forward (copy the crate, shim the
wall, rebuild) has repeatedly moved a stopping point several mechanisms deeper — `proc-macro2` to
three, `serde_core` to ~47 errors, `anyhow` to six at once, 21 of its then-46 errors being the
`dyn Trait` representation. Five crates that used to be refused here now compile (`clap_lex`,
`csv-core`, `heck`, `memchr`, `zmij`), and `proc-macro2` is the one that moved the field: it was the
blocker behind `quote`, and `quote` is now refused in its own code, which is what puts `syn`, `serde`,
`serde_derive` and `clap_derive` one crate from reachable instead of two.

**The ratio, and its scope.** Over the eleven crates both arms compile, the own-basis peak is
**8.00x** in this run (rustc 273 872 kB, bustc 34 228 kB, `VmHWM`). That is one rep, on a 1 vCPU
cloud host, with rustc 1.99.0 as the reference rather than the record's 1.100.1, so it is a count's
companion reading and not a claim: the two-rep five-crate reading on the 2 vCPU box it replaces —
**9.79x** and **9.77x** at `495cbcab7` — was taken before six of these crates compiled and describes
a narrower field. What both say, and what a plan should carry, is that the own-basis ratio is
**below 10x on this scope** today: nothing compiles the whole tree through bustc, so there is no
tree ratio to state (whole-tree peaks 274 648 kB rustc / 34 228 kB bustc are what the arms spent,
not a comparison).

### What `compiled` does not say

A compiled row means an `rlib` and an `rmeta` were emitted. It does not mean a dependent can **use**
everything the crate exports, and this build's image is why: it carries the public functions, structs,
constants, traits, modules, macros and the methods its `method` and `trait-method` records can spell,
and withholds the rest, by name, through a `withheld` record — an `impl` or method with type
parameters, a signature naming a type only its own crate can name, a `type` alias, a `static`
(`compiler/crates/busty-meta/src/lib.rs`, the module's own opening page). Measured on the two crates
whose dependency-free APIs make the difference visible:

- **`unicode-ident 1.0.27` — read and run.** A consumer built by bustc against `libunicode_ident.rlib`
  and run prints `true false true false`; the same program under cargo/rustc prints the same bytes.
  Its API is two free functions, which is the shape that crosses.
- **`heck 0.5.0` — read and run.** A consumer built by bustc against `libheck…rlib` that calls
  `"FooBar".to_kebab_case()` prints `foo-bar`, because `libheck…rmeta` carries one `trait-method` row
  per heck trait — `trait-method ToKebabCase str to_kebab_case <symbol> &self 	String`. What the image
  still withholds is heck's blanket `AsKebabCase`-family impls, whose names are `withheld … generic`:
  a dependent that depends on one refuses `BUSTY002`, naming the shape, rather than answering a method
  it cannot resolve.

The `rlib read by a dependent` column of the table is the harness's own narrower question — is there
a crate in *this tree* that compiles and depends on it — and it answers `unproven` for `itoa` and
`ryu` because nothing in the tree both depends on them and compiles. The probe above is the stronger
claim where one exists, and says nothing where one does not.

**`clap_derive`'s row is about the harness's coverage, not about `heck`.** cargo's resolver has the
edge, so the column counts it, but `clap_derive`'s own first wall is `proc-macro2` — clearing `heck`
moves no crate here. `heck`'s fanout to a *usable* consumer in this tree is zero.

## 3. Reading it

- **The first wall** is the refusal cargo reported first for that crate, with
  the diagnostic's own code and span — never a phrase matched out of a message.
- **`blocked`** means cargo never reached the crate because a dependency
  refused; the table names which.
- **The ratio is over the crates both arms compiled, and the row says so.** Eleven crates read
  8.00x own-basis on one rep in this run, below the 10x bar; the tree itself has no ratio because no
  arm has finished it with bustc, and the programme's figure is a tree figure.
- **"Floor" means two different things near this page, and neither is the bar.** The *bar* is a
  tenth of the reference arm's own peak — the largest peak that still clears 10x, which
  `check_bar.py` reads per rung — and the *noise floor* is `noise_floor_kb`, the smallest paired
  difference a row may claim (a run-to-run spread in kB, not a peak). `base / 10` is a headroom
  number a change is measured against; the noise floor is whether the instrument can resolve the
  change at all. The last bullet's "floor" is a third sense: the process's own floor.
- **A refused crate's peak is a lower bound, not a cost.** Each unit stopped at its first wall, so
  what it spent is what the pipeline had reached when it gave up, not what compiling the crate would
  need — and the floor is one of them: a trivial crate through bustc measures about 15 MiB.

## 4. The count is a floor, and the lane holds it

The number this page is quoted for drifted three times in one night — 11 of 22, then 10,
then 11 — and each of the three was a hand-run over whatever trunk and whatever binary was
to hand. The artifacts did say which binary each run used (`§0`), but nobody read them
three hours later, and no file could say whether the last number was worse than the first.
So the count is now a fact in CI, in the shape this repository already uses for the
conformance corpus: **a committed minimum that only rises, and a lane that measures the
tree against it.**

```
./scripts/crate_census.py run --text           # measure, judge, print the one line and the table
./scripts/crate_census.py --check --text       # a branch: prove the committed floor did not fall
./scripts/crate_census.py --write --as-writer --artifact distance-run.json   # the writer: raise it
./scripts/crate_census.py --mutate --text      # every rule proved to fail on its own mutation
```

`--write` is the derive writer's (`scripts/derive_publish.py`, `.github/workflows/derive.yml`)
and nobody else's: it reads the census artifact the landing's own push uploaded. A person
running it by hand is reproducing a raise, not deciding one.

### The floor

`distance/floor.json` is `compiled` and the `crate version` names it is the count of, and
four things that make a raise a measurement rather than an opinion: the tree's
`lockfile_sha256`, the `rustc` the reference arm ran, `--profile`/`--jobs`, and the
`measured` block naming the sha and the bustc md5 the raise came from.

**The floor only rises.** `--write` refuses a measurement below it, and refuses without
`--as-writer` — the same two doors `scripts/conformance.py --write` has, for the same
reason: a raise is a decision somebody made from a census of its own, not a side effect of
a run. `--check` with no artifact is a branch's half and reads no compiler at all: the
branch's floor against master's through `git show`, refusing a lower count or a name that
left the list, by name. That is the whole of the floor a pull request can pay for; a census
is 22 crates twice and it belongs on master.

**The raise is the writer's, from the trunk's own census.** `census` publishes the per-crate
table for every master push, and the derive writer reads that artifact and raises the floor
from it (`scripts/crate_census.py --write --as-writer`) — no second 22-crate build, and the
number keeps its provenance because the floor records the artifact's sha and bustc md5. A
landing with no artifact is a skip with a sentence, never a number. The lane itself never
fails a landing for slack: a crate that starts compiling must not redden the trunk, and a
floor a person has to raise by hand is a floor that lags.

**A crate that leaves the compiled set fails by name**, with the status and the wall it
stopped at rather than a total that moved:

```
10 of 22 crates compile at 77a4a431e with bustc 9413ab2c, rustc 1.96.1, --profile release --jobs 1; 2 of the 10 are consumable
floor: 10 compiled in distance/floor.json, met exactly
```

### Two counts, named, and only one of them floored

- **`compiled`** — crates cargo reported an artifact for. **This is the floored number.**
- **`consumable`** — of those, the crates a *dependent that also compiled* read the
  metadata of. At `77a4a431e` it is **2 of the 10** (`memchr`, `unicode-ident`): the other
  eight compiled and nothing in the tree that compiles could call into them, `proc-macro2`
  included because `quote` refuses. It is published on every line and in the artifact and it
  is **not** floored, on purpose: it moves when a dependent refuses for its own reason, so a
  floor on it would fail a landing for a crate that is not the one that moved. A crate that
  compiles and cannot be called is not a crate unit, and that is a different (and larger)
  defect than a crate that stopped compiling — conflating the two is how "11 of 22" came to
  sound like more than it is.

### What it refuses to publish

A count is a number people quote, so it is only published from a run that can pin what it
measured. Each of these is a refusal, not a warning:

- **no build manifest beside the binary**, or one describing another build → `unpinned`,
  and the floor refuses it (`§0`);
- **a binary built at another commit** — `checkout_matches: false`;
- **a reference arm on another rustc** than `compiler/rust-toolchain.toml` pins. The tree is
  staged outside `compiler/`, where rustup applies no pin, so `crate_census.py run` names
  the pin in the child's environment rather than trusting the host's default (a hosted
  image ships `stable`, which moves);
- **a `Cargo.lock` that resolved other crate versions** — a different tree, named as such,
  with `--repin` the deliberate way through;
- **a target directory this run did not create** — a warm `target/` reports `Fresh` for
  crates it never compiled;
- **a second census in the same checkout.** `distance/work` is one directory for the whole
  checkout and `stage_tree()` wipes it at the start of every attempt, so two overlapping runs
  delete each other's trees: measured here, that left a field of **20 crates where the tree has
  22** — the two blocked behind a refusal were never reported — and a count over a short field
  reads as if it went up. `crate_census.py run` takes a lock (`distance/.census-lock`) and the
  second run refuses, naming the pid that holds it; a lock whose process is gone is taken over,
  so a replaced machine needs no cleanup by hand;
- **a rerun that disagrees with itself.** `--attempt-reps 2` attempts the tree twice, each
  with a fresh copy of it, a fresh `CARGO_TARGET_DIR` and a fresh `TMPDIR`, and
  `tree_distance.py`'s `determinism` block records both counts and every crate whose status
  moved. Two attempts of one sha that disagree have no number to offer — the difference is
  in the instrument, not in the tree — so the run exits 2 and `--text` prints the
  disagreement instead of the summary line.

### The lane

`census` in `.github/workflows/busty.yml`: on a push to `master` and on a
`workflow_dispatch`, **never on a pull request** — it builds 22 crates twice and gates no
merge, so it never takes a runner from a lane a merge blocks on. It builds release `bustc`
with `scripts/build_manifest.py` (a plain `cargo build --release`, not
`-p busty-driver --bin bustc`, because the narrow form runs a stale `busty-macro-host` and
invents refusals), runs `./scripts/crate_census.py run --jobs 1 --attempt-reps 2`, uploads
`distance-run.json`, `distance-census.json` and the rendered table, and prints both counts
in the step summary.

Wall: the two-attempt census is **42-67 s** on a 1 vCPU cloud box (`cox.local` class, load
1.0-1.9), of which the rustc reference arm is 21-23 s and each bustc attempt 7.5-8.5 s at
`--jobs 1`; the lane's own build is the long part, and it is the same one `distance` pays.
