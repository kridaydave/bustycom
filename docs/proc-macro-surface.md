# The `proc_macro` crate: what a `bustc` build answers, what it does not, and what it costs

The distance census (`M2` in `handoffs/distance-census.md`) names this as the largest
single fanout in `fixtures/distance-tree`: five crates — `proc-macro2`, `quote`, `syn`,
`serde_derive`, `clap_derive` — and the only wall whose removal reaches a whole
subsystem, because serde's and clap's derive paths both run through `syn`. It is also
the one wall the census says clears nothing on its own.

This page is the design note for it: what the surface actually is, which parts this
build can answer natively today, where the representation boundary sits, what the
partial surface costs and buys, and whether it is honest.

## 1. The wall, exactly

`proc-macro2` writes `extern crate proc_macro;` (`src/lib.rs:141-142`), and this build
resolved no crate by that name: `E0433 can't find crate for proc_macro`. The crate is
not optional and not a feature of their code — `feature = "proc-macro"` is a *default*
feature, and the build script sets `wrap_proc_macro` whenever
`procmacro2_semver_exempt` is unset, which is every normal build, so the wrapper module
that names `proc_macro` is compiled in every configuration of the crate the tree uses.
What the cfgs from the tree's own build script (`cargo build -v`, module flags) are:
`feature="default"`, `feature="proc-macro"`, `wrap_proc_macro`,
`proc_macro_span_location`, `proc_macro_span_file`.

## 2. What the crate is here

A root module of the compiled crate, spliced from Rust source the front end reads, bound
by `extern crate proc_macro;` — the same shape `__busty_alloc_crate` has, and for the
same rule: **`proc_macro` is not in the extern prelude of a crate that is not itself a
proc-macro build**, so a bare `proc_macro::TokenStream` is `E0433` under rustc. This
build keeps the same rule (the module is named `__busty_proc_macro_crate` and only the
item binds `proc_macro`), and `conformance/corpus/errors/proc_macro_outside_the_extern_prelude.rs`
pins it.

The text is `crate::prelude::PROC_MACRO_CRATE`, spliced by `core_prelude` only when the
crate names the word `proc_macro` (`prelude::names_proc_macro`), so a crate that never
mentions the crate pays nothing for it — the same demand rule the `std` fragments use.
`proc_macro` is close to the largest fragment in the build, and a crate that does not
name it does not parse it.

## 3. What rustc answers outside a procedural macro — and this build with it

Measured on `rustc 1.99.0 (b940084d7)` from a plain binary with `extern crate
proc_macro;`, one operation per process:

| member | rustc | this build |
| --- | --- | --- |
| `is_available()` | `false` | `false` |
| `TokenStream::new()` | empty stream | empty stream |
| `.is_empty()` | `true` | `true` |
| `Display`, `Debug` | `""`, `TokenStream []` | same |
| `into_iter()`, `next()`, `size_hint()` | `None`, `(0, Some(0))` | same |
| `Ident::new`, `Ident::new_raw` | panic, exit 101 | panic, exit 101 |
| `Literal::from_str`, `Literal::string`, every numeric constructor | panic, exit 101 | panic, exit 101 |
| `Punct::new`, `Group::new`, `Span::call_site`, `Span::mixed_site` | panic, exit 101 | panic, exit 101 |
| `TokenStream::from_str`, `Literal::from_str` (through `FromStr`) | compiles, panics at runtime, exit 101 | same |
| `"...".parse::<TokenStream>()` | compiles, panics at runtime, exit 101 | **`E0308`** — this build's `str::parse` is its integer parse, so the method spelling asks for an integer; the `impl FromStr` it would resolve to is present (§4) |
| `TokenStream::from_str_checked`, `Literal::from_str_checked` | **`E0599`: not nameable from a plain program** | accepted — §4 |

The last row is the surface's one divergence; §4 states it.

The panic's message is rustc's own: `procedural macro API is used outside of a
procedural macro`. That is not a stand-in for the behaviour of a working client — **it is
the behaviour of rustc's client in the only context this build can produce**. A
`bustc` compilation unit is never a running expansion (§5), so every member that needs
the bridge is a member that would panic under rustc too.

The one runtime fact is `is_available() == false`, and it is load-bearing rather than
decorative: `proc-macro2`'s `detection::inside_proc_macro()` reads exactly that value
before every one of its wrapper calls, so the `wrap_proc_macro` half of its code is
compiled here and never executed, and the code that runs is `proc-macro2`'s own fallback
— which is a complete, tested token model in plain Rust. That is the whole reason a
surface of panics is sufficient for the crates that consume it.

