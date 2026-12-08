# The std surface blueline and its tree actually use

Everything below is counted from source, not remembered. The object is `kridaydave/blueline` at
`aeb21c7b` (`Cargo.lock` sha256 `18ca91c2…`) and the 138 crates its host build compiles —
the same pinned tree and the same compiled set as [the compatibility inventory](../docs/compat-inventory.md).
The extractor reads 3,123 `.rs` files (1,522,801 lines scanned against rustc's 732,790 lines
read; the difference is `#[cfg]`-false code a source scan sees and a build does not), blanks
comments and every string/char/raw-string literal, blanks `#[cfg(...)]` items false on
`x86_64-unknown-linux-gnu` with each crate's recorded features, then parses `use` trees to their
leaf paths and matches `std::`/`core::`/`alloc::` paths outside them. One **reference** is one
`use`-tree leaf or one qualified path at a use site.

| basis | value |
|---|---|
| crates compiled / scanned | 138 |
| distinct std paths | 572 |
| references | 6,904 |
| references by root | `core::` 3,106 · `std::` 3,011 · `alloc::` 787 |
| crates naming at least one `std::` path | 100 (38 are `core`/`alloc` only) |
| items used by exactly one crate / by ≥10 crates / by ≥30 | 256 / 64 / 6 |

## 1. The surface, by group

| group | distinct items | references | crates needing ≥1 | blueline |
|---|---:|---:|---:|---:|
| core traits | 129 | 1,485 | 103 | 5 items / 15 refs |
| formatting | 25 | 1,249 | 90 | 4 items / 16 refs |
| mem/slice/str/num | 117 | 1,053 | 94 | 3 items / 10 refs |
| io/fs | 64 | 941 | 54 | 32 items / 152 refs |
| alloc types | 31 | 761 | 65 | 0 items / 0 refs |
| ffi | 37 | 508 | 57 | 0 items / 0 refs |
| os | 75 | 316 | 54 | 17 items / 56 refs |
| sync | 39 | 239 | 52 | 10 items / 19 refs |
| collections | 17 | 131 | 42 | 5 items / 28 refs |
| time | 8 | 104 | 18 | 4 items / 48 refs |
| residual (extractor artifacts) | 4 | 40 | 18 | 0 items / 0 refs |
| panics & macros | 16 | 40 | 14 | 0 items / 0 refs |
| thread | 10 | 37 | 11 | 5 items / 11 refs |
| **all** | **572** | **6,904** | **138** | **85 items / 355 refs** |

Read the columns against each other. **Formatting is the widest surface** — 90 of 138 crates
name a `fmt` path, and three of its items sit in §2's top six — while **`io/fs` is the deepest**, 941
references, 152 of them blueline's own 355. **`alloc types`** (`Vec`, `Box`, `String`, `Cow`) is the
part every crate gets without naming it: 65 still name it explicitly. **`ffi`** is `std::ffi::OsStr`
/`OsString` plus `core::ptr::addr_of*`, 508 references, and blueline itself names none of it. The
three `residual` keys are extraction artifacts — `miniz_oxide` has an internal module called `core`,
so `core::State` is its own type, not std's — and they are the whole of that row.

## 2. The most expensive items

Ranked by the sum of their rank on references and on crate breadth, so an item used once by thirty
crates outranks one used fifty times by one crate.

| item | group | refs | crates | in blueline |
|---|---:|---:|---:|---:|
| `core::fmt` | formatting | 221 | 42 | — |
| `core::marker::PhantomData` | core traits | 185 | 33 | — |
| `alloc::vec::Vec` | alloc types | 249 | 30 | — |
| `core::fmt::Result` | formatting | 181 | 30 | — |
| `core::fmt::Formatter` | formatting | 123 | 30 | — |
| `std::error::Error` | core traits | 94 | 34 | 5 |
| `core::fmt::Debug` | formatting | 166 | 27 | — |
| `alloc::boxed::Box` | alloc types | 159 | 29 | — |
| `std::io` | io/fs | 114 | 29 | 4 |
| `core::mem` | mem/slice/str/num | 85 | 25 | — |
| `core::mem::size_of` | mem/slice/str/num | 295 | 15 | — |
| `core::fmt::Display` | formatting | 75 | 23 | — |
| `core::cmp::Ordering` | core traits | 80 | 22 | — |
| `std::path::Path` | io/fs | 75 | 23 | 18 |
| `alloc::string::String` | alloc types | 65 | 26 | — |
| `std::fmt` | formatting | 64 | 26 | — |
| `core::hash` | core traits | 68 | 17 | — |
| `std::io::Write` | io/fs | 66 | 16 | 4 |
| `core::ops` | core traits | 56 | 22 | — |
| `std::path::PathBuf` | io/fs | 56 | 18 | 16 |

