# The conformance corpus

Does busty produce the same program as rustc, on the same source? Every case in
`corpus/` asks that, and `../scripts/conformance.py` answers it by building the
case twice — once with the system `rustc`, once with `bustc` behind `RUSTC=` — and
running both executables.

Adding a case is adding a file (or a directory) and nothing else: the floor is a
minimum, so growing the corpus never edits `floor.json`, and two branches that each
add a case touch no line in common. `scoreboard.json` and the block in `../README.md`
are written by the push job on master (the `derive` workflow (`.github/workflows/derive.yml`)), which
measures master, raises the rungs to what it measured and commits all three files
together — a branch that regenerates them is the conflict this arrangement removes,
and `scripts/check_derived.py` fails a branch that touches them.
`corpus/<category>/<name>.rs` is one crate source with a header of `// key = value`
lines above a `// ---` line:

```rust
// kind = "pass"
// stdout = "hello\n"
// exit = 0
// ---
fn main() { println!("hello"); }
```

The directory is the category (`slice`, `items`, `macros`, `expr`, `crate`,
`errors`, `arrays`), the file name is the case name, and the header is the whole contract.

## A case is one file, or a directory of files

A crate with modules is a directory: `corpus/<category>/<name>/`, whose root source
is `main.rs` — that file holds the header, and its source is what sits below the
`// ---` line — and whose other `.rs` files are the modules the root reaches:

```
corpus/crate/mod_file/
├── main.rs        the header, then `mod shapes; fn main() { … }`
└── shapes.rs      the module `main.rs` declares
```

The files are staged into `src/` at the paths they have in the case directory, so
`main.rs` becomes `src/main.rs` and `shapes/point.rs` becomes `src/shapes/point.rs`.
Every other `.rs` file must be reachable from `main.rs` through a `mod name;`
declaration, resolved as `name.rs` or `name/mod.rs` in the module directory of the
file that declares it — the declaring file's own directory for `mod.rs`, a directory
named after its stem for any other file, and one more directory level for every
inline `mod name { … }` above the declaration — or through an item-level
`include!`, either one string literal or a `concat!` of them, resolved from the
directory of the file that writes the invocation. An unreachable file is an error,
because neither compiler would compile it and the case would count a file it never
read. The `include!(concat!(env!("OUT_DIR"), …))` shape cannot be a case: the rig
writes no build script, so no `OUT_DIR` exists to fold. A case directory holds
`.rs` files and the directories its modules live in, and nothing else — except the
`Cargo.toml` of each crate it builds, which is what stages a layout the rig cannot
write for it and what a second crate the case links is declared in. One directory is
one case, whatever it holds.

### A case that stages its own layout

The staging above is the rig's, and it fixes two things: the crate root is
`src/main.rs`, and every file lands under `src/`. A case that ships a `Cargo.toml`
at its own root takes the layout over: cargo reads that manifest instead of the one
the rig generates, the crate root is the file its `[[bin]] path` names — and that is
the file the header is read from and the `mod` and `include!` paths are resolved
from — and every file the case ships lands at the path it holds, so `other/entry.rs`
stays `other/entry.rs`:

```
corpus/crate/bin_root_outside_src/
├── Cargo.toml         `[[bin]] path = "other/entry.rs"`
├── b.rs               a decoy beside the package root, which neither compiler may read
└── other/
    ├── entry.rs       the header, then `mod b; fn main() { … }`
    └── b.rs           the module `mod b;` is
```

A file no declaration reaches is allowed here, and it is the point: a decoy at a path
a wrong resolution rule would pick is what tells the case that the compiler read the
right file. The manifest must name exactly one `[[bin]] path` and the case must ship
that file. A case that ships no manifest keeps the layout above exactly — the
generated `Cargo.toml` and the `src/` staging included.

