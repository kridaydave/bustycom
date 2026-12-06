# The compatibility tail, measured on blueline

`blueline` is the rewrite's first test object: a release-diff review desk for the package install
line, edition 2024<!--compat:derived.root_edition-->, about thirty direct dependencies. This page answers one
question before any compiler code exists — **what does compiling that exact tree require?** — by
counting, not by memory.

**Basis, once for the page.** Every figure here is a field of
[`experiments/compat-inventory/results/inventory.json`](../experiments/compat-inventory/results/inventory.json).
That artifact comes from resolving the locked tree for the host, running `cargo check --locked` with
`RUSTC_WRAPPER` recording every rustc invocation, and counting the Rust each unit read with a `syn`
visitor in [`experiments/compat-inventory/census`](../experiments/compat-inventory/census). A file is
in the inventory because rustc opened it; a count exists because a syntax node was there. The
instrument is checked against a fixture of known counts (`census/tests/known_counts.rs`);
`scripts/check_compat_claims.py` re-derives this page from the artifact and fails on any drift, and
its `--mutate` mode edits every published number one at a time to prove the check has teeth. A figure
in the prose carries the field it came from in an invisible anchor, so prose numbers are re-derived
like table cells are.

<!-- compat:provenance (rendered from results/inventory.json by scripts/check_compat_claims.py; re-derived and compared here) -->
| the artifact behind this page | value |
|---|---|
| repository | `https://github.com/kridaydave/blueline.git` |
| commit | `aeb21c7b0b016d83613efe890a18004cb5346725` |
| `Cargo.lock` sha256 | `18ca91c22acdccf077b1732daa70626bcd3c824950bfe62b070b42978bf48d4a` |
| host triple | `x86_64-unknown-linux-gnu` |
| compiler | `rustc 1.100.1 (20ddd0171 2026-11-25)` |
| cargo | `cargo 1.100.1 (3acc79c0c 2026-11-05)` |
| what was run | `cargo check --locked` |
<!-- /compat:provenance -->

Two rules this page keeps. **No difficulty judgement appears without the count that motivates it**;
where a feature is called decisive, the counts that force it are in the same paragraph. **Nothing in
the feature list is optional**: the bar is the whole tree, so the union of what the crates need *is*
the v1 surface, and the only sequencing question is which piece has to exist before the next crate
can compile.

## 1. The object, counted

<!-- compat:tree (rendered from results/inventory.json by scripts/check_compat_claims.py; re-derived and compared here) -->
| the tree | count |
|---|---:|
| crates compiled | 138 |
| cargo units (rustc invocations by cargo) | 164 |
| `.rs` files read | 1,643 |
| lines of Rust read | 732,790 |
| editions | `2021` ×79, `2018` ×33, `2024` ×15, `2015` ×11 |
| proc-macro crates | 9 |
| crates with a `build.rs` | 20 |
| rustc invocations a build script made itself | 5 |
| what the root crate itself needs | `closures`, `derive-macros`, `dyn-trait-objects`, `impl-trait`, `let-chains`, `let-else` |
<!-- /compat:tree -->

The lockfile resolves more packages than a build of this platform compiles; only the compiled set is
here. `blueline` itself is one of the 138<!--compat:tree.crates--> crates, at edition 2024<!--compat:derived.root_edition-->; the
tree around it is mostly older, which is why more than one edition appears.

## 2. The minimum surface, itemized

Every crate in the table below has to compile, so every row is part of v1. The counts are crates, not
occurrences: a cluster is listed because that many crates contain at least one construct of it.

