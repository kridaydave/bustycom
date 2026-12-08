# The std surface blueline and its tree actually use

Everything below is counted from source, not remembered. The object is `kridaydave/blueline` at
`{{REV}}` (`Cargo.lock` sha256 `{{LOCKSHA}}…`, checked against the census's own digest) and the
{{CRATES}} crates its host build compiles —
the same pinned tree and the same compiled set as [the compatibility inventory](../docs/compat-inventory.md).
The extractor follows the `mod` declarations of each crate from its crate roots, so a file a
cfg'd-out `mod` never loads is never read; it blanks comments and every string/char/raw-string
literal; it blanks `#[cfg(...)]` items false on `x86_64-unknown-linux-gnu`, evaluating the predicate
on the unblanked text against each crate's recorded features; then it parses `use` trees to their
leaf paths and matches `std::`/`core::`/`alloc::` paths outside them. One **reference** is one
`use`-tree leaf or one qualified path at a use site.

| basis | value |
|---|---|
| crates compiled / scanned | {{CRATES}} |
| distinct std paths | {{ITEMS}} |
| references | {{SITES}} |
| references by root | `core::` {{RCORE}} · `std::` {{RSTD}} · `alloc::` {{RALLOC}} |
| crates naming at least one `std::` path | {{HASSTD}} ({{NOSTD}} are `core`/`alloc` only, {{NOPATHS}} name no path at all) |
| items used by exactly one crate / by ≥10 crates / by ≥30 | {{ONE}} / {{TEN}} / {{THIRTY}} |

## 1. The surface, by group

{{groups}}

Read the columns against each other. **Formatting is the widest surface** — {{FMTCRATES}} of
{{CRATES}} crates name a `fmt` path, and its items lead §2 — while **`io/fs` is the deepest**,
{{IOREAD}} references, {{IOROOT}} of them blueline's own. **`alloc types`** (`Vec`,
`Box`, `String`, `Cow`) is the part every crate gets without naming it: {{ALLOCCRATES}} still name it
explicitly. **`ffi`** is `std::ffi::OsStr`/`OsString` plus `core::ptr::addr_of*`, {{FFISITES}}
references, and blueline itself names none of it. The `residual` row is {{RESIDUAL}} keys the prefix
table does not classify, and they are not surface: `core::State` is `miniz_oxide`'s own module, and
bare `core`/`std` are what a `use` glob leaves behind.

## 2. The most expensive items

Ranked by the sum of their rank on references and on crate breadth, so an item used once by thirty
crates outranks one used fifty times by one crate.

{{top}}

The tail is long and cheap: {{ONE}} of the {{ITEMS}} items appear in exactly one crate, and §2's top
ten are {{TOP10SHARE}}% of all references. A plan that ships §2's list plus the group floors has
covered most of the tree's surface; the last few hundred items cost one crate each.

## 3. The minimum set that makes blueline's own crate type-check

blueline's {{ROOTFILES}} source files ({{ROOTLINES}} lines) name {{ROOTITEMS}} distinct std paths in
{{ROOTSITES}} references. That is its *increment* — the tree floor in §1 is the prerequisite, since
blueline cannot type-check before its dependencies do. {{ROOTONLY}} of the {{ROOTITEMS}} are used by
no dependency at all, which makes them blueline-specific work: {{ROOTONLYLIST}}.

{{rootitems}}

## 4. Proposed build order

Two orderings. The first ships whole groups, in an order I chose — cheap floor first, socket-level
last — and the coverage it prints is mechanical: *crates that compile once this stage and everything
above it is in place*. The second is the tree's own dependency levels and needs no judgement at all.

{{stages}}

`sync` is the hinge: {{SYNCHINGE}} crates are waiting on `Atomic*`, `Mutex`, `Arc` and `OnceLock` as
their last blocker, more than any other group. `panics & macros` looks trivial ({{PANICITEMS}} items)
and is the last real gate for {{PANICGATE}} crates — `catch_unwind`, `panic::Location`, `assert!` and
`concat!`. The last stage adds no surface at all: it is the {{RESIDUAL}} artifact keys of §1.

{{levels}}

{{TAILSENTENCE}}

## 5. What no RUSTC replacement covers

{{CFFI}}

The compatibility census records a C compiler in {{CTOOLCOUNT}} crates — {{CTOOLLIST}} — and those
are the only units with C in them. It counts `extern "C"` in {{FFICRATES}} — {{FOREIGN}} foreign
functions — and that count is a
lower bound rather than a ceiling: `rustix` and `linux-raw-sys` reach the same syscalls through
`macro_rules!`-generated blocks the syntax census does not enter. The tree's TLS is `rustls` +
`rustls-webpki` + `webpki-roots` as policy and `ring` as the primitive implementation — nothing in
std replaces any of it. Two consequences for this project: those units stay exactly as they are
behind a real `cargo` build, and blueline's own `std::os::unix` items (`PermissionsExt`,
`DirBuilderExt`, `CommandExt`, `ExitStatusExt`, `MetadataExt`, `OpenOptionsExt`,
`OsStrExt::as_bytes`, `fs::symlink`) are libc syscall wrappers, so a std implementation cannot be
libc-free either.