A manifest below the case root is a second crate, and it is staged only where the case
declares it: the root manifest names it with a `path` in one of its dependency tables,
a `[patch]` entry or a `[workspace]` member, and a crate those manifests reach may name
another in turn. A `Cargo.toml` nothing declares is refused like any other file the
case does not build, so a stray manifest inside a crate's own tree is a corpus error
rather than a crate staged on the strength of its name. The second crate keeps the
paths its own manifest reads it by: `corpus/crate/path_dependency/` is the shape, with
`helper/Cargo.toml` naming `[lib] path = "src/lib.rs"` inside `helper/`.

The manifest is trusted as written, and nothing outside the case is checked: a
`[dependencies]` entry with a `path`, a `[patch]` section, a `[lib] path` and a
`[package] build` script are followed wherever they point, so a case can build against
a crate that lives outside its own directory — that crate is not staged, only the
crates the case ships are — and can cause a script of its own to run. The script runs
before the crate is compiled and its effects — the environment it sets, the files it
writes — are the case's, which is not a wider trust boundary but a wider statement
than "a case's binary is run": a case is code this rig executes, earlier than its
binary does. A `.rs` file the case holds is staged at the path it holds even when
it is a symbolic link, and the bytes it points at are what the crate compiles, which
is the reading module files have always had.

Nothing under `corpus/` is invisible. A `.rs` file anywhere but
`corpus/<category>/<name>.rs` or inside `corpus/<category>/<name>/` — at the root, or
one directory too deep — is an error, and so is any other file in the tree except a
`README.md` at `corpus/` or at a category directory: a case saved as `case.rs.bak` or
a stray note is a corpus whose contents are only partly counted. A case directory is
stricter still — it holds the `.rs` files of the crates it builds, the directories
their modules live in, the `Cargo.toml` of each crate it builds, and a **fixture**:
a file that is not UTF-8 text and that a file the case reaches names in `include!`,
`include_str!` or `include_bytes!`. Nothing else, not even a `README.md`. A fixture
is staged byte for byte, so a case can fold a real binary blob rather than an escape
sequence inside a source, and a `.bin` or `.txt` the case does not name is refused
like any other file nothing reads:

```
corpus/macros/include_bytes_binary/
├── main.rs            the header, then `let b = include_bytes!("blob.bin");`
└── blob.bin           `80 ff 41`, which a text round trip would have widened
```

An unknown key, a key declared twice, a key the
`kind` cannot use, and a quoted value that is not a JSON string are errors too.

| key | required | what it is |
|---|---|---|
| `kind` | yes | `pass`, `refuse`, or `error` |
| `stdout` | `pass`, `refuse` | the exact bytes rustc's binary writes, JSON-escaped |
| `exit` | `pass`, `refuse` | the status rustc's binary returns: a non-negative exit code, or the negative number a run reports for a signal (`-6` for `SIGABRT`, which a panic inside a destructor during unwinding produces) |
| `code` | `refuse`, `error` | the diagnostic code busty must emit: `BUSTY002` for a `refuse`, or the code rustc emits (`E0601`, …) for an `error` |
| `phrase` | no | `refuse` only: a sentence the refusal's message must carry, so the row pins *which* construct the compiler named and not only the class of refusal |
| `rustc_code` | no | `error` only: the code rustc must emit, when it differs from `code` — or `none` for a diagnostic rustc emits with no code at all, which is what `include_str!` of a non-UTF-8 file produces |
| `rustc_codes` | no | `error` only: the whole ordered list of codes rustc emits, when it refuses the program more than once — `["E0117", "E0206"]`. It is rustc's record and is verified against rustc exactly; it is not a second demand on busty (see below) |
| `notes` | no | a sentence for the reader; never read by the rig |