The tail is long and cheap: 256 of the 572 items appear in exactly one crate, and the top
ten items alone are 26.4% of all references. A plan that ships §2's list plus the group floors has
covered most of the tree's surface; the last 256 items cost one crate each.

## 3. The minimum set that makes blueline's own crate type-check

blueline's 35 source files (49,193 lines) name 85 distinct std paths in
355 references. That is its *increment* — the tree floor in §1 is the prerequisite, since
blueline cannot type-check before its dependencies do. Fifteen of the 85 are used by no
dependency at all, which makes them blueline-specific work: `std::env::current_exe`, `split_paths`,
`vars_os`, `std::fs::read`, `read_dir`, `symlink_metadata`, `std::io::stdin`, `std::iter::Peekable`,
`std::os::unix::fs::DirBuilderExt`, `std::os::unix::process::CommandExt`, `ExitStatusExt`,
`std::process::ExitStatus`, `std::sync::mpsc::Receiver`, `RecvTimeoutError`, `std::thread::scope`.

| item | refs |
|---|---:|
| `std::time::Duration` | 24 |
| `std::path::Path` | 18 |
| `std::io::Read` | 16 |
| `std::path::PathBuf` | 16 |
| `std::process::exit` | 15 |
| `std::collections::HashMap` | 14 |
| `std::env::var` | 11 |
| `std::collections::BTreeMap` | 9 |
| `std::io::ErrorKind` | 9 |
| `std::time::SystemTime` | 9 |
| `std::time::UNIX_EPOCH` | 9 |
| `std::io::stdin` | 8 |
| `std::io::stdout` | 8 |
| `std::os::unix::fs::PermissionsExt` | 8 |
| `std::path` | 8 |
| `std::cmp::Ordering` | 7 |
| `std::fmt::Display` | 7 |
| `std::fs::read_to_string` | 7 |
| `std::io::Error` | 7 |
| `std::io::Result` | 6 |
| `std::time::Instant` | 6 |
| `std::env::var_os` | 5 |
| `std::error::Error` | 5 |
| `std::fs` | 5 |
| `std::fs::metadata` | 5 |
| `std::str::from_utf8` | 5 |
| `std::sync::Mutex` | 5 |
| `std::fmt::Formatter` | 4 |
| `std::fmt::Result` | 4 |
| `std::io` | 4 |
| `std::io::Write` | 4 |
| `std::mem::take` | 4 |
| `std::net::IpAddr` | 4 |
| `std::thread::sleep` | 4 |
| `std::thread::spawn` | 4 |
| `std::collections::HashSet` | 3 |
| `std::fs::create_dir_all` | 3 |
| `std::fs::remove_file` | 3 |
| `std::process` | 3 |
| `std::cell::Cell` | 2 |
| `std::env::current_exe` | 2 |
| `std::env::vars_os` | 2 |
| `std::fs::File` | 2 |
| `std::fs::Permissions` | 2 |
| `std::fs::read_dir` | 2 |
| `std::fs::write` | 2 |
| `std::net::SocketAddr` | 2 |
| `std::net::ToSocketAddrs` | 2 |
| `std::rc::Rc` | 2 |
| `std::sync::Arc` | 2 |
| `std::sync::mpsc::RecvTimeoutError` | 2 |
| `std::sync::mpsc::channel` | 2 |
| `std::any::Any` | 1 |
| `std::cell::RefCell` | 1 |
| `std::cmp::Reverse` | 1 |
| `std::collections` | 1 |
| `std::collections::BTreeSet` | 1 |
| `std::env::args_os` | 1 |
| `std::env::split_paths` | 1 |
| `std::fmt::Debug` | 1 |
| `std::fs::OpenOptions` | 1 |
| `std::fs::read` | 1 |
| `std::fs::set_permissions` | 1 |
| `std::fs::symlink_metadata` | 1 |
| `std::io::BufRead` | 1 |
| `std::io::IsTerminal` | 1 |
| `std::io::stderr` | 1 |
| `std::iter::Peekable` | 1 |
| `std::net::Ipv4Addr` | 1 |
| `std::net::TcpListener` | 1 |
| `std::os::unix::fs::DirBuilderExt` | 1 |
| `std::os::unix::fs::MetadataExt` | 1 |
| `std::os::unix::fs::OpenOptionsExt` | 1 |
| `std::os::unix::process::CommandExt` | 1 |
| `std::os::unix::process::ExitStatusExt` | 1 |
| `std::process::Child` | 1 |
| `std::process::Command` | 1 |
| `std::process::ExitStatus` | 1 |
| `std::str::Chars` | 1 |
| `std::sync` | 1 |
| `std::sync::atomic` | 1 |
| `std::sync::mpsc::Receiver` | 1 |
| `std::thread` | 1 |
| `std::thread::available_parallelism` | 1 |
| `std::thread::scope` | 1 |

