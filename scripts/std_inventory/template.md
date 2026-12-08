# The std surface blueline and its tree actually use

Everything below is counted from source, not remembered. The object is `kridaydave/blueline` at
`aeb21c7b` (`Cargo.lock` sha256 `18ca91c2…`) and the {{CRATES}} crates its host build compiles —
the same pinned tree and the same compiled set as [the compatibility inventory](../docs/compat-inventory.md).
The extractor reads {{FILES}} `.rs` files ({{LINES}} lines scanned against rustc's {{ARTLINES}} lines
read; the difference is `#[cfg]`-false code a source scan sees and a build does not), blanks
comments and every string/char/raw-string literal, blanks `#[cfg(...)]` items false on
`x86_64-unknown-linux-gnu` with each crate's recorded features, then parses `use` trees to their
leaf paths and matches `std::`/`core::`/`alloc::` paths outside them. One **reference** is one
`use`-tree leaf or one qualified path at a use site.

| basis | value |
|---|---|
| crates compiled / scanned | {{CRATES}} |
| distinct std paths | {{ITEMS}} |
| references | {{SITES}} |
| references by root | `core::` {{RCORE}} · `std::` {{RSTD}} · `alloc::` {{RALLOC}} |
| crates naming at least one `std::` path | {{HASSTD}} ({{NOSTD}} are `core`/`alloc` only) |
| items used by exactly one crate / by ≥10 crates / by ≥30 | {{ONE}} / {{TEN}} / {{THIRTY}} |

## 1. The surface, by group

{{groups}}

Read the columns against each other. **Formatting is the widest surface** — 90 of {{CRATES}} crates
name a `fmt` path, and three of its items sit in §2's top six — while **`io/fs` is the deepest**, 941
references, 152 of them blueline's own 355. **`alloc types`** (`Vec`, `Box`, `String`, `Cow`) is the
part every crate gets without naming it: 65 still name it explicitly. **`ffi`** is `std::ffi::OsStr`
/`OsString` plus `core::ptr::addr_of*`, 508 references, and blueline itself names none of it. The
three `residual` keys are extraction artifacts — `miniz_oxide` has an internal module called `core`,
so `core::State` is its own type, not std's — and they are the whole of that row.

## 2. The most expensive items

Ranked by the sum of their rank on references and on crate breadth, so an item used once by thirty
crates outranks one used fifty times by one crate.

{{top}}

The tail is long and cheap: {{ONE}} of the {{ITEMS}} items appear in exactly one crate, and the top
ten items alone are 26.4% of all references. A plan that ships §2's list plus the group floors has
covered most of the tree's surface; the last 256 items cost one crate each.

## 3. The minimum set that makes blueline's own crate type-check

blueline's {{ROOTFILES}} source files ({{ROOTLINES}} lines) name {{ROOTITEMS}} distinct std paths in
{{ROOTSITES}} references. That is its *increment* — the tree floor in §1 is the prerequisite, since
blueline cannot type-check before its dependencies do. Fifteen of the {{ROOTITEMS}} are used by no
dependency at all, which makes them blueline-specific work: `std::env::current_exe`, `split_paths`,
`vars_os`, `std::fs::read`, `read_dir`, `symlink_metadata`, `std::io::stdin`, `std::iter::Peekable`,
`std::os::unix::fs::DirBuilderExt`, `std::os::unix::process::CommandExt`, `ExitStatusExt`,
`std::process::ExitStatus`, `std::sync::mpsc::Receiver`, `RecvTimeoutError`, `std::thread::scope`.

{{rootitems}}

## 4. Proposed build order

Two orderings. The first ships whole groups, in an order I chose — cheap floor first, socket-level
last — and the coverage it prints is mechanical: *crates that compile once this stage and everything
above it is in place*. The second is the tree's own dependency levels and needs no judgement at all.

{{stages}}

`sync` is the hinge: 36 crates are waiting on `Atomic*`, `Mutex`, `Arc` and `OnceLock` as their last
blocker, more than any other group. `panics & macros` looks trivial (16 items) and is the last real
gate for 14 crates — `catch_unwind`, `panic::Location`, `assert!` and `concat!`. Stage 13 adds no
surface: it is the three artifact keys of §1.