A `refuse` row's `phrase` is the half a diagnostic code cannot hold. `BUSTY002` says
a surface is not implemented; it says nothing about which surface, and the sentence is
what a reader and a build system act on. A case that declares one is refused only by a
message that carries it, so renaming a diagnostic — or answering the same construct
from another phase with a different sentence — fails the row instead of reading as
coverage. `conformance/corpus/fmt/char_width_refused.rs` is the shape: the code alone
would accept "a width is not implemented in this build", and the phrase demands the
`char`. A key that cannot mean anything for a case's kind is an error, so `phrase` on a
`pass` or an `error` row does not parse.

Every value but `exit` is a quoted JSON string — a bare token is an error, not a
second looser syntax — and `exit` is a bare integer. A quoted value has to be
UTF-8-encodable: `"\uD800"` is legal JSON and not a string any program can print.
That also bounds what a case can demand: a program whose output is not valid UTF-8
(`std::io::stdout().write_all(&[0xff])`) has no `stdout` a header can hold, and such
a case reads `corpus-invalid` with the bytes named — the format cannot express it yet.

Every case is built as `edition = "2024"`, in the dev profile, with no other flags.
The corpus cannot say otherwise yet: an `edition` key is not in the format, and the
edition a case's recorded stdout and exit were taken under is part of the contract
rather than a detail. When a case needs another edition, that is a new key and a new
line here, not an override buried in the runner.

## What the closure layer does not do, and why the corpus says so

A `Fn`/`FnMut`/`FnOnce` bound is checked against the closure's own kind and
signature at the instantiation the call site names; there is no `dyn`, no
`Box<dyn Fn>`, no iterator adapter and no `async`, and a user `impl Fn for …` is a
different surface. None of those is exercised here. The divergences that *are* named:

- **Closure parameter types must be annotated, or come from the expected signature.**
  `let f = |x| x + 1; f(1)` compiles under rustc, which infers `x` from the call;
  this build refuses it with `E0282` rather than guessing a parameter type from a
  call that may not exist yet. No case leaves a closure's parameter type to its call
  sites.
- **A closure is not coerced at a join.** `let f = if b { |x: i64| x + 1 } else { |x: i64| x + 2 };`
  compiles under rustc, which coerces both arms to `fn(i64) -> i64`; this build joins
  the arms with no expected type and refuses with `E0308`. Annotating the binding
  (`let f: fn(i64) -> i64 = if b { … } else { … };`) works, and no case leaves a
  closure at the join of an `if` or a `match`.
- **A call's callee must be a path.** `f(1)` is a call of a binding; `(f)(1)` and
  `(|x: i64| x + 1)(1)` are `BUSTY002`, because the syntax layer reads a call's
  callee from a path rather than from any expression. This is the pre-existing
  grammar, not something the closure layer narrows.
- **A parameter's `Copy`-ness comes from the instantiation.** A generic body is
  checked as the concrete program it becomes, so `fn call<F: FnOnce()>(f: F) { let h =
  f; h(); h(); }` compiles here — the closure passed in is `Copy` — where rustc
  refuses: `F` is moved by the first use, whatever the instantiation copies. A call
  *through* the parameter is exact (its kind comes from the bound), and a move of the
  parameter into another binding or into a capture is not tracked. The same is true of
  a plain generic value at master (`fn take<T>(x: T) { let y = x; }`), so no case
  depends on either form.
- **Capture is per variable, not per place.** rustc captures `p.x` alone; this build
  captures the whole `p`. A program that uses one field through a closure and
  another field directly is fine in both, but a program whose borrow checker result
  depends on the narrower capture is not in the corpus.
- **A capture is not borrow-checked.** The checker refuses a write through a
  captured variable that is not `mut`, and a moved value read twice, but it does not
  reason about the *lifetime* of a capture: two closures mutably capturing one
  variable compile here where rustc says `E0499`, and a write to a variable a closure
  borrowed compiles where rustc says `E0506`. The non-closure forms of both are
  already accepted at master, so this is the borrow checker's existing reach rather
  than something the closure layer removed; no case depends on it either way.