<!-- compat:features (rendered from results/inventory.json by scripts/check_compat_claims.py; re-derived and compared here) -->
| cluster | crates | lines | counted as |
|---|---:|---:|---|
| `closures` | 114 | 695,310 | `closures` |
| `macro-rules` | 78 | 548,568 | `item_macro_rules` (`macro_rules!` definitions) |
| `unsafe` | 75 | 444,923 | `unsafe_fns` + `unsafe_blocks` + `unsafe_impls` + `unsafe_traits` |
| `impl-trait` | 69 | 533,899 | `impl_trait` + `impl_trait_ret` + `tait` |
| `raw-pointers` | 50 | 362,716 | `raw_ptr_types` |
| `no-std` | 49 | 293,576 | `no_std_files` (`#![no_std]`) |
| `dyn-trait-objects` | 42 | 444,934 | `dyn_types` |
| `const-generics` | 29 | 361,025 | `gp_const` (const generic parameters) |
| `let-else` | 21 | 247,395 | `let_else` |
| `build-script` | 20 | 162,762 | the crate has a `build.rs` the build runs |
| `derive-macros` | 16 | 135,362 | a `#[derive(...)]` naming a derive a proc-macro crate defines |
| `hrtb` | 16 | 251,769 | `hrtb` (a `for<...>` bound) |
| `proc-macro-host` | 9 | 21,695 | the crate itself is `--crate-type proc-macro` |
| `ffi-extern` | 6 | 62,211 | `item_foreign_mod` + `foreign_fns` + `abi_fns` |
| `unions` | 6 | 58,989 | `item_union` |
| `gat` | 4 | 35,133 | associated types with generics |
| `let-chains` | 4 | 74,628 | `let_chains` |
| `attr-macros` | 2 | 13,977 | a non-builtin attribute a proc-macro crate's attribute macro owns |
| `c-toolchain` | 2 | 29,750 | its `build.rs` drives `cc` or `cmake` |
| `c-variadic` | 2 | 22,605 | `variadic_fns` |
<!-- /compat:features -->

<!-- compat:universal (rendered from results/inventory.json by scripts/check_compat_claims.py; re-derived and compared here) -->
No cluster is needed by every one of the 138 crates. Needed by none of them: `async`, `nightly`, `specialization`, `unsafe-attrs-2024`.
<!-- /compat:universal -->

The base — item and type definitions, `impl` blocks, generics, bounds, pattern matching on
enums — is not a row in that table, because it is not optional: every crate has it. What the table
lists is the surface on top of that base, which is why no single cluster is universal and why the
absence of one is still fatal to the crates that need it.

Read the first row and the last row together. Closures are in 114<!--compat:features.closures.count--> crates —
almost every crate in the tree, because iterator chains and `sort_by` are written with them. The
rarest cluster in the table is still a hard gate on whatever crate needs it: 6<!--compat:features.unions.count-->
crates contain a `union`, and a compiler that refuses unions does not compile the tree.

## 3. Which crates force what