{{levels}}

Levels 7-17 add 20 items between them for 16 crates (`toml`, `zerovec`, `idna`, `url`, `ureq` and
their ICU dependencies); that tail is where "compile the whole tree" stops being cheap per crate and
stays small per item.

## 5. What no RUSTC replacement covers

{{CFFI}}

`libsqlite3-sys` and `ring` are the only two crates that drive a C compiler, and `getrandom`,
`libc`, `libsqlite3-sys`, `ring`, `rusqlite` and `find-msvc-tools` are the only six that declare
`extern "C"` ({{FOREIGN}} foreign functions). The tree's TLS is `rustls` + `rustls-webpki` +
`webpki-roots` as policy and `ring` as the primitive implementation — nothing in std replaces any of
it. Two consequences for this project: those units stay exactly as they are behind a real `cargo`
build, and blueline's own `std::os::unix` items (`PermissionsExt`, `DirBuilderExt`, `CommandExt`,
`ExitStatusExt`, `MetadataExt`, `OpenOptionsExt`, `OsStrExt::as_bytes`, `fs::symlink`) are libc
syscall wrappers, so a std implementation cannot be libc-free either.

## 6. How this was derived, and what it cannot see

Mechanical, three passes per file, no hand-curated list of "what blueline probably uses": literal
blanking, then cfg evaluation (facts: `target_os=linux`, `target_arch=x86_64`, `unix`,
`target_env=gnu`, `target_pointer_width=64`, `debug_assertions`, each crate's recorded feature set,
unknown predicates false), then `use`-tree expansion plus qualified-path matching. Item keys truncate
after the first upper-cased segment, so `std::collections::HashMap::new` is
`std::collections::HashMap` and `std::mem::swap` keeps its full path. Groups are prefix rules over
those keys, with a handful of explicit overrides; they are the taxonomy's one soft edge, not the
counts'.

What it cannot see, in descending order of how much it hides:

- **The prelude.** `Vec`, `String`, `Option`, `Ok`, `?` and every method on them are bare
  identifiers, not paths. Counted by name over the same blanked text below, on an
  "appearance, not resolution" basis (a local variable named `Clone` counts).
- **Method resolution through bounds and deref.** `.map(` is `Iterator::map`, `.len(` is an inherent
  method or `ExactSizeIterator`, and neither is a `std::` path. Same basis, below.
- **Desugaring.** `?` ({{QMARKS}} in blueline alone), `for` loops ({{FORS}}), `==`, `+`, indexing and
  `IntoIterator` all demand trait impls the path census cannot name.
- **Macro output.** The nine proc-macro crates (`serde_derive`, `clap_derive`, `thiserror-impl`,
  `synstructure`, `yoke-derive`, `zerofrom-derive`, `zerovec-derive`, `displaydoc`,
  `document-features`) generate std-typed code that exists in no source file. `syn` does not enter a
  macro's token stream either, which is why the language census counts that volume separately.
- **Code this platform never compiles.** The filter removes windows, wasi and `#[cfg(test)]` bodies;
  unfiltered, the same scan yields 611 items and 8,179 references. That gap is the cross-platform
  surface the manifests claim and this build never sees. `#[cfg(test)]` is the larger half: 66 of
  blueline's 68 `std::fs::write` references are in in-source test modules.
- **Trait objects.** `dyn Trait` and generic dispatch both need vtable or monomorphised codegen the
  inventory cannot quantify; §1 counts named paths, not impl obligations.

The dataset is the summary JSON `inventory.py` writes (per-crate, per-item counts) and the two
scripts that produce it sit in `scripts/std_inventory/`, so every number here is re-derived rather
than transcribed: `python3 scripts/std_inventory/inventory.py --check` fails when this page and the
counts it is rendered from disagree.

### The prelude, counted by name (appearances, not resolutions)

{{names}}

### Method names, counted by call site (a lower bound on trait-method surface)

{{methods}}