## 4. Proposed build order

Two orderings. The first ships whole groups, in an order I chose — cheap floor first, socket-level
last — and the coverage it prints is mechanical: *crates that compile once this stage and everything
above it is in place*. The second is the tree's own dependency levels and needs no judgement at all.

| stage | group | items | references | crates compilable | of 138 | cumulative items |
|---|---:|---:|---:|---:|---:|---:|
| 1 | core traits | 129 | 1,485 | 11 | 8.0% | 129 |
| 2 | alloc types | 31 | 761 | 14 | 10.1% | 160 |
| 3 | mem/slice/str/num | 117 | 1,053 | 15 | 10.9% | 277 |
| 4 | formatting | 25 | 1,249 | 31 | 22.5% | 302 |
| 5 | collections | 17 | 131 | 40 | 29.0% | 319 |
| 6 | ffi | 37 | 508 | 45 | 32.6% | 356 |
| 7 | io/fs | 64 | 941 | 52 | 37.7% | 420 |
| 8 | os | 75 | 316 | 74 | 53.6% | 495 |
| 9 | time | 8 | 104 | 75 | 54.3% | 503 |
| 10 | sync | 39 | 239 | 102 | 73.9% | 542 |
| 11 | thread | 10 | 37 | 110 | 79.7% | 552 |
| 12 | panics & macros | 16 | 40 | 120 | 87.0% | 568 |
| 13 | residual (extractor artifacts) | 4 | 40 | 138 | 100.0% | 572 |

`sync` is the hinge: 36 crates are waiting on `Atomic*`, `Mutex`, `Arc` and `OnceLock` as their last
blocker, more than any other group. `panics & macros` looks trivial (16 items) and is the last real
gate for 14 crates — `catch_unwind`, `panic::Location`, `assert!` and `concat!`. Stage 13 adds no
surface: it is the three artifact keys of §1.

| level | crates | new items | cumulative | first crates |
|---|---:|---:|---:|---:|
| 0 | 56 | 308 | 308 | `adler2-2.0.1`, `anstyle-1.0.14`, `anstyle-query-1.1.5` |
| 1 | 20 | 102 | 410 | `anstyle-parse-1.0.0`, `cc-1.4.2`, `cpufeatures-0.2.17` |
| 2 | 14 | 32 | 442 | `anstream-1.0.0`, `block-buffer-0.10.4`, `crypto-common-0.1.7` |
| 3 | 16 | 82 | 524 | `clap_builder-4.6.7`, `clap_derive-4.6.7`, `crossterm-0.29.0` |
| 4 | 10 | 21 | 545 | `clap-4.6.7`, `comfy-table-7.2.2`, `enumflags2-0.7.12` |
| 5 | 3 | 1 | 546 | `landlock-0.4.7`, `serde-1.0.229`, `zerofrom-0.1.8` |
| 6 | 4 | 3 | 549 | `serde_json-1.0.152`, `serde_spanned-0.6.9`, `toml_datetime-0.6.11` |
| 7 | 3 | 3 | 552 | `toml_edit-0.22.27`, `zerotrie-0.2.4`, `zerovec-0.11.6` |
| 8 | 3 | 3 | 555 | `potential_utf-0.1.5`, `tinystr-0.8.3`, `toml-0.8.23` |
| 9 | 2 | 2 | 557 | `icu_collections-2.2.0`, `icu_locale_core-2.2.0` |
| 10 | 1 | 3 | 560 | `icu_provider-2.2.0` |
| 11 | 1 | 0 | 560 | `icu_properties-2.2.0` |
| 12 | 1 | 3 | 563 | `icu_normalizer-2.2.0` |
| 13 | 1 | 0 | 563 | `idna_adapter-1.2.2` |
| 14 | 1 | 1 | 564 | `idna-1.1.0` |
| 15 | 1 | 5 | 569 | `url-2.5.9` |
| 16 | 1 | 3 | 572 | `ureq-2.12.1` |
| 17 | 1 | 0 | 572 | `blueline-0.4.0` |