The corpus holds the surface to that table on every gate:
`conformance/corpus/proc_macro/available.rs`, `.../empty_stream.rs` and
`.../outside_a_macro.rs` (exit 101) pin the rows that answer, `.../from_str.rs` pins the
`FromStr` panic through the trait rather than through an inherent name, and
`.../surface.rs` names every member at its signature in a body that is never called, so a
name or an arity that drifts is a failing case rather than a wall found later by a crate.

## 4. What is absent, and why each is not this unit's

- **`core::iter::{FromIterator, Extend}`.** `proc-macro2`'s wrapper writes
  `impl FromIterator<TokenTree> for TokenStream` and both `extend` shapes; this build's
  `core::iter` declares `Iterator`, `IntoIterator`, `DoubleEndedIterator` and
  `FusedIterator` and neither of the two. No `impl` can be written against a trait that
  does not exist, so the wall behind this one is the iterator *protocol*, not the token
  model.
- **`Span`'s location methods** (`start`, `end`, `byte_range`, `file`, `local_file`,
  `source_text`) and `Span::join`. The stable ones among these are behind
  `proc-macro2`'s `span-locations` feature, which the tree does not enable, and the
  build has no source map to answer them from. `Span::join` is nightly.
- **`Diagnostic`, `SourceFile`, `bridge`.** Unstable internals of rustc's crate; a crate
  that is not a proc-macro build cannot name them on the stable channel either.
- **`TokenStream::from_str_checked` and `Literal::from_str_checked`.** These are rustc's
  hidden parse entry points, and `proc-macro2` calls both. Neither is nameable from a plain
  program under rustc 1.99 (measured: `E0599` for each), while `proc-macro2` compiles
  against both — so this build declares both `pub`, which is the only visibility a
  crate-root module member has. That is the one place the surface **accepts what stable
  rustc refuses from a plain program**. It is the smallest form the fact has: there is no
  narrower visibility to give a member of a crate-root module, and `proc-macro2`'s call
  sites have to typecheck even though no runtime path reaches them. It is also the
  direction to be wrong in — the crate that needs the names gets them, and a program that
  writes one is a program nobody writes.
- **`impl FromStr for TokenStream` and `for Literal` are written** (they were not, until
  `proc-macro2` made the absence a wall). rustc has both on stable, and calling one
  outside a procedural macro is a panic with exit 101. `proc-macro2`'s own
  `trait FromStr2: FromStr<Err = proc_macro::LexError>` requires them on the `proc_macro`
  types, so a surface without them refuses a crate that only ever names the trait. Each
  impl is written against `from_str_checked`, the panic every bridge member gives, so the
  answer is rustc's in the only context this build produces. The invariant that still
  points the other way is the *method* spelling — `"…".parse::<TokenStream>()` — because
  `str::parse` here is the integer parse; that is a `core::str` gap, not this surface's.

## 5. Where the representation boundary sits

There is no token stream in a compiled artifact here, and no place for one to cross.

- **Compiler ↔ macro** is text both ways. `ProcMacros::expand` takes the item's token
  text and returns the expansion's text (`compiler/crates/busty-driver/src/macros.rs`);
  the compiler parses the answer with `busty-syntax`. No `TokenStream` value is
  constructed on either side of that seam.
- **The host** (`busty-macro-host`) is the *server* side of rustc's bridge, and it stays
  rustc-built: it links rustc's own `proc_macro` through
  `#[feature(proc_macro_internals)]`, and the dylibs it expands are built by rustc too
  (`docs/proc-macro-hosting.md`). Its representation is `proc_macro2`'s token trees, and
  that crate is a host dependency built by rustc — not by `bustc`.
- **A `bustc`-built proc-macro dylib cannot exist yet.** `bustc --crate-type proc-macro`
  accepts the type and sets `cfg(proc_macro)` (`cli.rs`), and it emits a `.so`
  (`md5`-checked, 14 880 bytes for a trivial crate) with **no
  `__rustc_proc_macro_decls_*` symbol**, so the host refuses it as
  `host/not-a-proc-macro-crate` rather than loading half a dylib.

So the representation question — what a `TokenStream` we own is, and where it stops being
rustc's — is *not on the path to any crate in the tree compiling*. It is on the path to
a **bustc-built proc-macro dylib that expands**, which is a different, and much later,
unit.

## 6. Price

**Crates bought by this slice: zero today, and zero until `proc-macro2` compiles.** The
same crate, compiled with the tree's own cfgs before and after:

| | before | after |
| --- | --- | --- |
| `proc-macro2` 1.0.107 errors | 5 | 4 |
| first wall | `parse.rs:10:17` (`core::str::Bytes`) | unchanged |
| E0433 `can't find crate for proc_macro` | present | **gone** |
| `fixtures/distance-tree` | 22 crates, 4 compiled, 7 refused, 11 blocked | identical |

(`scripts/tree_distance.py run --jobs 1` with `bustc` md5
`24f5b2c096a5cb70027cde2a22628cde`.)

The four that remain are `M1`'s names, and they are another unit's:
`core::str::Bytes`, `std::sync::Once`, `alloc::format`, `core::mem::ManuallyDrop`. Behind
them sit the iterator-protocol traits of §4 and whatever `coherence`/typecheck walls their
removal exposes — unmeasurable until the resolve phase completes, which is the census's
own rule for a blocked crate.

**Where the crate stands at 717db526** (the guards/`FromStr` landing): with the same cfgs
and `unicode_ident` built by `bustc`, `proc-macro2` 1.0.107 refuses with **four** errors
and no third-party wall among them — `alloc::vec::IntoIter` (`rcvec.rs:21`) and
`core::slice::Iter` (`rcvec.rs:33`) plus their two knock-ons, which is exactly the pair
`bust-357-slice-iter2` (#760) ships. Matched arms with guards, nested patterns, the
`u8::is_ascii` the crate's guard calls, and the two `FromStr` bounds are all answered.
This paragraph replaces a stale one: the wall list moved three times today, and a count
of errors is a snapshot of a chain, never a distance.

**Days.** The slice in this landing is one day: the surface, the binding rule, the demand
gate, four cases, one error case, one unit test. The rest of the item is not:

| unit | what it is | why it is not this one |
| --- | --- | --- |
| iterator protocol | `FromIterator`, `Extend` in `core::iter`, with impls that hold for the shapes `proc-macro2` names | a core-library mechanism with its own memory and dispatch questions; nothing to do with tokens |
| a working client | `TokenStream` as a value type over a token model, a lexer/printer bridge to `busty-syntax`, spans with source text | needs `busty-codegen` to lay out and release a stream value; the host already does this work in a rustc-built process |
| a loadable dylib | the decls symbol, the dylib ABI, `#[proc_macro_derive]` plumbing, a cargo-driven proc-macro build | the boundary in §5: rustc's dylib ABI is not something a compiler can guess at |

Two to three weeks for the set, and it still buys `serde_derive` nothing until `M1`'s
long tail and `syn`'s own walls are cleared. What it buys *now* is the wall that made
`proc-macro2` unreadable at all, at a cost of one gated fragment.

**Peak RSS.** The fragment is spliced per crate, so the cost that matters is what a
crate that *names* it pays. One program printing a number, five runs each, `VmHWM`
(`/usr/bin/time -f %M`) on a 2 vCPU box at load 1.48, `bustc` md5
`24f5b2c096a5cb70027cde2a22628cde`: without the `extern crate proc_macro;` line, 9596,
9624, 9660, 9724, 9792 kB; with it, 9652, 9708, 9748, 9772, 9772 kB. The medians differ
by 88 kB and the between-run spread of the plain arm is 196 kB, so **the cost is at or
below this instrument's spread** — it is stated as a bound, not as a measurement. A crate
that does not name `proc_macro` parses none of the fragment, which the unit test
`the_proc_macro_crate_is_spliced_only_when_a_crate_names_it` pins.

## 7. Honest, not a trap — the three rules that keep it so

1. **Nothing is fabricated.** Every member that rustc answers from the bridge panics
   here, with rustc's message and rustc's exit code. A stand-in that returned a
   plausible empty value would put a wrong token stream into a program that compiled and
   ran.
2. **The one live answer is true.** `is_available()` is `false` because a `bustc`
   compilation unit is never an expansion, and it is the value every consumer gates on.
3. **A name this build does not implement is refused as surface owed**
   (`BUSTY002 … ships as a module and NAME is not built in it yet`), and the diagnostic
   names the crate the program wrote (`proc_macro`, not the internal module name). A
   crate that reaches past the surface is told what is missing, not given a default.

What a partial surface *would* be a trap for: claiming a working client, returning
plausible values for bridge calls, or letting a `bustc`-built dylib load. None of the
three happens here, and §5's two text seams plus the missing decls symbol are what make
the claim bounded. The one divergence §4 names is the price of the crate compiling at
all: two hidden parse entry points accepted where stable rustc hides them. `FromStr` is
no longer among them — the impls exist and answer rustc's panic.
