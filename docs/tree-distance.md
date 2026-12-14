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

| crate | status | first wall | code | rustc peak (MiB) | bustc peak (MiB) | rlib consumable |
| --- | --- | --- | --- | --- | --- | --- |
| anstyle 1.0.15 | refused | color.rs:3 | BUSTY002 | 118.8 | 16.8 | - |
| anyhow 1.0.105 | refused | build.rs:110 | E0599 | 141.5 | 16.7 | - |
| clap 4.6.10 | blocked (anstyle) | - | - | 66.9 | - | - |
| clap_builder 4.6.10 | blocked (anstyle) | - | - | 268.7 | - | - |
| clap_derive 4.6.9 | blocked (heck) | - | - | 217.7 | - | - |
| clap_lex 1.1.2 | refused | lib.rs:287 | BUSTY002 | 130.5 | 14.8 | - |
| csv 1.4.0 | blocked (memchr) | - | - | 167.9 | - | - |
| csv-core 0.1.13 | blocked (memchr) | - | - | 119.3 | - | - |
| heck 0.5.0 | refused | kebab.rs:3 | BUSTY002 | 110.2 | 15.1 | - |
| itoa 1.0.19 | refused | lib.rs:186 | E0428 | 109.7 | 15.0 | - |
| json2csv 0.1.0 | blocked (anyhow) | - | - | 186.5 | - | - |
| memchr 2.8.4 | refused | memchr.rs:302 | BUSTY002 | 165.3 | 22.8 | - |
| proc-macro2 1.0.107 | refused | build.rs:183 | E0599 | 172.3 | 16.7 | - |
| quote 1.0.47 | blocked (build script compiled) | - | - | 127.1 | 16.5 | - |
| ryu 1.0.23 | refused | mod.rs:30 | BUSTY002 | 104.4 | 17.8 | - |
| serde 1.0.230 | refused | build.rs:25 | E0599 | 153.6 | 15.4 | - |
| serde_core 1.0.230 | refused | build.rs:22 | E0599 | 266.4 | 15.3 | - |
| serde_derive 1.0.230 | blocked (proc-macro2) | - | - | 263.9 | - | - |
| serde_json 1.0.157 | refused | build.rs:25 | E0599 | 212.9 | 15.4 | - |
| syn 3.0.10 | blocked (proc-macro2) | - | - | 289.5 | - | - |
| unicode-ident 1.0.27 | refused | lib.rs:276 | BUSTY002 | 96.8 | 22.0 | - |
| zmij 1.0.23 | refused | build.rs:41 | E0599 | 120.6 | 16.5 | - |

22 crates, 0 compiled, 13 refused, 9 blocked.
reference: 3 reps, peak 289.5 MiB on syn, spread 1.4%; attempt peak 22.8 MiB over the 13 crates it reached.

## 3. Reading it

- **The first wall** is the refusal cargo reported first for that crate, with
  the diagnostic's own code and span — never a phrase matched out of a message.
- **`blocked`** means cargo never reached the crate because a dependency
  refused; the table names which.
- **`rustc peak`** and **`bustc peak`** are the compiler's own address-space
  high-water mark (`VmHWM`), not the `wait4` reading: `ru_maxrss` on a build
  script includes the `llc` and `cc` it spawned, and charging a compiler for its
  linker is how a 16 MiB compile reads as 64 MiB. The artifact keeps both
  (`peaks_kb` and `tree_peaks_kb`).
- **The RSS ratio is absent, and the row says so.** A ratio needs crates both
  arms compiled; nothing compiles here but one `build.rs`. The reference arm is
  measured and kept: rustc's peak for this tree at `-j1`, release profile, is
  its largest crate, repeated three times with a spread under 2%. The ratio the
  programme wants is that peak over a *finished* bustc build, which does not
  exist yet.
- **A refused crate's peak is a lower bound, not a cost.** Each of those units
  stopped at its first wall, so its 15-23 MiB is what the pipeline had spent when
  it gave up, not what compiling the crate would need. They are in the table
  because they are the only readings there are, and the floor is one of them: a
  trivial crate through bustc measures 15.4 MiB, so a crate refused at 14.8 MiB
  had not reached anything expensive yet.