Levels 7-17 add 20 items between them for 16 crates (`toml`, `zerovec`, `idna`, `url`, `ureq` and
their ICU dependencies); that tail is where "compile the whole tree" stops being cheap per crate and
stays small per item.

## 5. What no RUSTC replacement covers

| crate | what it is | why a RUSTC replacement does not cover it |
|---|---|---|
| `libsqlite3-sys` (behind `rusqlite`'s `bundled` feature) | the SQLite amalgamation | its `build.rs` drives `cc` over `sqlite3.c`; the Rust side is an FFI shim over `libc` |
| `ring` | the tree's cryptographic primitives — AEAD, hashes, HMAC, entropy | its `build.rs` drives `cc` and per-arch assembly; 24,940 lines of Rust on top of its own C |
| `rustls`, `rustls-webpki`, `webpki-roots` | TLS 1.2/1.3 protocol, certificate verification, the trust store | pure Rust, but they are the TLS *policy*; the primitives stay `ring`. Nothing in std replaces TLS |
| `rusqlite` | SQL over the bundled library | 11,849 lines of Rust bindings whose every boundary is `extern "C"` |
| `libc`, `linux-raw-sys`, `rustix` | the syscall surface | `extern "C"` declarations only — no code to compile, but every `std::os::unix` item blueline uses is a wrapper over these |

`libsqlite3-sys` and `ring` are the only two crates that drive a C compiler, and `getrandom`,
`libc`, `libsqlite3-sys`, `ring`, `rusqlite` and `find-msvc-tools` are the only six that declare
`extern "C"` (1,095 foreign functions). The tree's TLS is `rustls` + `rustls-webpki` +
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
- **Desugaring.** `?` (539 in blueline alone), `for` loops (209), `==`, `+`, indexing and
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

| prelude name | occurrences |
|---|---:|
| `Clone` | 23,211 |
| `Copy` | 21,877 |
| `Debug` | 20,841 |
| `PartialEq` | 9,015 |
| `Eq` | 8,946 |
| `Some` | 8,850 |
| `Hash` | 8,466 |
| `Ok` | 7,367 |
| `Result` | 7,097 |
| `Option` | 6,089 |
| `None` | 5,128 |
| `Err` | 5,033 |
| `Vec` | 3,163 |
| `Sized` | 3,099 |
| `assert_eq` | 2,099 |
| `String` | 1,978 |
| `Box` | 1,703 |
| `Default` | 1,448 |
| `format` | 1,368 |
| `debug_assert` | 1,293 |
| `vec` | 1,170 |
| `write` | 1,000 |
| `assert` | 889 |
| `From` | 884 |

### Method names, counted by call site (a lower bound on trait-method surface)

| method | occurrences |
|---|---:|
| `.len(` | 4,016 |
| `.clone(` | 2,922 |
| `.map(` | 2,548 |
| `.get(` | 2,102 |
| `.iter(` | 1,579 |
| `.parse(` | 1,450 |
| `.push(` | 1,428 |
| `.as_ref(` | 1,296 |
| `.is_empty(` | 1,192 |
| `.to_string(` | 831 |
| `.write_str(` | 757 |
| `.insert(` | 569 |
| `.contains(` | 551 |
| `.into_iter(` | 481 |
| `.unwrap_or(` | 460 |
| `.collect(` | 446 |