<!-- compat:tail (rendered from results/inventory.json by scripts/check_compat_claims.py; re-derived and compared here) -->
| crate | lines | surface it needs |
|---|---:|---|
| `ring` 0.17.14 | 24,940 | `build-script`, `c-toolchain`, `closures`, `const-generics`, `dyn-trait-objects`, `ffi-extern`, `hrtb`, `impl-trait`, `macro-rules`, `no-std`, `raw-pointers`, `unions`, `unsafe` |
| `icu_provider` 2.2.0 | 4,435 | `closures`, `const-generics`, `derive-macros`, `dyn-trait-objects`, `gat`, `hrtb`, `let-else`, `macro-rules`, `raw-pointers`, `unsafe` |
| `rustls` 0.23.46 | 42,060 | `build-script`, `closures`, `const-generics`, `dyn-trait-objects`, `hrtb`, `impl-trait`, `let-else`, `macro-rules`, `no-std`, `raw-pointers` |
| `zerovec` 0.11.6 | 8,667 | `closures`, `const-generics`, `derive-macros`, `hrtb`, `impl-trait`, `let-else`, `macro-rules`, `raw-pointers`, `unions`, `unsafe` |
| `anyhow` 1.0.104 | 4,055 | `build-script`, `closures`, `dyn-trait-objects`, `impl-trait`, `let-else`, `macro-rules`, `no-std`, `raw-pointers`, `unsafe` |
| `libsqlite3-sys` 0.39.1 | 4,810 | `build-script`, `c-toolchain`, `c-variadic`, `closures`, `ffi-extern`, `let-chains`, `macro-rules`, `raw-pointers`, `unsafe` |
| `proc-macro2` 1.0.107 | 5,494 | `build-script`, `closures`, `dyn-trait-objects`, `impl-trait`, `let-else`, `macro-rules`, `no-std`, `raw-pointers`, `unsafe` |
| `rusqlite` 0.41.1 | 11,849 | `closures`, `const-generics`, `dyn-trait-objects`, `ffi-extern`, `impl-trait`, `let-else`, `macro-rules`, `raw-pointers`, `unsafe` |
| `syn` 2.0.119 | 41,163 | `closures`, `const-generics`, `dyn-trait-objects`, `hrtb`, `impl-trait`, `macro-rules`, `no-std`, `raw-pointers`, `unsafe` |
| `syn` 3.0.3 | 30,693 | `closures`, `const-generics`, `dyn-trait-objects`, `hrtb`, `impl-trait`, `macro-rules`, `no-std`, `raw-pointers`, `unsafe` |
| `hashbrown` 0.17.1 | 18,888 | `closures`, `const-generics`, `dyn-trait-objects`, `impl-trait`, `let-else`, `macro-rules`, `raw-pointers`, `unsafe` |
| `icu_locale_core` 2.2.0 | 9,981 | `closures`, `const-generics`, `derive-macros`, `hrtb`, `impl-trait`, `let-else`, `macro-rules`, `unsafe` |
| `icu_properties` 2.2.0 | 9,186 | `attr-macros`, `closures`, `derive-macros`, `gat`, `hrtb`, `impl-trait`, `let-else`, `macro-rules` |
| `indexmap` 2.14.0 | 9,287 | `closures`, `const-generics`, `dyn-trait-objects`, `impl-trait`, `macro-rules`, `no-std`, `raw-pointers`, `unsafe` |
| `libc` 0.2.189 | 17,795 | `build-script`, `c-variadic`, `closures`, `const-generics`, `ffi-extern`, `macro-rules`, `raw-pointers`, `unsafe` |
<!-- /compat:tail -->

The long tail is not a language feature. It is three specific pieces of machinery, and the counts
say so:

**Proc-macro derives.** 6,185<!--compat:totals.attrs_derive_entries--> `#[derive(...)]` entries in the tree, and
16<!--compat:features.derive-macros.count--> of the 138<!--compat:tree.crates--> crates name at least one derive that a
proc-macro crate defines. The derives and the proc-macro crate that defines each are in the table in
§4.1. There is no subset of the tree that avoids them: `serde_derive`, `clap_derive` and
`thiserror-impl` are unconditionally in blueline's own manifest.

**Build scripts.** 20<!--compat:tree.build_scripts--> crates run one, printing
43<!--compat:build_scripts_detail.directives.rustc-cfg--> `cargo:rustc-cfg` and
56<!--compat:build_scripts_detail.directives.rustc-check-cfg--> `cargo:rustc-check-cfg` directives between them,
and 2<!--compat:features.c-toolchain.count--> of them drive a C toolchain — `rusqlite`'s bundled SQLite and
`ring`'s assembly. §4.2 has the directive and by-tool tables.

**FFI.** 1,095<!--compat:totals.foreign_fns--> foreign function declarations across 6<!--compat:features.ffi-extern.count-->
crates. Most are `libc`'s, which is where `rusqlite`'s C boundary and `ring`'s entropy calls end up.

The artifact carries both directions of the mapping: `features.<cluster>.crates` names every crate
that needs a cluster, and `crates[].needs` lists every cluster a crate needs. The table below is the
top of that ranking, not the whole of it — the per-crate blocker list for all of them is one query
away:

```sh
jq -r '.crates[] | "\(.name)\t\(.needs|join(","))"' experiments/compat-inventory/results/inventory.json
```

## 4. The problems that decide whether this is achievable

### 4.1 Proc-macro hosting is the spine, not the tail