- **A closure inside a closure captures through the parent's environment.** The
  name may be the parent's capture, its parameter or its own local: a capture is a
  field of the environment the parent was handed, so the inner closure's environment
  is filled from that field rather than from a slot of the frame
  (`corpus/expr/closure_nested_capture.rs`), and a name the parent does not itself
  hold is one the parent captures in turn before the inner one is built.
- **A generic function read as a value takes the instantiation its position names**
  (`corpus/items/generic_fn_value.rs`): one address is one instantiation's, so the
  expected type is what settles the parameters — an annotated `fn(..)` binding, a
  parameter written as one, and a `map` step whose `FnMut(Item) -> B` bound names it,
  for the bare and the qualified spelling alike, exactly as rustc reads them there.
  A position that names none is rustc's `E0283`, `type annotations needed`
  (`corpus/items/generic_fn_value_unpinned.rs`): rustc defers the decision to a later
  call and this build settles it at the expression that reads the value, so the two
  agree on the sentence and on the binding it is reported at, not on the programs
  that leave the parameter to a call the binding never makes.

## What the generic layer does not do

- **A method's own parameters are settled by its arguments or written at the call.**
  `buffer.format(7u8)` settles `I` from the argument and asks `u8: Integer` of it;
  `buffer.format::<u8>(7u8)` writes the parameter instead, and a written list of
  the wrong arity is `E0107`. The instantiation is per call — `format(7u8)` and
  `format(9u64)` are two instantiations with two bodies — and an associated
  constant read through the parameter (`I::MAX_STR_LEN`) is that instantiation's.
  A `where` clause is still refused by name, so a bound has to sit in the
  parameter list (`fn pair<U: Size>(…)`), not beside it.

## What the arithmetic and data layer does not do

- **128-bit integers are first-class, and their trait surface is not.** `u128` and
  `i128` have literals, arithmetic, comparisons, casts and `parse`; `println!`
  writes them through the backend's own decimal routine because `printf`'s
  varargs have no 128-bit integer. `to_string` does not exist for any width here,
  and `size_of::<T>()` cannot be spelled with a tuple argument because this build
  has no turbofish: a case that needs a type argument writes it where inference
  can find it.
- **A tuple is a value, and it is read by field rather than by pattern.**
  Construction, `.0`, a multi-value return, a tuple in a field or a `Vec`, and
  `Copy`/`Clone`/`Debug`/`PartialEq` on a tuple of types that have them are cases.
  A tuple *pattern* is refused by name (`BUSTY002`, `corpus/expr/tuple_values.rs`
  is the value surface it does not cover), as are an ordering between two tuples
  and a `clone` of a tuple with an owning element. The pattern half belongs to the
  pattern framework in `corpus/expr/slice_patterns.rs` and friends rather than to
  this one; `docs/busty-compiler-architecture.md` states why.

## What the pattern and format layers do not do, and why the corpus says so

Slice patterns, a refutable `let` with `else`, and inline format arguments are in;
these are the shapes around them that are not, each refused rather than
approximated — `BUSTY002` where the surface is not implemented, and rustc's own
`E0425` for an inline format name written in a transcriber. Where this build is
*stricter* than rustc — the inline-argument refusal covers shapes rustc resolves —
no case can hold it, because a `refuse` case demands `BUSTY002` and an `error` case
demands rustc to refuse the program too: those shapes are named below and pinned by
nothing.