## 6. How this was derived, and what it cannot see

Mechanical, four passes per reachable file, no hand-curated list of "what blueline probably uses":
module walk from the crate roots, then literal blanking, then cfg evaluation (facts:
`target_os=linux`, `target_arch=x86_64`, `unix`, `target_env=gnu`, `target_pointer_width=64`,
`debug_assertions`, each crate's recorded feature set; a predicate the evaluator cannot parse keeps
the code, because over-counting is recoverable and a silently dropped `use` is not), then `use`-tree
expansion plus qualified-path matching. Item keys truncate after the first upper-cased segment, so
`std::collections::HashMap::new` is `std::collections::HashMap` and `std::mem::swap` keeps its full
path; a glob import counts as its module. Groups are prefix rules over those keys with a handful of
explicit overrides, and that taxonomy is the page's one soft edge. It never moves a reference count,
but it moves three things a reader should not mistake for measurement: which stage a group ships in
(§4's coverage column), how many items a floor contains, and therefore which items are *candidates*
at that floor. `core::ptr::eq` is a candidate for "cheapest unblocking item" only because `core::ptr`
is filed under `ffi` and ships at stage 6; file it with the functions in `mem/slice/str/num` and that
answer changes. §1's rows and §4's ordering are a judgement built on mechanical counts.

The module walk is measured against rustc itself: the compatibility census records how many `.rs`
files each unit read, and this scan opens {{FILEMINE}} of those {{FILERUSTC}}, matching {{FILEEXACT}}
of {{CRATES}} crates exactly. The two totals are not a subset relation in either direction: {{OVER}}
crates are read wider than rustc read them, because where a build script sets a cfg this page cannot
see (`linux_raw`, `libc`) every branch the attribute names is read, so the tightest defensible reading
is the per-crate minimum, {{FILEMIN}} files or {{FILEMINPCT}}%. The other way, `{{WORST}}` is the widest
gap at {{WORSTMINE}} files of this walk against {{WORSTRUSTC}} rustc read. What is missed is code the
walk does not model rather than code it rejected: files a build script writes into `OUT_DIR` and a
crate pulls in with `include!(concat!(env!("OUT_DIR"), …))`, and module trees a macro assembles.

What it cannot see, in descending order of how much it hides:

- **The prelude.** `Vec`, `String`, `Option`, `Ok`, `?` and every method on them are bare
  identifiers, not paths. Counted by name over the same blanked text below, on an
  "appearance, not resolution" basis (a local variable named `Clone` counts).
- **Method resolution through bounds and deref.** `.map(` is `Iterator::map`, `.len(` is an inherent
  method or `ExactSizeIterator`, and neither is a `std::` path. Same basis, below.
- **Desugaring.** `?` ({{QMARKS}} in blueline alone), `for` loops ({{FORS}}), `==`, `+`, indexing and
  `IntoIterator` all demand trait impls the path census cannot name.
- **Macro output.** {{PROCMACROCOUNT}} crates in this tree are `--crate-type proc-macro`
  ({{PROCMACROS}}) and generate std-typed code that exists in no source file. `syn` does not enter a
  macro's token stream either, which is why the language census counts that volume separately.
- **Code this platform never compiles.** Without the cfg pass the same scan yields
  {{UNFILTERITEMS}} items and {{UNFILTERSITES}} references; with it, {{ITEMS}} and {{SITES}}.
  blueline's own count falls from {{UNFILTERROOT}} references to {{ROOTSITES}}. That gap is the
  cross-platform surface the manifests claim and this build never sees, and it is what a grep
  without a cfg pass prices one third too high. {{FALLBACK}} packages ship no crate root this walk
  could start from (a `build.rs`-only or root-`lib.rs` layout) and were walked as whole directories
  instead, so their counts keep cfg'd-out files ({{FALLBACK}} of {{CRATES}} here).

The dataset is the summary JSON `inventory.py` writes (per-crate, per-item counts) and the two
scripts that produce it sit in `scripts/std_inventory/`, so every number here is re-derived rather
than transcribed: `python3 scripts/std_inventory/inventory.py --check` fails when this page and the
counts it is rendered from disagree.

### The prelude, counted by name (appearances, not resolutions)

{{names}}

### Method names, counted by call site (a lower bound on trait-method surface)

{{methods}}