<!-- compat:derives (rendered from results/inventory.json by scripts/check_compat_claims.py; re-derived and compared here) -->
| derive | uses | defined by |
|---|---:|---|
| `Debug` | 1,514 | _the language_ |
| `Clone` | 1,428 | _the language_ |
| `Copy` | 818 | _the language_ |
| `PartialEq` | 725 | _the language_ |
| `Eq` | 637 | _the language_ |
| `Hash` | 204 | _the language_ |
| `Default` | 201 | _the language_ |
| `PartialOrd` | 141 | _the language_ |
| `Ord` | 140 | _the language_ |
| `Deserialize` | 134 | `serde_derive` |
| `Serialize` | 105 | `serde_derive` |
| `Bake` | 32 | _no defining crate in this tree_ |
| `Yokeable` | 27 | `yoke-derive` |
| `ZeroFrom` | 22 | `zerofrom-derive` |
| `Error` | 16 | `thiserror-impl` |
| `TypeInfo` | 12 | _no defining crate in this tree_ |
| `Display` | 9 | `displaydoc` |
| `ValueEnum` | 6 | `clap_derive` |
| `Arbitrary` | 4 | _no defining crate in this tree_ |
| `Subcommand` | 4 | `clap_derive` |
| `EnumIter` | 2 | _no defining crate in this tree_ |
| `Parser` | 2 | `clap_derive` |
| `EnumCountMacro` | 1 | _no defining crate in this tree_ |
| `ULE` | 1 | `zerovec-derive` |

Proc-macro crates that define a derive in this table: `clap_derive`, `displaydoc`, `serde_derive`, `thiserror-impl`, `yoke-derive`, `zerofrom-derive`, `zerovec-derive`.
<!-- /compat:derives -->

9<!--compat:tree.proc_macro_crates--> crates in the tree are `--crate-type proc-macro`, and the derive table is
what they are for. Hosting them is not "expansion support": it means compiling a dylib for the host,
loading it in the compiler process, and giving it a `proc_macro` bridge (token streams, spans,
hygiene, source-file identity) faithful enough that the macros produce code the compiler then
type-checks. The tree also expects the compiler to be callable as a subroutine:
5<!--compat:tree.foreign_units--> rustc invocations in this build were made by build scripts probing compiler
behaviour, which is the same bridge used backwards.

The count that makes this decisive rather than annoying: 16<!--compat:features.derive-macros.count--> crates use
a derive a proc-macro crate defines. In the table above the nine derives the language provides come
first, and behind them sit the proc-macro ones — `Deserialize` (134<!--compat:maps.derives.Deserialize-->),
`Serialize` (105<!--compat:maps.derives.Serialize-->), `Error` (16<!--compat:maps.derives.Error-->), `Display`
(9<!--compat:maps.derives.Display-->), and the `clap` family (`ValueEnum` 6<!--compat:maps.derives.ValueEnum-->,
`Subcommand` 4<!--compat:maps.derives.Subcommand-->, `Parser` 2<!--compat:maps.derives.Parser-->). A v1 that expands only
built-in derives does not compile blueline's own manifest, let alone the tree.

### 4.2 Build scripts and FFI

<!-- compat:buildscripts (rendered from results/inventory.json by scripts/check_compat_claims.py; re-derived and compared here) -->
| directive | build scripts that print it |
|---|---:|
| `cargo:rustc-check-cfg` | 56 |
| `cargo:rustc-cfg` | 43 |
| `cargo:rerun-if-env-changed` | 25 |
| `cargo:rerun-if-changed` | 17 |
| `cargo:rustc-link-lib` | 7 |
| `cargo:warning` | 6 |
| `cargo:rustc-link-search` | 3 |
| `cargo:include` | 1 |
| `cargo:lib_dir` | 1 |
| `cargo:link-target` | 1 |

| tool a build script drives | build scripts |
|---|---:|
| `env-probe` | 17 |
| `rustc-probe` | 10 |
| `file-write` | 6 |
| `cc` | 2 |
| `bindgen` | 1 |
| `pkg-config` | 1 |

| process a build script runs | build scripts |
|---|---:|
| `./target/tools/windows/nasm/nasm` | 1 |
| `freebsd-version` | 1 |

The crates: `anyhow`, `crc32fast`, `generic-array`, `getrandom`, `icu_normalizer_data`, `icu_properties_data`, `libc`, `libsqlite3-sys`, `parking_lot_core`, `proc-macro2`, `quote`, `ring`, `rusqlite_migration`, `rustix`, `rustls`, `serde`, `serde_core`, `serde_json`, `thiserror`, `zmij`.
<!-- /compat:buildscripts -->