- **A slice pattern binds its elements by value; rustc binds them by reference.**
  On a `match` arm or a `let`-`else` over a `&[T]`, rustc's default binding mode
  gives `a: &i64` and this build gives `a: i64`. Every program that reads the value
  prints the same bytes — `corpus/expr/slice_patterns.rs` and
  `corpus/expr/let_else.rs` do exactly that — so the corpus cannot tell the two
  modes apart, and a body that writes `*a` or passes `a` where an `&i64` is wanted
  is a program this build does not have. That is why an element whose type is not a
  scalar (a struct, an enum) is refused outright: binding one by value would move a
  value out of a borrowed slice. `corpus/expr/slice_pattern_struct_element.rs`
  pins that refusal. A `&str` element is the one non-scalar spelling this build
  accepts, and it binds `&str` where rustc binds `&&str` — the same divergence,
  carried by the same rule. A variant payload read through a reference has it too:
  `let E::A(x) = &e;` binds `x: i64` where rustc's default binding mode gives
  `x: &i64`, so a program that writes `x` where an `i64` is wanted compiles here
  and is `E0308` there, and `*x` is `E0614` here where rustc reads through it. No
  case can hold a program one compiler takes and the other refuses, so the
  divergence is named here.
- **A pattern written with a type annotation is refused** — `let [x, y]:
  [i64; 2] = a;`, `let Some(x): Option<i64> = o else { return; };`, and the
  wildcard spelling `let _: i64 = 5;` (`corpus/expr/typed_pattern_let.rs`) — and
  only the annotation is missing: the same patterns without one are lowered.
- **`[first, .., last]`, `rest @ ..`, and literals or nested patterns inside a
  slice pattern are refused.** The first needs an index counted from the end, the
  second a subslice value, and the third an element test the length test does not
  make. `corpus/expr/slice_pattern_rest_middle.rs` is the first: rustc prints
  `1 3` and this build declines the file; `corpus/expr/slice_pattern_rest_binding.rs`
  and `corpus/expr/slice_pattern_literal_element.rs` are the other two.
- **A `match` over a slice whose length no type fixes needs a `_` arm or
  `[..]`.** This build tests a slice pattern's length but cannot prove that a set
  of lengths covers every value, so a match whose arms name some lengths is `E0004` —
  `corpus/expr/slice_pattern_exhaustive.rs`, where rustc reports the same
  uncovered `&[]`. `[..]` asks for no length and covers every slice, so it closes
  a match as `_` does (`corpus/expr/slice_pattern_dotdot.rs`), and
  `corpus/expr/slice_patterns.rs` carries the `_` arm rustc calls unreachable,
  because rustc *can* prove coverage there.
- **An inline format argument is a bare name.** `{value}` and `{value:?}` are in;
  `{n:>5}` (a fill, alignment or width spec) and `{0}` (an explicit argument index,
  `corpus/fmt/inline_arg_index.rs`) are refused by name, and so is a spec rustc does
  not read either, like `{a.b}`. So is rustc's explicit named argument,
  `println!("{y}", y = x)`: this build takes a positional slot or an inline name
  and nothing else.
  A format string a `macro_rules!` *transcriber* wrote is refused under rustc's own
  code, `E0425`: rustc resolves its inline name in the macro's syntax context,
  where a caller's local is invisible — and this build has no contexts, so it
  refuses rather than resolve a name rustc would not
  (`corpus/macros/inline_arg_in_macro.rs` pins that shape, where rustc refuses too).
  The refusal is broader than rustc's: a transcriber-written string that names the
  macro's own binding or a definition-site item, both of which rustc resolves, is
  refused here as well, and so is a call-site literal whose *text* matches one a
  transcriber of the same expansion wrote. A format string a *call site* hands in through a fragment
  keeps the call site's context and works (`corpus/macros/inline_arg_through_fragment.rs`),
  which is how the two are told apart (`corpus/macros/inline_arg_forwarded.rs` is
  the other side: a literal an outer transcriber wrote and forwarded to an inner
  macro, refused `E0425` as rustc refuses it). That comparison is text over the
  literals every open expansion wrote, so a call-site literal whose text matches one
  a transcriber wrote is refused as well — a second shape of the same over-refusal,
  and one no case can hold.
