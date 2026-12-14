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
an error whose span is the dummy file). 101 distinct specs over this tree and
**every one is accepted**; the seven marked `not probed` are structural
(`--crate-name`, `--crate-type`, `--out-dir`, `--extern`, `-C metadata`,
`-C extra-filename`, `-L dependency=`), whose values are per-crate paths and
hashes. Nothing refuses with a usage error.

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

Measured by the harness, not asserted from a build: `./scripts/tree_distance.py run --text --jobs 1
--bustc compiler/target/release/bustc` at `b44757a` (master `5ee1f018` plus #631, which builds
`String::with_capacity` and touches no crate in this table's first walls), on a 2 vCPU cloud host at
load 0.65, cargo 1.99.0 / rustc 1.99.0, `bustc` md5 `3f577bc0…`. The per-crate rows come from cargo's
own `--message-format=json`: a status is whether an artifact was reported, a wall is the diagnostic's
code and span.

| crate | status | first wall | construct | rlib read by a dependent |
| --- | --- | --- | --- | --- |
| anstyle 1.0.15 | refused | effect.rs:325 | `BUSTY002` a by-value method receiver on a place that is not a local (`w.n.take()`) | - |
| anyhow 1.0.105 | refused | lib.rs:286 | `E0432` unresolved import `anyhow` | - |
| clap 4.6.10 | blocked (anstyle, clap_lex) | - | - | - |
| clap_builder 4.6.10 | blocked (anstyle, clap_lex) | - | - | - |
| clap_derive 4.6.9 | blocked (proc-macro2) | - | - | - |
| clap_lex 1.1.2 | refused | lib.rs:498 | `E0282` `None` takes its payload's type from the place it is used | - |
| csv 1.4.0 | blocked (memchr, serde_core) | - | - | - |
| csv-core 0.1.13 | blocked (memchr) | - | - | - |
| heck 0.5.0 | compiled | - | - | read, no method callable |
| itoa 1.0.19 | compiled | - | - | unproven |
| json2csv 0.1.0 | blocked (anyhow, clap, csv, serde, serde_json) | - | - | - |
| memchr 2.8.4 | refused | searcher.rs:267 | `BUSTY002` a type alias is a `unsafe fn(…) -> Option<usize>` | - |
| proc-macro2 1.0.107 | refused | parse.rs:10 | `BUSTY002` an import of `core::str::Bytes`: `core::str` ships as a module and `Bytes` is not built in it yet | - |
| quote 1.0.47 | blocked (proc-macro2) | - | - | - |
| ryu 1.0.23 | compiled | - | - | unproven |
| serde 1.0.230 | blocked (serde_core) | - | - | - |
| serde_core 1.0.230 | refused | lib.rs:106 | `BUSTY002` an import of `std::collections::BinaryHeap` | - |
| serde_derive 1.0.230 | blocked (proc-macro2) | - | - | - |
| serde_json 1.0.157 | blocked (memchr, serde_core, zmij) | - | - | - |
| syn 3.0.10 | blocked (proc-macro2) | - | - | - |
| unicode-ident 1.0.27 | compiled | - | - | read and run |
| zmij 1.0.23 | refused | lib.rs:279 | `E0437` `type DecUnshuffledType` is not a member of trait `FloatTraits` | - |

22 crates, 4 compiled, 7 refused, 11 blocked by a refused dependency; 14 reached.
attempt 3.8 s / reference 17.8 s, one rep each, `--jobs 1`.

**The ratio, and its scope.** Over the four crates both arms compile, the own-basis peak is **11.22x**
(rustc 107 692 kB, bustc 9 600 kB, `VmHWM`). Four crates of 100–300 lines on a 2 vCPU cloud box, not
a claim about the tree: nothing compiles the tree through bustc, so there is no tree ratio to state
(whole-tree peaks 284 028 kB rustc / 29 768 kB bustc are what the arms spent, not a comparison).

### What `compiled` does not say

A compiled row means an `rlib` and an `rmeta` were emitted. It does not mean a dependent can **use**
the crate, and this build's image is why: it carries the public functions, structs, constants, traits,
modules and macros, and no impls or methods at all (`compiler/crates/busty-meta/src/lib.rs`, the
module's own opening page). Measured on the two crates whose dependency-free APIs make the difference
visible:

- **`unicode-ident 1.0.27` — read and run.** A consumer built by bustc against `libunicode_ident.rlib`
  and run prints `true false true false`; the same program under cargo/rustc prints the same bytes.
  Its API is two free functions, which is the shape that crosses.
- **`heck 0.5.0` — read, no method callable.** A consumer that calls `"FooBar".to_kebab_case()`
  refuses `BUSTY002 … the impl such a call runs is that crate's own`. An inherent method is `E0599`,
  a derived `Clone` is `E0599`, a derived `Debug` is `E0277`; a public field and a free function are
  fine. So a dependency's *methods* are the wall behind every compiled crate that is then used, and it
  is one mechanism, not a list of crates.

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
- **The ratio is over the crates both arms compiled, and the row says so.** Four crates of 100–300
  lines sit at 11.22x own-basis; the tree itself has no ratio because no arm has finished it with
  bustc, and the programme's figure is a tree figure.
- **A refused crate's peak is a lower bound, not a cost.** Each unit stopped at its first wall, so
  what it spent is what the pipeline had reached when it gave up, not what compiling the crate would
  need — and the floor is one of them: a trivial crate through bustc measures about 15 MiB.