A build script is a program the compiler's build system must compile *and run*, with the crate's
environment, whose stdout changes the compile that follows. The directive counts are what that means
concretely: 43<!--compat:build_scripts_detail.directives.rustc-cfg--> lines of `rustc-cfg` decide which cfg's are
true for the crate being compiled, 7<!--compat:build_scripts_detail.directives.rustc-link-lib--> of
`rustc-link-lib` decide what the linker is given, and 2<!--compat:build_scripts_detail.tools.cc--> build scripts
invoke a C compiler whose objects are then linked into a Rust crate.

The crates that drive a C toolchain are not interchangeable bookkeeping. `libsqlite3-sys` compiles
SQLite from C source and declares the C functions it calls — 30<!--compat:totals.variadic_fns--> variadic
declarations among them, a language feature the surface therefore needs (`c-variadic` in
2<!--compat:features.c-variadic.count--> crates). `ring` compiles assembly and C for TLS. Neither
disappears under any configuration blueline supports on this platform: `rusqlite` is declared with the
`bundled` feature, and `ureq`'s default TLS backend is `rustls`, which is `ring`.

### 4.3 The trait and lifetime surface

| trait and lifetime construct | occurrences |
|---|---:|
| trait impls (`item_impl_trait`) | 8,741<!--compat:totals.item_impl_trait--> |
| traits defined (`item_trait`) | 643<!--compat:totals.item_trait--> |
| generic parameters | 17,062<!--compat:totals.generic_params--> |
| `where` clauses | 4,684<!--compat:totals.where_clauses--> |
| trait bounds | 15,957<!--compat:totals.bounds--> |
| of which relaxed (`?Sized`) | 1,663<!--compat:totals.bounds_relaxed--> |
| higher-ranked bounds (`for<...>`) | 169<!--compat:totals.hrtb--> |
| `dyn` trait objects | 798<!--compat:totals.dyn_types--> |
| associated types in traits | 211<!--compat:totals.trait_item_type--> |
| associated type bindings (`Iterator<Item = T>`) | 700<!--compat:totals.assoc_bindings--> |
| `impl Trait` in argument and return position | 875<!--compat:totals.impl_trait--> |
| of which in return position | 221<!--compat:totals.impl_trait_ret--> |
| generic associated types | 6<!--compat:totals.gat--> |
| closure expressions | 5,477<!--compat:totals.closures--> |
| explicit lifetimes | 18,473<!--compat:totals.lifetime_uses--> |
| of which `'static` | 2,036<!--compat:totals.lifetime_static--> |

<!-- compat:bounds (rendered from results/inventory.json by scripts/check_compat_claims.py; re-derived and compared here) -->
| trait bound | uses |
|---|---:|
| `Sized` | 1,936 |
| `FnMut` | 477 |
| `AsRef` | 393 |
| `Error` | 356 |
| `Hash` | 348 |
| `Write` | 344 |
| `Unsigned` | 336 |
| `Send` | 329 |
| `Clone` | 326 |
| `Debug` | 326 |
| `FnOnce` | 322 |
| `Sync` | 320 |
| `Visitor` | 312 |
| `Eq` | 294 |
| `Into` | 264 |
<!-- /compat:bounds -->

This is the section where a "minimum viable type system" story dies. 15,957<!--compat:totals.bounds--> trait bounds
mean trait solving is on the critical path for essentially every crate; 17,062<!--compat:totals.generic_params-->
generic parameters mean most functions and types are polymorphic; 1,663<!--compat:totals.bounds_relaxed--> relaxed
bounds and 169<!--compat:totals.hrtb--> higher-ranked bounds mean the solver cannot be a first-order lookup table;
875<!--compat:totals.impl_trait--> `impl Trait` occurrences (221<!--compat:totals.impl_trait_ret--> of them in return position)
and 798<!--compat:totals.dyn_types--> `dyn` objects mean both monomorphisation and dictionary dispatch have to
exist, because the tree uses both in the same crates.

### 4.4 `cfg` and edition variance

The tree is not one edition, and the four editions are not one problem each:

<!-- compat:editions (rendered from results/inventory.json by scripts/check_compat_claims.py; re-derived and compared here) -->
| edition | crates |
|---|---:|
| `2021` | 79 |
| `2018` | 33 |
| `2024` | 15 |
| `2015` | 11 |
<!-- /compat:editions -->

| variance | occurrences |
|---|---:|
| `#[cfg(...)]` attributes | 11,296<!--compat:totals.attrs_cfg--> |
| `#[cfg_attr(...)]` attributes | 4,120<!--compat:totals.attrs_cfg_attr--> |
| non-builtin (macro) attributes | 401<!--compat:totals.attrs_nonbuiltin--> |
| `macro_rules!` definitions | 651<!--compat:totals.item_macro_rules--> |
| tokens inside macro invocations (not parsed by this census) | 157,442<!--compat:totals.macro_tokens--> |

<!-- compat:cfgpreds (rendered from results/inventory.json by scripts/check_compat_claims.py; re-derived and compared here) -->
| cfg predicate | occurrences in the compiled files |
|---|---:|
| `feature` | 10,360 |
| `docsrs` | 2,755 |
| `target_arch` | 1,693 |
| `target_os` | 1,399 |
| `test` | 723 |
| `windows` | 270 |
| `target_pointer_width` | 252 |
| `unix` | 198 |
| `target_feature` | 186 |
| `target_endian` | 157 |
| `miri` | 148 |
| `target_env` | 141 |
<!-- /compat:cfgpreds -->

Two things follow that a design must answer rather than defer. **The file set is platform-specific**:
the inventory is the files rustc opened for the host triple above, and the same crates open different
files on Darwin or Windows — the `target_os` and `target_arch` predicates are where those branches
live. **`cfg` is not decoration**: 10,360<!--compat:maps.cfg_names.feature--> occurrences of `cfg(feature = ...)` mean
the compiler has to evaluate the feature set for every crate before it can name the module tree, and
2,755<!--compat:maps.cfg_names.docsrs--> occurrences of `cfg(docsrs)` are attributes that are false in a normal build
but still have to be parsed and carried, which is the same problem as helper attributes on derives.

### 4.5 The order of attack

Nothing in §2 is optional. The sequence below is not a phasing of the bar; it is the order in which
the bar has to be built if each step is to compile something. A crate counts as compilable only when
its own needs *and* every dependency's needs are met, so a capability that unlocks one crate can be
worth more than its own count (`libsqlite3-sys` unlocks `rusqlite`, which unlocks `blueline`).

<!-- compat:order (rendered from results/inventory.json by scripts/check_compat_claims.py; re-derived and compared here) -->
| step | cluster in | crates it makes compilable | cumulative crates | cumulative lines |
|---:|---|---:|---:|---:|
| 1 | `closures` | 3 | 6 | 4,710 |
| 2 | `unsafe` | 3 | 9 | 5,994 |
| 3 | `no-std` | 6 | 15 | 31,439 |
| 4 | `macro-rules` | 7 | 22 | 49,370 |
| 5 | `impl-trait` | 7 | 29 | 66,815 |
| 6 | `dyn-trait-objects` | 6 | 35 | 80,993 |
| 7 | `raw-pointers` | 6 | 41 | 92,087 |
| 8 | `build-script` | 8 | 49 | 99,157 |
| 9 | `const-generics` | 8 | 57 | 114,248 |
| 10 | `let-else` | 6 | 63 | 156,714 |
| 11 | `hrtb` | 6 | 69 | 246,490 |
| 12 | `proc-macro-host` | 16 | 85 | 280,691 |
| 13 | `unions` | 8 | 93 | 355,241 |
| 14 | `derive-macros` | 8 | 101 | 401,432 |
| 15 | `gat` | 5 | 106 | 456,285 |
| 16 | `attr-macros` | 6 | 112 | 483,865 |
| 17 | `ffi-extern` | 2 | 114 | 493,643 |
| 18 | `c-variadic` | 14 | 128 | 561,195 |
| 19 | `c-toolchain` | 4 | 132 | 644,928 |
| 20 | `let-chains` | 6 | 138 **(blueline compiles)** | 732,790 |
<!-- /compat:order -->