- **A `let` whose binding is a pattern, written in a transcriber, binds def-site
  names** (`corpus/macros/pattern_binding_in_expansion.rs`): rustc renames every
  name such a pattern binds, and so does this build — the pattern is rewritten name
  by name, the field a struct pattern names keeps its spelling (`P { x }` is
  spelled `x: x__macro…`), and a name the call site passes through a metavariable
  keeps the call site's. A name bound in a *`match` arm's* pattern is still refused
  by name; rewriting it means rewriting the arm it belongs to. An inline argument a
  transcriber writes — `println!("{x}")` — is still resolved by the name in the
  literal's text, so a placeholder naming a binding this pass renamed is `E0425`;
  write the argument out (`println!("{}", x)`) inside a transcriber until inline
  arguments learn the same rewrite.
- **A `let`-`else` whose pattern is irrefutable is accepted**, as rustc accepts it
  with a warning this build does not emit. An array pattern with a rest and `[..]`
  are irrefutable, and so is a variant pattern over an enum that has only that
  variant (`corpus/expr/let_single_variant.rs`). The borrow expression `&a` over
  an array carries that array's length — its type is a slice, but the place it
  borrows still has the array's type — so `let [x, y] = &a;` is irrefutable too
  (`corpus/expr/slice_pattern_through_ref.rs`). A slice whose length no type fixes
  is not, and needs its `else`: `&a[..]`, `&v`, and also `let r = &a; let [x, y] =
  r;`, because `r`'s type is the slice the borrow produced and the length is no
  longer in the type. That last shape is one rustc accepts and this build does not,
  so no case can hold it.
