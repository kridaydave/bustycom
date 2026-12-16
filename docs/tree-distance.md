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
./scripts/tree_distance.py run --text          # the table below
./scripts/tree_distance.py run --reps 3        # with a noise reading on the reference
```

The CI job `distance` runs it on the nightly schedule, on a `workflow_dispatch`, and on a
pull request labelled `heavy`, and uploads `distance-run.json`. It does not run on every
landing: a landing pays `build` and the corpus gate and nothing else (see the `distance`
job's comment in `.github/workflows/busty.yml`), so the series here is nightly points, not
one per merge.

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

Measured by the harness, not asserted from a build: `./scripts/tree_distance.py run --jobs 1
--bustc compiler/target/release/bustc` at `8a7c9454` plus the change that makes an `unsafe` block reach
a closure written inside it, on a 2 vCPU / 8 GiB cloud host at load 1.65–1.71, cargo 1.99.0 /
rustc 1.99.0, `bustc` md5 `08405ab3…`, two reps reading the same row. The per-crate rows come from
cargo's own `--message-format=json`: a status is whether an artifact was reported, a wall is the
diagnostic's code and span.

**A refusal with no span is not a usage error.** The stage a crate stops in has no location to
point at whenever the item it refuses has none: codegen says `BUSTY001` on the dummy span for an
item it cannot lower, and `heck` 0.5.0's first wall is exactly that — a store of 12 bytes into an
8-byte destination, def 1447. A refused *argument* is `BUSTY002` on that same dummy span, and a
codegen wall that named its construct is `BUSTY002` too, so neither the code nor the span says
which of the two a refusal is. The harness asks the compiler: the crate's own argv is replayed
with every option intact and only the source swapped for a trivial one — `fn main() {}` and a
plain function, accepted as a lib, a bin and a proc-macro — so an argv the parser refuses is
refused again while a wall inside the crate does not follow it there. `usage` in a row therefore
means the compiler refused the command line it was handed, and a spanless wall it does not call
an argument refusal is filed as `unit: "crate"`.

Re-measured at `9d861badd` — release `bustc` md5 `8ac4ad50…` (mtime 2026-12-15 09:11), on
`poopmachine` at load 19, one rep, `--jobs 1`, cargo 1.100.1 / rustc 1.100.1 — the compiled set
is the same five crates and four refusals now stop at a later wall than the rows below first
named; the table carries those walls. The peaks and the ratio are the earlier quiet-host
reading and are not re-claimed from this run.

| crate | status | first wall | construct | rlib read by a dependent |
| --- | --- | --- | --- | --- |
| anstyle 1.0.15 | compiled | - | - | unproven |
| anyhow 1.0.105 | refused | error.rs:723 | `BUSTY002` an instantiation of `ErrorImpl`, a type declared without a layout this build can build | - |
| clap 4.6.10 | blocked (clap_lex) | - | - | - |
| clap_builder 4.6.10 | blocked (clap_lex) | - | - | - |
| clap_derive 4.6.9 | blocked (proc-macro2) | - | - | - |
| clap_lex 1.1.2 | refused | lib.rs:392 | `E0277` the trait bound `Cow<str>: Display` is not satisfied | - |
| csv 1.4.0 | blocked (memchr, serde_core) | - | - | - |
| csv-core 0.1.13 | blocked (memchr) | - | - | - |
| heck 0.5.0 | compiled | - | - | read and run |
| itoa 1.0.19 | compiled | - | - | unproven |
| json2csv 0.1.0 | blocked (anyhow, clap, csv, serde, serde_json) | - | - | - |
| memchr 2.8.4 | refused | packedpair/mod.rs:94 | `E0599` no method named `map_or` on `Option<&u8>` | - |
| proc-macro2 1.0.107 | refused | detection.rs:2 | `BUSTY002` an import of `std::sync::Once`: `std::sync` ships as a module and `Once` is not built in it yet | - |
| quote 1.0.47 | blocked (proc-macro2) | - | - | - |
| ryu 1.0.23 | compiled | - | - | unproven |
| serde 1.0.230 | blocked (serde_core) | - | - | - |
| serde_core 1.0.230 | refused | lib.rs:106 | `BUSTY002` an import of `std::collections::BinaryHeap` | - |
| serde_derive 1.0.230 | blocked (proc-macro2) | - | - | - |
| serde_json 1.0.157 | blocked (memchr, serde_core, zmij) | - | - | - |
| syn 3.0.10 | blocked (proc-macro2) | - | - | - |
| unicode-ident 1.0.27 | compiled | - | - | read and run |
| zmij 1.0.23 | refused | lib.rs:905 | `BUSTY002` constant expression required: `STATIC_DATA` is initialised with a call | - |

22 crates, 5 compiled, 6 refused, 11 blocked by a refused dependency; 14 reached.
attempt 4.4 s / reference 16.6 s, one rep each, `--jobs 1`.

**A first wall is not a size.** Every refusal here is between one and eight errors (`anyhow` reports
eight), and the wall a crate stops at is not where it would stop next: patch-forward (copy the crate,
shim the wall, rebuild) took the stopping points of the earlier run to proc-macro2 at three
mechanisms, serde_core at ~47 errors, clap_lex at one element type, zmij at a `Display` impl row, and
`anyhow` to six mechanisms at once, 21 of its 46 errors being the `dyn Trait` representation. Four of
the first walls that reading started from — `anyhow`, `clap_lex`, `memchr` and `zmij` — have since
crossed, and each of those crates now stops deeper, at the wall the table names.

**The ratio, and its scope.** Over the five crates both arms compile, the own-basis peak is **9.79x**
(rep 1: rustc 115 268 kB, bustc 11 776 kB, `VmHWM`) and **9.77x** (rep 2: 116 100 / 11 880). Five crates
of 100–300 lines on a 2 vCPU cloud box, and **below 10x on this scope**, not a claim about the tree:
nothing compiles the tree through bustc, so there is no tree ratio to state (whole-tree peaks
284 276 kB rustc / 30 560 kB bustc are what the arms spent, not a comparison).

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
- **The ratio is over the crates both arms compiled, and the row says so.** Five crates of 100–300
  lines sit at 9.79x / 9.77x own-basis across two reps; the tree itself has no ratio because no arm has
  finished it with bustc, and the programme's figure is a tree figure.
- **A refused crate's peak is a lower bound, not a cost.** Each unit stopped at its first wall, so
  what it spent is what the pipeline had reached when it gave up, not what compiling the crate would
  need — and the floor is one of them: a trivial crate through bustc measures about 15 MiB.