The first step is small on purpose: it is the set of constructs the *first* crate needs, and every
later row is what becomes compilable once that is in. The last row is the whole tree. `blueline`
itself first compiles at step 20<!--compat:derived.root_step--> of 20<!--compat:derived.steps-->, and that row is where the
tree closes.

## 5. What this object does not exercise

The numbers below are *measured* zeros, not omissions from a list: each is a counter that scanned
every file the build read and found nothing.

<!-- compat:absent (rendered from results/inventory.json by scripts/check_compat_claims.py; re-derived and compared here) -->
| cluster | crates that need it |
|---|---:|
| `async` | 138 |
| `nightly` | 138 |
| `specialization` | 138 |
| `unsafe-attrs-2024` | 138 |
| `c-variadic` | 136 |
| `gat` | 134 |
| `let-chains` | 134 |
| `ffi-extern` | 132 |
| `unions` | 132 |
| `hrtb` | 122 |
| `let-else` | 117 |
| `const-generics` | 109 |
| `dyn-trait-objects` | 96 |
| `no-std` | 89 |
| `raw-pointers` | 88 |
| `impl-trait` | 69 |
| `unsafe` | 63 |
| `macro-rules` | 60 |
| `closures` | 24 |
<!-- /compat:absent -->

- **`async`/`await`**: needed by 138<!--compat:absent.async--> of 138<!--compat:tree.crates--> crates, i.e. by none. Neither
  blueline nor anything it depends on is an async program.
- **Nightly features**: `#![feature(...)]` appears in 0<!--compat:totals.nightly_feature_attrs--> files. The tree
  is stable Rust, so feature gates, specialisation and unstable attributes are not exercised.
- **Type-alias `impl Trait`** and **`#[unsafe(...)]` attribute wrappers**: 0<!--compat:totals.tait--> and
  0<!--compat:totals.attrs_unsafe_wrapper-->. Both are recent surface this tree happens not to use.
- **Tests, benches and examples.** The inventory is what `cargo check`'s default targets compile:
  `lib` and `bin` units. `blueline`'s test-only dependencies (`assert_cmd`, `proptest`, `predicates`)
  and its `tests/` code are not in it, so the surface behind them — `proptest`'s derive and strategy
  machinery in particular — is unmeasured here.
- **Other platforms.** Every file count is this host triple's build. A Windows or macOS build of the
  same lockfile opens a partly different set of files, and those are not counted.
- **Expanded code.** Macros are counted where they are written (651<!--compat:totals.item_macro_rules-->
  `macro_rules!` definitions) and their invocation volume is recorded as 157,442<!--compat:totals.macro_tokens-->
  tokens, but the items they *produce* are in no count here: `syn` does not enter a macro's token
  stream. A compiler must expand them, and expansion can produce surface no source file contains.

What it does exercise that a shorter list would miss: `no_std` in 49<!--compat:features.no-std.count--> crates
(the tree has to build without `std` for those), `impl Trait` (875<!--compat:totals.impl_trait-->), `let`-chains
(43<!--compat:totals.let_chains-->), `let`-else (161<!--compat:totals.let_else-->), unions (6<!--compat:features.unions.count--> crates),
generic associated types (4<!--compat:features.gat.count--> crates), C-variadic declarations
(2<!--compat:features.c-variadic.count--> crates) and 3,108<!--compat:totals.raw_ptr_types--> raw pointer types.

## 6. Reproduce

```sh
# from the repository root; needs a Rust toolchain, a C compiler and network
python3 scripts/compat_inventory.py --out /tmp/compat        # clone, check, census
python3 scripts/compat_inventory.py --compare /tmp/compat/inventory.json
python3 scripts/check_compat_claims.py                       # this page against the artifact
```

The CI `compat` job runs the same commands on `ubuntu-24.04` and uploads the artifact; it exits
non-zero on a failed build, an unparsed source, or an inventory too small to be this tree, so a green
job is not a claim about a plan that measured nothing. The artifact committed at
`experiments/compat-inventory/results/inventory.json` is the one this page was rendered from, and the
gate compares a fresh run against it — a count that moves, or a crate set that changes, fails.