- **A slice pattern over `&v` for a `Vec` is accepted here where rustc refuses
  it.** `&v` is this build's slice, so `match &v { [x, y] => … }` and `let [x, y]
  = &v else { … };` both compile and read the vector's first two elements; rustc's
  scrutinee is `&Vec<T>`, which is not a slice, and it is `E0529` for both. A
  `refuse` case cannot pin an acceptance, so the shape is named here and pinned by
  nothing. A refutable pattern with
  no `else` is `E0005`, and an `else` block that completes is `E0308`. The clause
  sees only the scope around the statement, so a name the pattern binds is
  `E0425` inside it (`corpus/expr/let_else_scope.rs`), and one name bound twice in
  a single pattern is `E0416` (`corpus/expr/slice_pattern_duplicate_binding.rs`).
  Whether a clause can run is decided by the pattern, not by the value: rustc also
  drops a clause whose pattern can fail when it can prove the value matches, so
  `let Some(x) = o else { let y = 10 / 0; … };` over a `Some` is `BUSTY003` here
  and accepted there. Nothing pins a refusal rustc does not make.
- **A wildcard `let` over a place neither reads nor moves it**, so `let _ = place;`
  leaves the place usable; over a value it evaluates the value and drops it where
  the statement ends, and the moves that value's evaluation makes are kept
  (`corpus/expr/let_underscore_place.rs` for both halves, `corpus/expr/wildcard_moves_value.rs`
  for the move, `corpus/expr/wildcard_field_temporary.rs` for a field of a
  temporary). The drop is the one an expression statement has, which covers a `Box`,
  a struct and an array: a `Vec` or `String` temporary is released nowhere in this
  build, because a MIR temporary is in no scope — a standing difference of
  expression statements that the wildcard inherits rather than introduces.

## The three kinds

- **`pass`** — busty must reproduce rustc's observable behaviour: the same stdout,
  byte for byte, and the same status — an exit code, or the signal a binary dies of,
  which a run reports as a negative number. A refusal under `BUSTY002` — the code that
  means the surface is not implemented yet — is a `refused`, not a `failed`: a case
  not asked is a result rather than a bug, and the floor's `min_passed` is what
  notices when a case that used to pass stops passing. A refusal under any other
  code is a `failed` (`wrong-code`), because every other code says the compiler broke
  on a program it must compile — `BUSTY001` is an internal invariant, and counting it
  as a result would let a compiler bug read as coverage. Anything else — a different
  program, a crash, a build that stops with no code — is a `failed` too.
- **`refuse`** — the angle rustc accepts and busty does not implement yet. busty
  must stop with the coded diagnostic in `code` and emit nothing. That is a
  `refused`: a result, not a failure, and never counted as a pass. Every refusal
  the corpus asks for today is `BUSTY002`, so that is what every `refuse` case
  declares; the `code` is pinned per case so that the first refusal with a
  code of its own is a change the corpus has to be told about, not one it absorbs.
- **`error`** — the program is invalid and rustc rejects it with `rustc_code`
  (`code` when not written). busty must reject it with `code`. A refusal that agrees
  with rustc is a conformance pass — the one place a refusal can be one, because the
  case asks for a refusal. A case that has to record two different codes is a
  `failed` row reading `code-divergence`: both compilers refuse the program, and the
  diagnostic surface is not conformant yet.

`rustc_codes` is how a case states that rustc refuses a program *more than once*.
It is a record of rustc's answer, not a second demand on busty: `code` stays the one
code busty must emit, because a build system reads the first error and because
`compiler/corpus/refusals.tsv` asserts exactly one diagnostic per refusal — a second
error at one site is the shape a derived cascade has. Where the list does not open
with `code`, the row is a `passed` diagnostic that carries `divergence` (and
`--text` prints it), which is the compiler declining to say something rustc says.
The list is checked on both sides, so the record cannot rot: a rustc that stops
emitting the second code fails the row as stale, and a bustc that starts emitting it
fails the row until the list and the demand are made equal. The three unsized `Copy`
subjects are the cases that carry one today.

## The three verdicts

| verdict | meaning |
|---|---|
| `passed` | the two compilers agreed, byte for byte, or agreed on the invalid program and its code |
| `refused` | busty stopped with a coded diagnostic and emitted nothing, so nothing was claimed |
| `failed` | a miscompile, a crash, a wrong output, or a refusal a build system cannot read |

Every `failed` carries a `reason`:

| reason | whose defect it is |
|---|---|
| `mismatch`, `wrong-code`, `silent-accept`, `code-divergence` | the compiler's |
| `nocode` | the compiler's — it stopped with no diagnostic a build system can read; on the *reference* side it is the host's, and `--write` refuses a run whose reference never produced a result |
| `no-code` | the compiler's — its diagnostic is coded but the code is neither `BUSTY###` nor `E####`, so a build system can read the code but not trust it |
| `corpus-invalid` | the case's: rustc did not do what the header says |
| `timeout`, `unavailable`, `unrunnable` | neither: the build or the program did not finish, or cargo was not there |

`corpus-invalid` is checked on every run, so the corpus cannot quietly record a wrong
expectation, and the gate refuses to treat a `--write` as the fix for it.

## The floor

`floor.json` is the gate, and both rungs are **minima**. `min_cases` stops the
corpus shrinking: deleting a case is not a way to pass, and the count falling below
the rung is the commit that says so. `min_passed` fails on the commit that breaks a
pass. Neither is an equal count, because a rung that has to be moved up in every
commit that grows the corpus is a line two branches both write, and the merge they
then have to resolve by hand is this repository's most reliable source of
conflicts. The slack a minimum allows is not silent: the run publishes it
(`gate.slack` in the artifact, and the block above states how far the run sits above
each rung), and the scheduled writer raises both rungs to what master measured and
is held to leaving none of it behind. A rung that *falls* is a deliberate corpus
decision and appears in a pull request's diff as exactly that. `failed_exempt` names each known defect by case *and* reason, so a
different failure of the same file still fails, and an exemption that stops failing
— or starts failing for another reason — fails the gate until it is retired. A
`refuse` case the compiler has outgrown is the same kind of debt: the scoreboard
marks it `promote`, and the gate fails until the case is flipped to `pass`. A branch
that outgrows a row promotes it in the same pull request — authoring a `refuse` row for a
surface the same change implements is how three masters went red in one morning — and
the writer promotes any row it finds outgrown at measure time, in the same commit that
raises `min_passed` over it: it holds the observation, and it is the only actor able to
raise the rung. **`compiler/corpus/promotions.tsv` is the writer's file**: a branch that
appended a row to it stranded every other branch that did, and GitHub computes a pull
request's mergeability without running custom merge drivers, so `merge=union` cannot save a
shared line. A branch names its promotion in the commit message and flips the header; a
branch whose change set carries that table is refused by name.
`refused_exempt` is the mirror image of
that budget: a case the corpus declares `pass` that this build refuses lands in the
refused tally, which no floor counts, so without a rule it would be born dead and
the gate would stay green. Each entry names the case, the code and the phrase it refuses with,
and the surface it waits on, and the gate compares the code and the phrase against
what the run produced, so a different refusal of an exempted case fails too; an
entry whose case starts passing is stale and fails the gate.

## Running it

```
./scripts/conformance.py --check          # the page re-derives from the artifact (default)
./scripts/conformance.py --mutate         # ... and every integer the block publishes is gated  (CI)
./scripts/conformance.py --gate           # run, then enforce floor.json                          (CI)
./scripts/conformance.py --write --as-writer   # the scheduled writer only
```

`--write` is the scheduled writer's: it runs the corpus, writes
`scoreboard.json`, raises `floor.json`'s rungs to what it measured and re-renders the
block, in one commit (the `derive` workflow (`.github/workflows/derive.yml`)). Without `--as-writer`
it exits 2 before measuring anything and names the writer, because a branch that
regenerates these files is exactly the copy of a number that two branches then
conflict over. A branch adds its case and states no count.

`--gate` on a branch does not read the files in its tree at all: it takes the floor
and the scoreboard out of `origin/master` (`git show`, or `--master-ref` for another
revision) and holds this head to what that record claims, row by row — a case master
passes must still pass, a case master refuses must still be refused, no case may
vanish, and the totals may not fall below master's rungs. So a branch is judged on
master's guarantees however far behind master it is, and it never has to re-derive a
number to go green. When master lands something new, the next rebase is a text merge
of the branch's own lines; the artifacts are not in it.

A case's build gets `CONFORMANCE_BUILD_TIMEOUT_S` seconds (default 180) and its run
`CONFORMANCE_RUN_TIMEOUT_S` (default 20). A reference that times out is a host failure,
not a case failure, so `--write` refuses to record it: raise the limit for a case that
is genuinely slower than the default.

Exit 0 when the check passes and, with `--gate`, the floor is met; 2 on any
disagreement between the page and the artifact, an unmet floor, a `--write` without
`--as-writer`, or a case file that does not parse; 4 when the committed scoreboard is
missing or empty, so a caller can tell a missing artifact from a failed gate.

`--gate` has two modes. As a branch (`--gate`) it enforces the floor and the
exemptions, requires the *committed* scoreboard to be internally consistent and to
render the block the page publishes, and reports — without failing — how far the
branch's run is from the committed record (`stale`), because that record is a
measurement of master and the writer refreshes it hourly. As the writer
(`--gate --as-writer`) it requires the committed scoreboard to be *this* run, row by
row, and the floor to carry no slack.

`--run` is a recording of the corpus, not a verdict: it exits 0 whenever the run finished,
even with a `failed` row in it, and 2 only when a case file does not parse or the compiler
is missing.

`--write` records the same run in the artifact and the block. It proves the new page
re-derives first, so a page that would not check leaves both files untouched (exit 2). With
the page proved, it writes both and exits 0 when the floor is met, 2 when it is not — the
artifact still records a red corpus, because that is a fact to keep and the exit says so.

A caller that wants a red corpus to be a red exit code runs `--gate`.
