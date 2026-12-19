# The busty compiler: phases, crates, and the per-phase memory budget

This is the design the four phase threads write into. It fixes the shape — the
phases, which of them may hold crate-wide state and which may not, the interfaces
between them, and the resident bytes each one is allowed at 1,000,000 lines — and
it ships a workspace skeleton in `compiler/` whose phases are empty and whose
boundaries are real.

What it is not: a speed claim, a compiler, or a measurement of itself. The numbers
below are the prototypes' numbers; the compiler does not exist yet, and every row
that is judgement says so on its own line.

The premise is the plan's, and it is measured rather than assumed: rustc's
1,000,000-line peak is 8,318.6-8,509.6 MB and 6,093.50 MB of it is resident before
codegen starts; of that front end, the three biggest windows are MIR build
(2,018.70 MB), the expanded AST (1,424.20 MB) and monomorphisation (994.40 MB),
while the two rows the flat store already models — HIR and types — are the two
smallest. So the rewrite is a front-end rewrite, and its shape is
residency, not cleverness.

## 1. The shape

Eleven phases, seven of them per item and one of them not a Rust pass at all.
Two of the boundaries are not rustc's, and both are load-bearing:

- **expansion sits between parse and lowering**, because a macro produces items
  and the store only ever holds items;
- **coherence is a pass of its own**, after registration and before any body,
  because a per-item check cannot resolve a call against an impl it has not yet
  seen (`docs/typeck-per-item.md` §4).

| # | phase | unit | may hold crate-wide | resident at 1M | basis |
|---|---|---|---:|---|---|
| — | cli / driver | invocation | no | 4.0 MiB | judgement: argv and one response file |
| 1 | parse | one file | no | 6.553 MiB | measured, `experiments/syn-cost` |
| 2 | expand | one file | no | same row, plus the host process | measured / judgement |
| 3 | lower | one item | writes the store | inside the store row | — |
| 4 | resolve | pass 1 crate-wide, pass 2 per item | module tree + def map, and the dependency index | 2.0 MiB + 14.305 MiB | judgement, anchored on two measurements |
| 5 | coherence | crate-wide, once | the impl index (R1-R3) | 3.172 MiB | judgement on a measured impl count |
| 6 | type check | one body | no | 0.196 MiB | measured, `mir-split` |
| 7 | MIR | one body | no | same row | measured, `mir-split` |
| 8 | borrowck | one body | no | same row | measured, `mir-split` |
| 9 | monomorphise | one item | the instance set | 6.907 MiB | judgement at a measured 40.0 B per item, ±2x, on a crate that is a 59-line stub (§5) |
| 10 | codegen | one item | the feed's per-item index | 32.012 MiB + 6.907 + 0.0330 MiB per 1,000 items | measured, `pipeline` + `feed` |
| 11 | link | out of process | no | 0 in our RSS | judgement: `cc` is a child |

The numbering is `busty_driver::PHASE_ORDER`'s, and a test asserts a session's trace
is that sequence. Two rows are not passes: the driver is a service that reads
argv, and the dependency metadata reader lives inside resolve's pass 1.

Two structures are genuinely crate-wide: **the store**, which is the budget, and
**the impl index**, which is the only crate-wide *type-level* structure a per-item
checker cannot drop (`docs/typeck-per-item.md`). Everything else crate-wide is
single-digit megabytes, and everything else large is per item and freed. That is
the design's whole bet.

Closures add a third crate-wide surface without moving the bet: each closure
*expression* — per instantiation, since a closure in a generic body is built once
for each one — is two defs (the shim its body belongs to and the environment ADT
its captures live in), a `BodyData` row, a `ClosureRow` naming both defs, the
environment's layout in the resolver, and the shim's signature. `Store::truncate`
reaches `hir`, `bodies` and `defs`, so a per-item mark *would* drop the closure's
def and body row while its `ClosureRow`, its captures and its signature stay — and
a `DefId` is a `Vec` index, so the surviving row's `shim` and `env` would then name
whatever def took those slots. No pass takes that mark today (see "The per-item
property is a parser property" below), so the surface is wholly crate-wide even
though half of each closure is per item: the half that stays is the half a
truncation cannot repoint. It is small (rows per closure, not per line), and
`resident_bytes` counts
the arenas it lives in: the closure rows with their names, captures and signature
vectors, the pointee table and the pointer signatures. What it does not count is
the shim's entry in the resolver's signature table and the environment layouts
there, so the store row is a lower bound on a closure's cost rather than the whole
of it. It is the price of the
property that matters: a closure's body is an ordinary item body, so nothing
downstream of the checker has a calling convention for closures to learn.

Generics add two costs to that bet and they are stated here rather than priced
away. First, the resolver holds one **instantiation row** per concrete argument
tuple (its template and its arguments) and one clone def per row: an instantiation
*is* a def, which is what keeps MIR and codegen free of generics, and the row is
the trade. Second, a generic item is a **template**: its body has no concrete types
until a call site names them, so the item pass checks it once per instantiation and
keeps the template's statement tree for the whole compilation instead of freeing it
with the first body — the one place this layer gives up "one body resident at a
time", and it applies only to templates (`Resolution::pending` and the `Job` list
in `busty-driver`).

A template's body is checked **twice over**, and the two checks answer different
questions. At an instantiation every bound the body needs is answered by the
argument, so "does this body need more than the signature promises?" is never asked
there; the item pass therefore walks the crate's free generic functions once more at
the end with each parameter an opaque type carrying only its declared bounds
(`busty-typeck`'s `MissingBound`, recorded by `Checker::record_missing_bound`), and a
bound the body needs and the declaration does not write is rustc's `E0277` — at the
declaration, whether or not anything instantiates it. The same open check is what a
side body file needs before a body can be carried at all, so it is one mechanism
with two readers rather than two. It costs one body resident and one scratch
diagnostic bag at a time; a shape it cannot decide — a parameter reaching an
operation through an `impl`'s parameter list, a vocabulary this build lacks — is
left to the instantiations, which still check the body exactly as they did.

### Where the store's arenas sit

One `Store`, six arenas, all of them `Vec`-backed rows addressed by `u32` ids:

| arena | row | measured at 1M | why it is that size |
|---|---|---:|---|
| `hir` | 16 B per node | the block's row understates it | the shipped `HirNode` is a span, a `u8` kind and a `def`, and `busty-store` asserts that its size is 16 B — where the 12 B node is the flat-store prototype's packed shape, which is what §10's block prices |
| `body` | 87.3 B per body | 9.13 MB | one span and a statement count per body; the body's *nodes* are HIR rows |
| `def_index` | per def | 14.00 MB | the path index name resolution is keyed in |
| `strings` | 69.3 B per string | 5.31 MB | 76,559 distinct strings at 1M lines |
| `types` | 53.3 B per type | 3.41 MB | 63,982 types; `TyData` itself is 24 B and the rest is the interner's table, and this is also the surface coherence is keyed in |
| `files` | 8.0 B per file | 0.07 MB | `u16` file ids: 65,535 files, refused by name above that |

`HirNode` is `{kind: u8, span: {file: u16, lo: u32, width: u16}, def: u32}` — 13
bytes, 16 by alignment, and `compiler/crates/busty-store` asserts exactly that at
compile time. A `Span` is 8 bytes and a `FileId` is 2, so a diagnostic's location
costs nothing to carry. The row this build pays is therefore **16 B a node**: the
12 B figure in the table below is the prototype's packed node, and because §10's
block is rendered from that artifact its HIR row is a lower bound on this design
rather than a price of it.

**The per-item property is a parser property, not a truncation.** `Store::mark`
and `Store::truncate` exist in `busty-store`, and their only caller in the tree is
the unit test named for them (`truncation_drops_a_body_and_its_nodes_not_the_def`);
no pass takes a mark, so nothing gives a store page back mid-compile. What makes
the store per-item is `strip_fn_bodies` in `busty-syntax`, which `parse_file` runs
before the parser sees the source so every `fn` body arrives as padding, and the
item pass in `busty-driver`, which re-reads one body at a time out of the source it
keeps and **takes** it from `Session::bodies` on use. The driver's own
`memory_rows` says the same in its comment: the lowered bodies are not in the store.
Two consequences for anything built on this page — a structure added to `Store` is
resident for the whole compile, whatever its phase, and "sharpen the truncation" is
work on a path nothing runs.

## 2. Parsing: `syn` in v1, behind a boundary

**The choice is `syn` 2 for v1**, and the memory argument does not decide it —
the diagnostics argument does.

What it costs, measured (`experiments/syn-cost`, both arms over the same trees):

- **holding the parsed crate** costs 1,413.8 B per source line, which is
  1,413.84 MB at 1M lines — nine times the target, and the same order as rustc's
  own expanded-AST row. Any design that parses a crate and then lowers it is dead
  on that number alone.
- **one file at a time** costs 6.553 MiB at its peak over a real crate of
  2,706,051 source bytes, and the worst single file on the 500k tier adds
  0.383 MiB above the run's previous high-water mark. The per-file cost is the file, and this is the only reason a `syn`
  front end is affordable.
- the structures themselves: `syn::Item` is 352 B, `syn::Expr` 176 B, `syn::Stmt`
  352 B, `syn::Type` 224 B, `syn::Attribute` 256 B, `syn::Signature` 288 B, and
  `proc_macro2::TokenTree` is 32 B. Those are `size_of` readings, not estimates.

So the parse phase's contract is: **never hold more than one file's AST**, and the
front end is a trait (`busty_syntax::Frontend`) so the v2 parser replaces it
without touching a downstream phase. The store is the boundary: after lowering,
nothing downstream sees a `syn` type.

What `syn` costs in diagnostics, named rather than waved at:

- it is one grammar, not an edition-parameterised one, so an edition-2024-only
  parse error is reported with the 2021 edition's reading;
- it reports one error per file and stops, so a crate with ten syntax errors takes
  ten runs to see them;
- its messages are its own, so a parse diagnostic carries `BUSTY002` and `syn`'s
  text, not the `E0xxx` and the wording a reader of rustc expects.

That is a real v1 gap and it is the first candidate for the v2 front end. What it
is *not* is a coverage gap: `syn` parses the stable language, including the
macro invocations the expansion phase needs as token trees (a `TokenTree` is 32 B,
so one file's token buffer is bounded by the file's token count).

## 3. Expansion, and the proc-macro host

A crate's macros are expanded file by file, the files spliced into one item tree
first, on the parse phase's budget; the engine serves that whole tree, so the
invocation and token budgets are the crate's and the item walk's places run across
it. Two engines:

- **`macro_rules!`** is ours, in-process, operating on token trees. Nothing about
  it is a memory risk at file granularity: a definition is its arms' token
  streams, and an expansion writes the transcriber back out as tokens that the
  same front end parses again, which is rustc's shape — an item a macro produces is
  an ordinary item to every later phase, on the file's budget like a written one.
  Three bounds make a pathological program a refusal rather than unbounded work —
  rustc's own `recursion_limit` for a chain of expansions, and a per-crate
  invocation count and token-volume budget for a macro that multiplies instead of
  recursing — each `BUSTY004` naming the macro. The depth bound is
  `RECURSION_LIMIT` in `crates/busty-syntax/src/macro_rules.rs`; the invocation
  and token budgets are `EXPANSION_LIMIT` and `EXPANDED_TOKENS_LIMIT` in
  `crates/busty-syntax/src/lib.rs`, where the diagnostic that reports them is
  raised, so a number and its refusal are read together. A definition's *scope* is
  its module: `macro_rules!` is textual, so a definition is in scope for the items
  and bodies after it, and a definition written in a `mod` — written or produced by
  a macro — reaches that module and the modules inside it, never the file around it;
  a call in a body is answered from the item's own stamped scope — its module path
  and its place in the item walk, a counter that runs across the crate and never
  resets, so the file check in the lookup is what keeps one file's places from
  answering another's — because a body is expanded in its own pass and items a
  macro writes all keep the invocation's span. Hygiene is a rename rather than a syntax
  context: the names a transcriber binds are made unique per expansion, and every
  use of one moves with it, which the resolver that follows can honour. What stays
  as written is what a name's *position* says it is not the binding — a field or a
  method after `.`, a path segment after `::`, and a struct-literal label, whose
  shorthand value is renamed under the label it keeps. A closure parameter is a name
  the transcriber writes and is renamed like a `let`, and its scope ends at the next
  comma — where a `fn`'s parameters end at its body instead, since a return type may
  carry a comma of its own (`fn f() -> Pair<i64, i64>` keeps its parameters bound);
  the one binding shape it cannot rename — a name bound in a pattern, a `match` arm's or a destructuring closure
  parameter — is refused by name rather than resolved to the caller's.
- **proc macros** are not. A proc-macro crate is a dylib linked against the
  sysroot's `proc_macro`, and expanding one means speaking rustc's bridge ABI.
  Kriday's ruling allows a **rustc host process**, which is the route
  rust-analyzer's `proc-macro-srv` and rustdoc already take: `busty-macro-host` is
  a separate binary the driver spawns, and the expansion request crosses a pipe.

The memory consequence is stated where it lands rather than where it is
convenient: **the host is a second process with its own floor**, so a tree peak
that includes an expansion is this compiler's peak plus the host's. The budget
below is a single-process budget and says so. Anything that claims a peak for a
crate with derives in it has to say which process it means.

That choice is now measured rather than assumed: `docs/proc-macro-hosting.md`
records what in-process loading and a host process each cost on the device for one
expansion, the working derive the compiler expands end to end, and every
`proc_macro` API the host refuses by name. Its figures are rendered from
`compiler/slice/macro-host-cost.json` and gated by `./scripts/macro_host_cost.py`;
the compiler workspace pins the rustc release whose bridge the host speaks, because
that boundary is unstable.

## 4. Type checking and borrow checking: the minimum, and what is deferred

The measured case for the per-item shape is in `docs/typeck-per-item.md`: the
`type_check_crate` window is 659.40 MB at 1M lines and 42.0% of it is
coherence, but the part a per-item checker may not drop is the impl index — 104 B
per impl over 31,986 counted impls, which is what the 3.172 MiB row above is.

**The minimum that makes a real crate type-check** (blueline plus its tree):

- inference over a body with integer/float literal variables, arrays, tuples,
  references, and `?` desugaring through `From`;
- traits with generic parameters, supertraits, default methods, associated types
  and associated consts, and method resolution with autoderef;
- blanket impls, `dyn Trait` with object safety, `impl Trait` in both positions,
  and where-clauses on items and methods;
- lifetimes as regions in signatures: named parameters, elision, variance and
  outlives relations — resolution only needs the *names*; inference happens per
  body;
- const generics for array lengths, and const evaluation over a literal/arithmetic
  subset;
- coercions: deref, unsize, never-to-any, and function-pointer subtyping.

**Deferred, each with a diagnostic that fails the build** rather than a silent
acceptance:

| deferred | what degrades | the diagnostic |
|---|---|---|
| specialization (`default fn`) | cannot be checked at all | `BUSTY002` on the item: `specialization is not implemented` |
| const evaluation beyond the literal subset | a const cannot be computed | `BUSTY002` naming the const, so an array length never silently becomes zero |
| borrow-check cases only Polonius resolves | a valid program is rejected | `E0499`/`E0502` as rustc emits them — **the checker is weaker, so it rejects** |
| cross-item inlining and MIR optimisation | codegen sees unoptimized MIR | `-Zmir-opt-level` is refused; no silent no-op |
| `-C lto` other than `off` | whole-crate IR is exactly the shape this design removes | `BUSTY002`: `-C lto=thin|fat is not implemented` |
| let-chains, `gen` blocks and other edition-2024 surface not yet lowered | an item is not lowered | `BUSTY002` on the item |
| lints (`-A/-W/-D/-F`) and `--cap-lints` | no lint is emitted, and `--cap-lints allow` is honoured trivially | accepted and ignored; a lint this compiler lacks cannot fire |

### What `unsafe` is here, exactly

**An `unsafe` block is a scope the checker stops policing. It is not a new
lowering.** The body of `unsafe { … }` is checked, lowered and emitted exactly as
the same body outside the block would be: no MIR statement, no codegen rule and no
calling convention is different inside one. What the block changes is one counter
in the type checker (`Checker::unsafe_depth`), and the three operations that read
it:

| operation | outside `unsafe` | inside `unsafe` |
|---|---|---|
| `*p` where `p: *const T` / `*mut T` | `E0133` | the load at the pointer's address |
| `*p = v` | `E0133` | the store at that address |
| `s.get_unchecked(i)` | `E0133` | the element's address, with no bounds check at all |

That is the whole of it, and it is the honest score: this compiler has no
aliasing model, no provenance and no borrow checker to switch off, so an `unsafe`
block neither buys nor costs information downstream. A program whose raw-pointer
code is correct compiles and runs; a program whose raw-pointer code is wrong
produces wrong values, exactly as rustc's would after its own (unchecked)
lowering. rustc's other `unsafe`-only surface — `unsafe fn`, `union`, `static
mut` — is still refused by name, so nothing else is silently admitted.

**Raw pointers go over the layout that already exists.** `*const T` / `*mut T`
for a number, a `bool`, a struct, an enum or `()` is one word — a zero-sized
pointee is C's `void*`, and nothing about the width asks it for a layout, where a
pointer to a slice carries the slice's own pair of words instead — an element is
addressed by its own size, and `as` converts between a pointer and an integer,
between pointers, and from a reference. The arithmetic a real crate writes is carried as
methods, not as operators: `p.add(n)` / `p.sub(n)` take a `usize`, `p.offset(n)` /
`p.wrapping_offset(n)` an `isize`, `p.wrapping_add(n)` and `p.offset_from(q)`
answer, and `p.is_null()`, `p.addr()`, `p.cast::<T>()`, `p.cast_const()`,
`p.cast_mut()`, `p.read()`/`p.write(v)` complete the one word a raw pointer is
(`busty-typeck`'s `raw_ptr_offset_call` and its neighbours). The **operators**
(`p + 1`) still have no implementation, so they are rustc's `E0369` — a
diagnostic, not a silent no-op, and not the `BUSTY002` this document would give a
construct the compiler knows it lacks.

### The method surface a real crate calls

Built-in methods exist on the prelude types rather than through traits, because
the traits a caller would reach them through are not all in this build yet — `Index`
is still absent, though `Iterator` is a floor declaration and `Clone` is
synthesised, so a bound and a `.clone()` resolve. The
list is closed and named: `get`, `get_unchecked` and `len` on an array, a slice and
a `Vec`; `unwrap_or`, `is_some` and `is_none` on an `Option` and on the
`Option<&T>` a `get` returns; `wrapping_add`, `wrapping_sub`, `wrapping_mul`,
`wrapping_shl`, `wrapping_shr`, `wrapping_neg`, `checked_add`, `checked_sub`,
`checked_mul`, `checked_div`, `trailing_zeros` and `leading_zeros` on an integer,
beside the `&`, `|`, `^`, `<<` and `>>` operators; and, on a `HashMap`, `insert`,
`get`, `get_mut`, `contains_key`, `remove`, `len`, `entry().or_insert()` and
`iter()`, with `HashMap::new()` taking its two types from the annotation. A method outside the list is
rustc's `E0599`, which is what a missing built-in should look like.

Three limits are worth stating because a reader will meet them. An `Option<&T>` has
no spelling and no pattern: it can be read with `unwrap_or`/`is_some`/`is_none`, but
`match s.get(i)` is refused, because `Option` is a built-in type here and not a
type a source can name. A shift's count wraps — `1u8 << 8` is `1` — where rustc
leaves it undefined behaviour; a *constant* count at or past the width is refused
under `arithmetic_overflow`, which is where the two compilers agree. And a borrow
(`&x`, `&mut x`) of a place whose type is still inferred is refused by name: the
borrow's shape — a reference to a struct, or to a number — is decided where the
`&` is written, and an unannotated `let mut n = 41; bump(&mut n)` has not settled
`n`'s type there. Annotate the binding (`let mut n: i64 = 41;`) and it is accepted;
passing a literal (`&0`, `&false`) is already accepted, because the literal's type
is its own.

**A byte-string literal is `&[u8; N]`.** `b"…"`, its raw form `br#"…"#`, and `b'x'`
as a `u8` are source this build reads: the bytes are an array value and the literal
is a reference to a slot holding it, so an index, a length and a range are the
array's, and `*b"…"` is the array itself — the shape a `const` byte table is
written in (`const LUT: [u8; 200] = *b"…";`). What is still refused is `&*b"…"`,
which is a borrow of a temporary and not a byte literal's own rule.

**A reference to a container or an array is read through.** `&T` and `&mut T` for a
pointee the checker already knows — a `Vec`, a `String`, an `Option`, an array — are
one word holding the referent's address, and the referent decides what an index, a
range and a length are: `buf[i] = v` on `buf: &mut [u8; 4]` writes the caller's
array, `buf.len()` and `buf.is_empty()` are the array's own, and `&buf[1..3]` slices
the referent. A method called through one is the pointee's method, and a write
through a `&` is `E0596`. An array's raw-pointer surface is there too: `as_ptr`
and `as_mut_ptr` answer the address of the first element, for an array as for a
slice.

The rule behind that table is one line: **where the compiler is weaker than rustc
it must refuse, because a false rejection breaks a build and a false acceptance
corrupts one.** Every row above is a refusal; none is a silent pass.

### `std::collections::HashMap`: a runtime, and what its bounds are here

The map is the first standard container whose algorithm is not written in the
subset this compiler reads. `Arc`, `Mutex` and `OnceLock` are source in
`busty-driver/src/prelude.rs` because their leaves are one instruction each; a
hash table's leaves are a probe sequence, a growth and a rehash, and the subset
cannot express them, because `Vec<T>` and `Option<&T>` both refuse a *parameter*
(`Vec<Param>` is "a vector of `{type parameter}`") and a map's storage is exactly
`Vec<(K, V)>`-shaped. So `std::collections::HashMap` is two things:

- **A declared type.** `HashMap<K, V>` and `Entry<K, V>` are ordinary prelude
  structs holding one private word (and, for the entry, the key), so the type has a
  layout the backend emits, a `Drop`-shaped glue that frees the block, and a name a
  diagnostic can print. Nothing else about them is source: every method a program
  calls is the compiler's, like a `Vec`'s, because every answer one gives is an
  `Option<&V>` or a `&mut V` and no declared method could name those for a key and
  a value that are still parameters.
- **A runtime.** `compiler/crates/busty-driver/src/hashmap_runtime.c` is open
  addressing with linear probing, a byte of state per slot, a load factor of three
  quarters counting tombstones, and FNV-1a over the key's bytes — the value's own
  width for a scalar, the string's content for a `&str`. A C compiler named by
  `$CC` at *build* time (default `cc`; its words are the program and its arguments,
  so `CC="ccache cc"` works — no shell quoting, so a compiler path with spaces is
  not one it honours) compiles it to an object when `busty-driver` is built, and
  the driver carries that object inside itself and links it into **every** binary
  — not only one that names a map, because a library crate that uses one archives
  calls the final link cannot see through an archive's symbol table. So a binary
  link writes the object where the linker can read it and runs no C compiler of its
  own. Before this the object was built at the first link on each host, so the C
  front end compiling `std_runtime.c` sat inside that link's process tree, and a
  host whose `$CC` was broken refused every binary with `BUSTY002` naming a
  compiler the link did not need. A library link is an `ar` and pays nothing.
  **Building this compiler needs a C compiler**, which is the one thing that moved
  from run time to build time: `cargo build` without one stops at `busty-driver`'s
  build script naming the file it could not compile, where before it built and then
  refused every binary.
  `-C linker` still names the driver the final link is handed to. A build that links this
  compiler's objects itself — `--emit=obj`, or an rlib carried somewhere else —
  has to link `hashmap_runtime.c` beside them: the runtime's definitions are not in
  any object this compiler emits. The algorithm is unit-tested
  on its own (`cc -DBUSTY_MAP_TEST hashmap_runtime.c`, run as a gate by
  `crates/busty-driver/tests/hashmap_runtime.rs`): a thousand inserts, an
  overwrite returning the value it replaced, five hundred removals with tombstone
  reuse, re-inserts, an order-independent iteration sum, `probe`/`put_at`, and
  `&str` keys matched by content.

What the map's key may be is the compiler's `K: Hash + Eq` obligation, answered
here rather than left to a trait it cannot call: an integer, a `bool`, a `char` or
a `&str` is hashed by the rule above, and any other key is refused **at the
instantiation**, naming the key — because hashing a struct's bytes would hash its
padding, which is a wrong table rather than a missing feature. A *value* is an
element type — a number, a `bool`, a `char`, a struct or an enum — because every
lookup answers it as `&V` or as an `Option<V>`; a `&str` value is refused for the
same reason a `&str` slice element is. The divergence is
in `compiler/corpus/README.md`, with the iteration order (the probe's slot order,
never rustc's) and the `&str`-key binding (`&str`, not `&&str`).

## 5. MIR, borrow checking, and monomorphisation

MIR is built one body at a time and dropped when its object exists. The measured
per-body cost in the sweep runs up to 201.1 kB, which is the row the budget uses
(0.196 MiB). That is the entire replacement for rustc's 2,018.70 MB
window: not a flag, a residency rule.

Monomorphisation is the one place where a prototype measured the wrong thing and
the design changed because of it. rustc's collection window is 994.40 MB, but the
part that survives a per-item pipeline is the *bookkeeping*. The only per-item
index any artifact in this repository prices is the codegen feed's own bundle
index, **40.0 B per item** — 7,242,760 B over 181,069 items, the 6.907 MiB row in
the block — and it is the *feed's*, not a monomorphisation index: what it maps is
an item to its bytes on disk. The instance set a real monomorphiser keeps has no
artifact behind it, so the block prices it at the same 40.0 B per item and labels
it judgement with a ±2x band; at the ceiling the peak is 166.425 MiB. The
collector's walk does not disappear; it becomes one item's instantiation at a
time.

**What ships today is a stub, so that row prices a structure the tree does not
have.** `busty-mono` is 59 lines. Its `instantiate` pushes
`Instance { def: mir.owner, subst: [0, 0] }` for any body with a non-empty block
list, and `InstanceIndex` is a `Vec<(DefId, u32)>`; its one caller is the item pass
in `pipeline.rs`, which hands the `Vec` straight to codegen as `instances`. The
substitution is not missing — an instantiation *is* a def, minted by `busty-resolve`
before mono, which is what keeps MIR and codegen free of generics and why the crate
can be 59 lines. So "the monomorphisation phase" is not a work item: the generic
machinery it names lives in `busty-resolve` and `busty-typeck`, and this crate is
the seam that carries their answer.

## 6. Codegen: one item at a time, on either backend

**Which backend these rows price — and which one ships.** A plain `cargo build`
selects this compiler's own x86-64 encoder, not LLVM: `selected_backend()` in
`busty-driver/src/pipeline.rs` returns `Native` unless `BUSTY_BACKEND=llvm`, and
`select_backend` builds `NativeBackend` by default. That backend is
`busty-codegen/src/native/` — `lower`, `direct`, `x64`, `elf64`, `ar` and `mod` —
which reads the same module text the LLVM backend produces and compiles it to
machine code and an ELF64 object in-process: "Zero `llc` spawns, zero libLLVM
linking. Memory is O(largest single item): one module text + one object buffer,
both dropped per item" (the module's own opening page).

Every row in this section is measured on the LLVM prototype's module shape, and
that is what the budget is written on; LLVM is the *optional* arm
(`--features llvm`, §11). So read the rows as the priced path rather than the
shipped one: the native arm spends no LLVM context, no assembler child and no
libLLVM, and its own peak is what `--print=busty-memory` and `check_bar.py` read.
`--print=busty-backend` is how a run says which arm it took, and the corpus's two
LLVM-specific files exist because the arms do not always agree.

The measured shape, and the one the budget is written on:

| arm | 100k | per 1,000 items | reading |
|---|---:|---:|---|
| feed, one reused context | 56.535 MiB | 0.2092 MiB | the crate's IR is never resident |
| feed, a fresh context per item | 55.145 MiB | 0.0330 MiB | and LLVM's own retention goes too |
| batch, one module | 162.156 MiB | 6.0210 MiB | rustc's one-CGU shape |

Composed with the front half in one process at 1M lines: 133.133 MiB with a fresh
context per item, 159.234 with one reused, and 230.949 with every item's block
held. A fresh context per item is worth 26.101 MiB at that size, which is why
`busty-codegen` owns a `ContextPool` whose whole job is to refuse a second live
context.

One module costs 24.629 MiB over an empty context (52.62 against 28.00 at 100k),
which is why a codegen unit is an item and never a CGU: a 16-way CGU split is
what rustc spends over half its codegen footprint on.

**What the compiler must do differently from the prototype**, and this is the part
the measurements do not cover: the prototype built its IR from bundle rows and
says so in its own README — a stand-in, not Rust semantics. The real backend
consumes `MirBody`: real types, real terminators, real calls, real aggregates.
Nothing about the feeding shape changes; the provenance of the IR does, and
LLVM's per-module cost with real (rather than stand-in) IR is the one number in
this document that no prototype can price. It is also why the codegen row is
labelled measured *for the feeding shape* and not for the IR.

## 7. Metadata, the sysroot, and why a rmeta reader exists

Crates this compiler builds carry its own metadata. The sysroot does not: `core`,
`alloc` and `std` are rustc's, and using them means reading rustc's `.rmeta`,
which is unstable and version-locked. That lock is contained in one crate
(`busty-meta`, with `RUSTC_META_VERSION` naming the toolchain it speaks), because
it is the only place where a rustc upgrade is a code change.

The memory rule is measured, not modelled. A decoded image is not a fixed share
of its file: `libcore.rmeta` is 63.2 MB and costs +8.5 MB resident when touched,
while serde_json's 1.42 MB image costs +7.1 MB — a resident fraction of 0.13x to
5.0x, so the row is charged per touched image and never as a fraction of the
sysroot's 105.8 MB of `.rmeta`. The 14.305 MiB row is the plan's index model at 1M lines (judgement),
with those two readings as its only anchors.

## 8. The driver: a drop-in `RUSTC`

Kriday's decision is a compiler that stands in rustc's place — `cargo build` with
`RUSTC=bustc`. The binary is `bustc`; it shipped as `bustyc` until the rename, and
the new name is the only one — no alias binary, no compatibility shim, so `RUSTC`
names one executable and every script builds and looks for that one. That makes the
CLI contract a phase with a budget rather than an afterthought, and the surface is
exactly what cargo does, in order:

| cargo's step | invocation | what bustc must do |
|---|---|---|
| probe the compiler | `bustc -vV` | print `host:` and `release:`, plus the `LLVM version:` line |
| learn the artifact names | `bustc - --crate-name ___ --print=file-names ... -C metadata -C extra-filename` | apply rustc's naming rule, one name per line |
| compile one crate | the full flag set below | compile, emit, exit 0 / 1 / 101 |

The compile line, verbatim from a `cargo build -v` on edition 2024, is the
acceptance test in `compiler/crates/busty-driver/src/cli.rs`:

```
--crate-name blueline --edition=2024 src/lib.rs --error-format=json
--json=diagnostic-rendered-ansi,artifacts,future-incompat --crate-type lib
--emit=dep-info,metadata,link -C embed-bitcode=no -C debuginfo=2
-C metadata=3f9a1c -C extra-filename=-3f9a1c --out-dir /t/debug/deps
-C incremental=/t/debug/incremental -L dependency=/t/debug/deps
--extern clap=/t/debug/deps/libclap-9f.rlib --cfg feature="cli"
--check-cfg cfg(docsrs,test) --cap-lints allow
```

What that requires, minimally:

- **`--emit`**: `metadata` (an `.rmeta` for dependents), `dep-info` (the `.d`
  cargo fingerprints on), `link` (objects, then `cc`), and `obj`;
- **naming**: `lib{name}{extra}.rlib`, `lib{name}{extra}.rmeta`, the bare binary,
  and the `.d` beside them — with `-C extra-filename` applied, or cargo looks for a
  file nobody wrote;
- **`--extern name=path`**: decoded lazily, per touched image. `--extern
  proc_macro`, which cargo writes with no path at all for a `--crate-type
  proc-macro` build, names the one sysroot crate this build splices into the crate
  that declares it, so it names no file and is read as already present;
- **diagnostics**: `--error-format=json` with `code.code`, `level`, `spans` and
  `rendered`, because cargo classifies on the code and never on prose;
- **`--cfg` and `--check-cfg`**: `--cfg` feeds `cfg!` and `#[cfg]` evaluation;
  `--check-cfg` is accepted (we emit no unexpected-cfg lint);
- **`-C`**: `opt-level`, `debuginfo`, `codegen-units`, `debug-assertions`,
  `overflow-checks`, `panic`, `metadata`, `extra-filename`, `linker`,
  `link-arg`, `target-feature`/`target-cpu` (recorded, applied by LLVM), and
  `prefer-dynamic` — the one flag rustc takes with no value, which cargo writes
  that way for every `proc-macro` crate and which this build reads as a link
  preference it has nothing to apply: there is no dylib of the runtime to prefer,
  so the artifact is the static link, which is rustc's own fallback for the flag;
- **`-L`, `-l`**: dependency paths and native libraries, from build scripts;
- **`--print`**: `file-names` and `cfg`;
- **build scripts**: cargo compiles them with the same `RUSTC` and runs the
  binary, so a `bin` crate that links `std` has to work before any crate with a
  `build.rs` builds. `cc`'s own probing (`rustc --print cfg`) is covered by the
  same path.

One flag deserves its own paragraph, because it is where a compiler like this
usually blows the budget: **`-C incremental`**. Cargo passes it by default for dev
profiles, and rustc answers with a dep-graph and a query cache that stay resident
across the build. v1 **accepts the flag and ignores it**: correct, and a full
recompile per touch. It is never silently dropped — the driver records it in the
invocation, `bustc` warns once, and the budget table has no incremental row
because there is no incremental state. The cost of adding it later is the
dep-graph itself, which is judgement in the tens of megabytes and is not in this
budget.

What is *out* of scope, and refused rather than ignored: `-Z` (unstable flags), a
target other than the host, `--emit=llvm-ir|asm`, and `-C lto` other than `off`.
The last two are parsed and then refused with `BUSTY002` before any phase runs,
because a build that asked for an artifact and got none is worse than one that
stopped. `-L` and `-l` are recorded and handed to the linker driver, so a project
that already pins a native library keeps it.

`--emit=obj -o <path>` on a crate of more than one item is the fourth shape this
file used to get wrong, and it is answered rather than refused. The crate's objects
are per item — the residency rule of §10 — so the items still go to disk one at a
time, into a scratch directory, and a relocatable link (`cc -r`) merges them into
the path once the pass is over. rustc answers the same command by collapsing the
crate into a single codegen unit and warning that it reset `-C codegen-units`; the
artifact is the same one object holding every item. The merge is why a
concatenation was never an option: each item's module names its own string literals
`.str.0`, so joining the objects would resolve item B's relocations against item
A's literals, where a partial link keeps item-local symbols distinct by identity. A
crate of one object is copied and needs no linker, so `hello` writes byte-for-byte
what it wrote before; a host without one refuses the merged shape and names
`--emit=obj --out-dir`, which writes one object per item and needs none.

## 9. The link step

Objects, then the system `cc`. `bustc` produces one object per item, writes it
under `--out-dir`, and hands the set to the linker driver; for an `rlib` the
objects are archived beside this compiler's metadata. Native libraries from
`-L native=` and `-l` reach `cc` untouched. `-C linker=` is honoured and
`-C link-arg=` is passed through, so a project that already pins `CC` keeps it.

Linking `std` means the sysroot's objects and its unwinding runtime, so the link
line carries `-L` into the rustlib directory and the `panic_unwind` library;
`-C panic=abort` drops the latter. The link step holds nothing in our process: it
is a child, and its own RSS is not in the number.

## 10. The per-phase memory budget

Every figure is read out of a committed artifact by
`scripts/check_compiler_budget.py`, which re-renders this block and fails on a
single character of drift; the rows that are judgement say so where they print.

<!-- budget:compiler (rendered from the artifacts below by scripts/check_compiler_budget.py) -->

**What rustc holds at 1,000,000 lines, and what this design may hold instead.** The rustc column is `experiments/frontend-1m/map.json`'s own windows; the design column is the artifact named on each row.

| window | rustc at 1M (MB) | this design at 1M (MiB) | row's basis |
|---|---:|---:|---|
| lex + parse | 1.70 | 6.553 | measured, `experiments/syn-cost` (one file at a time) |
| expand (AST / tokens) | 1,424.20 | 6.553 | measured, the same run as the parse row: one file's tokens are the parse phase's peak, and expansion is the same unit |
| lower into the store | 355.50 | 67.756 | measured, `experiments/flat-store` arenas |
| resolve | 347.90 | 2.0 | judgement: module tree + def map, ≤ 2 MiB |
| type check | 659.40 | 120.795 | derived: the ingest stage + the impl index + one body |
| MIR + borrowck | 2,018.70 | 0.196 | measured, `experiments/mir-split` (one body) |
| monomorphisation | 994.40 | 6.907 | judgement at the measured 40.0 B per item rate |
| resident when codegen starts | 6,093.50 | 159.518 | derived: the stage peaks below |

| row the budget is written in | MiB at 1,000,000 lines | basis |
|---|---:|---|
| one file's parse, token buffer included | 6.553 | measured, `regex-automata-0.4.19`: the whole crate's stream peak, whose largest single file dominates it |
| the flat store, every arena reserved | 67.756 | measured: 71.05 MB of arenas, both artifacts agreeing |
| *of which* HIR, at 12 B per node | 39.14 MB | measured, `real-source.json` 1M row |
| *of which* bodies | 9.13 MB | measured, same |
| *of which* def index | 14.00 MB | measured, same |
| *of which* strings | 5.31 MB | measured, same |
| *of which* types | 3.41 MB | measured, same |
| *of which* file table | 0.07 MB | measured, same |
| the front half's non-store term | 13.094 | measured, `peak.json` at 1M |
| a dependency image's decoded index | 14.305 | judgement: the plan's index model; anchors are +7.1 MB and +8.5 MB per touched image |
| the coherence index (R1-R3, 104 B per impl) | 3.172 | judgement on 31,986 counted impls |
| one body: typeck state + MIR + borrow state | 0.196 | measured, `split.json`, largest of 201.1 kB |
| the codegen feed's per-item index, 40.0 B per item | 6.907 | measured, the prototype's own bundle index: 7,242,760 B over 181,069 items |
| the monomorphisation instance set | 6.907 | judgement at the same 40.0 B per item; no artifact prices an instance set, so ±2x and the ceiling is 13.814 MiB |
| the module tree and def map | 2.0 | judgement, and no measurement of one exists |
| one item's IR, one module, one fresh context | 32.012 | derived: composed fresh minus the front half's own peak |
| one module over an empty context | 24.629 | measured, `feed.json`: 52.62 against 28.00 |
| the CLI and driver | 4.0 | judgement: argv, one response file |

The store's own shapes, at 1,000,000 lines (arena bytes are decimal MB, the basis the flat store's counters use):

| arena | count | arena bytes (MB) | bytes per row | source |
|---|---:|---:|---:|---|
| HIR, the folded shape | 3,261,385 | 39.14 | 12.0 | measured, `real-source.json` |
| bodies | 104,526 | 9.13 | 87.3 | measured, same |
| strings | 76,559 | 5.31 | 69.3 | measured, same |
| types | 63,982 | 3.41 | 53.3 | measured, same |
| files | 8,570 | 0.07 | 8.0 | measured, same |
| HIR reserve slack at 1M | against a 10% ceiling | — | 0.00% | measured, same |

The codegen arms, at the 100k rung, one module against one item:

| arm | peak (MiB) | per 1,000 items (MiB) |
|---|---:|---:|
| feed, one reused context | 56.535 | 0.2092 |
| feed, a fresh context per item | 55.145 | 0.0330 |
| batch, one module | 162.156 | 6.0210 |

What the front end's own structures cost, `size_of` on `syn` 2.0.119:

| type | bytes |
|---|---:|
| `syn::File` | 72 |
| `syn::Item` | 352 |
| `syn::Expr` | 176 |
| `syn::Stmt` | 352 |
| `syn::Type` | 224 |
| `syn::Pat` | 184 |
| `syn::Attribute` | 256 |
| `syn::ItemFn` | 352 |
| `syn::Signature` | 288 |
| `syn::Block` | 40 |
| `proc_macro2::TokenStream` | 32 |
| `proc_macro2::TokenTree` | 32 |
| `syn::Lit` | 24 |
| `syn::Path` | 48 |

Declared, not read from an artifact in this repository — each row names its source, and
the checker holds it as a constant so a reader can see it is not a re-derivation:

| figure | value | source |
|---|---:|---|
| rustc's measured 1M peak (two reps) | 8,318.6-8,509.6 MB | `experiments/1m-baseline`, quoted by the plan |
| the front end's share of it | 6,093.50 MB | `frontend-1m` |
| `libcore.rmeta`, and what touching it costs | 63.2 MB / +8.5 MB | `reports/m1-metadata-split.md`, Busting Bro drive |
| serde_json's image, and what touching it costs | 1.42 MB / +7.1 MB | same |
| the sysroot's `.rmeta` in total | 105.8 MB | same |
| coherence's share of the type-check window | 42.0% | `docs/typeck-per-item.md` |
| the HIR row's pack, 20 B to 16 B | 22.71 MB saved at 1M | `reports/m7-c1.md`, Busting Bro drive |
| a resolved type vs an interned one | 3.11 kB / 54.5 B | `docs/typeck-per-item.md` |
| a decoded image, resident as a share of its file | 0.13x to 5.0x | `reports/m1-metadata-split.md`, Busting Bro drive |
| the file-id ceiling | 65,535 files | `experiments/flat-store` |

Stages, because phases compose rather than add:

| stage | MiB at 1,000,000 lines | what is resident |
|---|---:|---|
| ingest (parse, expand, lower, resolve) | 117.426 | the measured front half (fresh-context arm) + the module tree + the dependency index |
| type check and MIR | 120.795 | the ingest stage + the impl index + one body |
| codegen | 159.518 | the ingest stage + the impl index + one item's IR + one per-item index (the instance set) |
| **peak** | **159.518 MiB = 167.27 MB** | the codegen stage |

Against the two numbers that are not measurements of the design:

| against | value | reading |
|---|---:|---|
| the internal target, 150 MB | 143.051 MiB | over by 11.5% |
| the 10x bar, a tenth of rustc's measured 1M peak | 831.9-851.0 MiB | under by 5.22x |
| with both levers: no instance set, no decoded image after resolve | 138.305 MiB | under by 3.3% |
| what the design adds to the composed arm | 26.385 MiB | four rows: module tree, impl index, dependency index, instance set |
| the instance set at its ±2x ceiling | 166.425 MiB | over by 16.3% |
| the bar, with the instance set at its ±2x ceiling | 831.9-851.0 MiB | under by 5.00x |

Carried rows, read from the prototypes in this repository at the rung named:

| source | rung | row | value |
|---|---|---|---:|
| `pipeline.json` | 1M | composed, one reused context | 159.234 MiB |
| `pipeline.json` | 1M | composed, a fresh context per item | 133.133 MiB |
| `pipeline.json` | 1M | composed, every item's block held | 230.949 MiB |
| `pipeline.json` | 1M | what a fresh context saves | 26.101 MiB |
| `pipeline.json` | 1M | the front half's own peak, the arm the feed is subtracted from | 101.121 MiB |
| `feed.json` | 100k | feed slope, one context | 0.2092 MiB per 1,000 items |
| `feed.json` | 100k | feed slope, fresh context | 0.0330 MiB per 1,000 items |
| `feed.json` | 100k | batch slope | 6.0210 MiB per 1,000 items |
| `syn-cost.json` | 100k, 500k | holding a parsed crate | 1,413.8 B per source line |
| `syn-cost.json` | 1M | holding a parsed crate, carried | 1,413.84 MB |
| `syn-cost.json` | 500k | the worst single file's growth above the run's high-water mark | 0.383 MiB |
| `syn-cost.json` | 500k | the 500k tier's source | 12,720,336 bytes over 4,287 files |
| `syn-cost.json` | real crate | `regex-automata-0.4.19`: source bytes / largest file | 2,706,051 / 221,142 |

<!-- /budget:compiler -->

What the table says, in one paragraph: **the design's peak is the codegen stage,
159.518 MiB = 167.27 MB, which is 11.5% over the 150 MB internal target and 5.22x
under the 10x bar.** The overage is not the front end's: the composed prototype
is 133.133 MiB and everything the design adds on top of it — the module tree, the
impl index, a decoded dependency image and the instance set — is 26.385 MiB,
which is where the target goes. Two levers close it, and neither is measured as a
saving yet:

- **stream the item pass in store order** and drop the instance set (−6.907 MiB),
  at the cost of two passes over the store;
- **intern eagerly and drop the decoded images after resolve** (−14.305 MiB),
  which trades a re-decode per late item for resident pages;
- with both, **138.305 MiB, 3.3% under the target** — so the target closes with
  two levers this page prices by judgement, while the codegen stage alone misses
  it by 11.5%. The store's own HIR reservation is exact (slack 0.00%), and the
  megabytes that *are* reserved-but-unused at 1M sits in the smaller rows' interners
  (`strings`, `def_index`, `types`): the second lever this programme has priced
  and not spent.

Against the bar the design is comfortable: 5.22x under 831.9 MiB, and 5.00x under
it with the instance set at its ±2x ceiling.

One cost the rows above do not carry, and that a change to the floor should budget
for: **an item added to the spliced floor costs resident pages in every crate's
compile, whether or not that crate names it**, because the whole floor is parsed and
checked each time. A case-mapping type added for `char::to_uppercase` — one struct, a
`Display` impl and two inherent methods — moved `hello`'s own peak on the `memory`
lane, and the table inside it was not the cause: the same code with its table cut to
three entries, and again with the mapping deleted, measured the same figure. The
measurements are in the crew drive's `reports/BUST-343.md` (BUST-343,
`compiler/crates/busty-driver/src/pipeline.rs`).

### What a run is holding, not only what a structure is worth

The rows above price a structure from its own `Vec`s. A peak is not the sum of
them: the trees between phases, a phase's temporaries and the allocator's slack
are in the peak and are fields of nothing. `bustc --print=busty-memory` therefore
prints, for a run that was asked to be measured (`--print=busty-memory` itself, or
`BUSTY_PHASE_STAMPS`), five more rows beside `store`, `sources`, `diags` and
`bodies`:

| row | unit | what it is |
|---|---|---|
| `ast` | capacity bytes, a lower bound | the statement trees the parsed item list still holds — the tree `bodies` was lowered from, so a lowering that copies shows up here *and* in `bodies` |
| `tokens` | inline bytes, a lower bound | the token streams every parsed item keeps (`to_token_stream()`), which is the crate's source held a second time as token trees — dead from the end of expansion, and a duplicate of what `sources` holds |
| `resolution` | capacity bytes, a lower bound | the resolver's tables (`Footprint for Resolution`), read once registration has built them |
| `live_heap` | bytes | allocated and not yet returned, counted by this driver's global allocator |
| `peak_heap` | bytes | the high-water mark of `live_heap` over the whole compile |

The same run with `BUSTY_PHASE_STAMPS=<path>` writes a `heap` array beside its
`stamps`, one row per boundary — `live`, `peak` since the previous boundary, and
the `ast`/`tokens`/`resolution` capacity rows as they stood at that instant — so a peak can
be attributed to the region it happened in instead of to the end of the run. The
gap between `live` and the capacity rows is what no structure owns and is read as
a residual, never distributed across the rows.

`ast` is the row the residency rule is written against. A body's tree is built
once, but it is *held* from the moment lowering runs until the item that owns it is
checked; read beside `bodies`, this row says whether lowering moved each tree into
the body table or copied it and left the original in the parsed list. It is a row
with a non-zero value for a region of the compile that must not have one.

## 11. The crate layout

`compiler/` is its own workspace, beside the evidence: `experiments/` are
standalone prototypes with their own manifests, they are what every row above
cites, and moving them is out of scope.

| crate | owns | why it is separate |
|---|---|---|
| `busty-span` | `FileId`, `Span`, `SourceMap`, the `Footprint` trait | every phase reports bytes in one vocabulary; spans are 8 bytes and that is budgeted |
| `busty-diag` | levels, codes, the JSON emitter, rendered text | rustc's JSON shape is a contract cargo reads; one place to get it right |
| `busty-syntax` | the `Frontend` trait, `ItemTree`, `syn` behind a feature | the parse decision is swappable without a downstream change |
| `busty-store` | the six arenas, ids, truncation marks, byte counters | the budget lives here |
| `busty-meta` | rustc's `.rmeta` reader, this compiler's own format | the only version-locked crate in the tree |
| `busty-resolve` | module tree, def map, the registration pass | pass 1 of the three-pass order |
| `busty-typeck` | per-body inference, the coherence index, trait selection | the one crate-wide pass that is not the store |
| `busty-mir` | MIR construction, NLL borrow checking | per body, and dropped per body |
| `busty-mono` | the instance set, one item's instantiation | a 59-line seam over `busty-resolve`'s instantiation rows, not a monomorphiser (§5) |
| `busty-codegen` | the `Backend` trait, `ContextPool`, the native encoder that ships by default, and the LLVM backend behind `feature = "llvm"` | a build without LLVM still compiles the compiler, and a plain build does not need one |
| `busty-macro-host` | the proc-macro host binary | a separate process, by decision |
| `busty-driver` | the CLI, the phase order, the link; bin `bustc` | the only crate that knows the order |

**The default build links no LLVM and spawns no assembler.** `selected_backend()`
answers `Native` unless `BUSTY_BACKEND=llvm`, and the native backend compiles the
module text to machine code and an ELF64 object in-process
(`busty-codegen/src/native/`). That is what keeps `cargo test` green on a machine
with no LLVM development headers and no assembler for LLVM's IR.

`BUSTY_BACKEND=llvm` selects the LLVM backend without the feature: it writes the
module text and shells each module out to the system `llc` (or `clang -x ir`), so no
`llvm-sys` is linked and a machine with no assembler refuses at codegen with
`BUSTY001` rather than failing to build. That child is a fixed LLVM-initialisation
floor per invocation — the same for an empty module as for a full one — which batching
cannot remove, because codegen is sequential and one assembler is resident at a time
(BUST-134).

The `llvm` feature links LLVM instead and assembles each module in-process. It needs
LLVM's development headers to build and the matching `libLLVM` at run time, so it is
opt-in: `cargo build -p busty-driver --features llvm`. Against the pinned `llvm-sys`
the in-process path emits **byte-identical**
objects to the subprocess path (same target machine, same default CPU), so the feature
changes what the build costs, not what it produces.

A third shape sits behind the same feature, off unless asked for: `BUSTY_ASM_HELPER=1`
with `BUSTY_ASM` naming a `busty-asm` binary (built by
`cargo build -p busty-codegen --bin busty-asm --features llvm`) runs LLVM in a **separate**
long-lived helper process, fed one module at a time over a pipe. It keeps the in-process
wall win (one helper per build, no per-module spawn) while restoring the whole-build
`ru_maxrss` to a `max` of two processes rather than the `sum` that in-process makes — the
compiler's resident set and LLVM's context no longer add. The parent treats a helper that
exits between modules, a pipe closed mid-object, and a reply that outlives its deadline as
loud errors (restarting a dead helper once, never respawning per module), so a truncated
object is never linked into a program.

### The interfaces between phases

```rust
// busty-syntax: the parse boundary. One file in, items out; no crate-wide state.
pub trait Frontend {
    fn parse_file(&self, file: FileId, src: &str, diags: &mut Diags) -> Option<ParsedFile>;
}
pub trait Expand {
    fn expand_file(&mut self, items: &mut Vec<ItemTree>, diags: &mut Diags);
    fn expand_body(&mut self, body: &BodyTree, diags: &mut Diags) -> Option<BodyTree>;
    /// The item whose body is next: its `MacroScope` is where that body's calls
    /// resolve, since a body is expanded in its own pass.
    fn set_scope(&mut self, scope: Option<MacroScope>);
}

// busty-store: the only crate-wide structure, and the only one that grows.
impl Store {
    pub fn mark(&self) -> Mark;
    pub fn truncate(&mut self, mark: Mark);
    pub fn add_def(&mut self, row: DefRow) -> DefId;
    pub fn push_hir(&mut self, node: HirNode) -> HirId;   // 16 B, asserted
    pub fn add_body(&mut self, body: BodyData) -> BodyId;
    pub fn intern_ty(&mut self, ty: TyData) -> TyId;
}

// busty-resolve: pass 1 registers every signature and impl header.
pub fn register(store: &mut Store, files: &[ParsedFile], externs: &Externs, diags: &mut Diags)
    -> Resolution;

// busty-typeck: one crate-wide pass, then one body at a time.
pub fn build_coherence(store: &Store, res: &Resolution, diags: &mut Diags) -> CoherenceIndex;
pub fn check_body(store: &mut Store, res: &Resolution, coherence: &CoherenceIndex,
                  body: BodyId, diags: &mut Diags) -> Option<CheckedBody>;

// busty-mir: one body in, one body out, borrow-checked in place.
pub fn build(store: &Store, checked: &CheckedBody, body: BodyId, diags: &mut Diags) -> Option<MirBody>;
pub fn borrow_check(mir: &mut MirBody, diags: &mut Diags) -> bool;

// busty-mono: the index is crate-wide, the instantiation is not.
pub fn instantiate(mir: &MirBody, index: &mut InstanceIndex, span: Span) -> Vec<Instance>;

// busty-codegen: one item, one module, one context, one object — then dispose.
pub trait Backend {
    fn codegen_item(&mut self, item: CodegenItem<'_>) -> Result<Object, ()>;
    fn name(&self) -> &'static str;
}
```

Three properties of that set are the design, not style:

1. **No phase but `resolve`, `typeck` and `mono` is passed anything crate-wide.**
   Parse, expand and codegen see one file or one item and cannot accidentally
   accumulate.
2. **`Footprint` is on every crate-wide structure**, so the budget's rows can be
   asked of a running compiler (`bustc --print=busty-memory`) rather than only
   read out of a document.
3. **Every refusal is a `Diags` diagnostic with a code**, so the phase threads
   cannot express "not implemented" as a silent pass.

## 12. The first vertical slice

The shape this section was written for is a crate that links and exits with a code
the shell can read. That sketch is kept below because it is what the phase list
was argued against — and it is **not** what the workspace compiles: the build
refuses a header attribute that decides what the file means (`#![no_main]` here), an
`unsafe fn` and an `extern` function by name, so this exact program stops at the
first of them. What exists instead is the
second slice's exit criterion, `fn main() { println!("hello"); }`, which reaches
an executable without any sysroot metadata; the last paragraph of this section
says what that path covers.

```rust
#![no_std]
#![no_main]

#[no_mangle]
pub extern "C" fn main() -> i32 { 7 }
```

Built through the interface cargo uses —

```
bustc --crate-name hello --edition=2024 --crate-type bin \
       --emit=link -C extra-filename=-1 -o hello src/main.rs
./hello; echo $?   # 7
```

— that argv is the one the shipped slice runs, on the shipped slice's source
(`fn main() { println!("hello"); }`), and it exercises the front end, lowering, a
def and a body in the store, an object from one module in one context, and `cc`
linking it. The sketch above would exercise the same path plus MIR for a constant
return, and would deliberately touch **no sysroot metadata**, which is what keeps
it small: `#![no_std]` means the first slice does not need `busty-meta`'s reader to
work. It is not built; `#![no_std]` on its first line is accepted (this build's
prelude is present either way, so there is nothing to remove) and the program stops
at `#![no_main]` on the next line.

The second slice is the one that matters, and its exit criterion is
`println!("hello")` on stdout. As built, it reaches stdout without the rest of
that list: `println!` with one literal expands to a single call to the C library's
`puts`, so there is no `core::fmt`, no `Display`, no allocation and no sysroot
reader yet, and a literal that would need any of them — a format placeholder, a
second argument, a NUL byte, a brace — is refused by name rather than printed
short. Reaching the real formatting path is what would force
`busty-meta`'s reader, trait selection and a `std` link line, and that is the work
this document is a skeleton for.

The workspace as shipped runs all eleven phases on an **empty library** crate —
the link step runs with nothing to link, which is what an empty library is — and
the slice's program, `fn main() { println!("hello"); }`, runs the same phases
through the `RUSTC` contract to an executable that prints and exits. Everything
else the front end meets is a coded refusal naming what it met, so the honest
state is: the order is real, and the language surface behind it is small
(`compiler/slice`, gated in `./busty selftest`).

### The language core

The surface on top of that slice is the language's control and arithmetic core,
and it is checked rather than promised: parameters with their types, return
types, typed locals plus inference for the literal-inference cases rustc has,
integer and float arithmetic with the usual operators — every integer width,
`u128` and `i128` included, with their own literals and casts — comparison,
logical operators with their short-circuit order, ordinary calls including
recursion and mutual recursion, `if`/`else` as a statement and as a value,
`while`, `loop`, `break`, `continue`, early `return`, assignment to `mut`
bindings, and `println!` of integers and booleans.

On that core the data layer is the one almost every crate is written in:
**tuples**, as values and as types — construction, `.0` access, a multi-value
return read back through its fields, a field, an element, and the four builtin
traits a tuple of `Copy` types inherits, with the tuple's element list interned
once in the store so layout, projection and drop glue are the anonymous-struct
machinery rather than a second path (a tuple *pattern* is a shape of the pattern
framework below, and is refused until that framework grows a tuple arm);
**structs** in their
named-field, tuple and unit forms, with construction, field
access, field assignment, and use in a signature and a return type; **enums** with
unit and payload variants and `match` over a known set — literal patterns,
variant patterns with their bindings, `_`, and exhaustiveness checked against the
variants the enum declares, so a missing one is rustc's `E0004` and not a
fall-through. A reference scrutinee is matched through itself, which is what
`match self` inside an `&self` method needs; a bare name is a binding, and one
that names a variant of the type being matched is `E0170` rather than an arm
that swallows the rest, and a bare name that is a *unit struct* is that value: the
one value of its type, so it is the pattern for it. A unit pattern on a variant that carries fields is
`E0532` (or a pattern that disagrees with that shape) and a pattern with the wrong
field count is `E0023`; an enum's own name where a value is expected is `E0423`,
a struct variant written without braces is `E0533`, a pattern that binds a tuple
struct's name is `E0530`, and using a constructor as a value — a function item this
build has not built — is refused by name; **inherent `impl` blocks** with `self`, `&self` and `&mut self`
receivers, associated functions, method-call syntax, and the arity and type
checking a call gets; and **references to a declared type** (`&T`, `&mut T`) in a
signature, a receiver and a borrow expression, which is the far end of recursion
this build can carry: a type that contains itself with no indirection has no size
and is `E0072`. A reference *field* is accepted, and the lifetime rustc wants
written on it is erased rather than checked — the borrow checker is the feature
above this layer, and `&'a T` and `&T` are one type here. A slice *field* is the
same two words a `&str` field is: `{ptr, i64}`, 16 bytes, the length in the second
slot a place reads.

A **pattern** may also be a slice — `[]`, `[a, b]`, `[a, b, ..]` with the rest
trailing — which is one length test, a test the pattern's own type already answers
when it is an array's, and one index read per element. Its elements are bound by
value where rustc binds them through its default binding mode; the bytes a program
prints are the same for a scalar, a struct or enum element is refused by name, and
a `&str` element is accepted and binds `&str` where rustc binds `&&str`. A `let` binds such a pattern when it covers every value, and a refutable one
needs an `else` clause whose block diverges: a refutable one without a clause is
`E0005`, and a clause that completes is `E0308`. Which it is follows the length the
pattern's type carries — an array's, or the borrow expression `&a` over one, whose
place still has the array's type — so `let [x, y] = &a;` is irrefutable, as a
variant pattern over an enum with a single variant is; `let r = &a;` binds the slice
the borrow produced and loses the length with it. The clause sees only the scope
around the statement, so a name the pattern binds is `E0425` inside it, one name
bound twice in a single pattern is `E0416`, and a clause no pattern path can reach
is not analysed for constants, as rustc drops it with the arm it cannot take. A **format placeholder** may name
its argument instead of taking a slot — `println!("{key}")`, rustc's inline format
argument — which is a path resolved in the scope the macro call sits in, one
argument of the same formatter. A format string a `macro_rules!` transcriber wrote
is `E0425`, the code rustc gives it where its name is a caller's local, because
this build's renames are not syntax contexts: it will not resolve a caller's local
where rustc sees none. That refusal is broader than rustc's — a transcriber string
naming the macro's own binding or a definition-site item is refused too, as is a
call-site literal whose text matches one a transcriber wrote — while a literal a
call site passes in through a fragment works, because it keeps the call site's
context. Which side wrote a literal is decided by text over the literals the open
expansions wrote, which is why the collision refuses. Both shapes are named in
`conformance/README.md`.

**Generics and traits** are inside that list as of this layer: generic parameters
on items, impls *and methods* with bounds in the parameter list, `trait`
declarations, trait impls and dispatch by receiver with inherent methods first,
associated functions and constants, and `Self`. A method's own parameters take
the positions after its impl's — `impl Buffer { fn format<I: Integer>(…) }` is
`<Buffer, I>` — so they are settled from the arguments at each call (or named by a
turbofish), the bound is asked of what they settled to, and an associated constant
read through the parameter (`I::MAX_STR_LEN`) is the instantiation's. A generic
item is checked once per concrete argument
tuple (an instantiation is a def, see above). A bound is an obligation at every
place one can be written — a call site, an instantiation of a declaration that
carries it, an impl header — and is rustc's `E0277` at each. Coherence asks the
same question dispatch does: two impls of one trait overlap when their self types
unify in either direction and the reading impl's bounds can hold for the arguments
it took, so `impl<T: Show> Show for Wrap<T>` conflicts with `impl Show for Wrap<A>`
(`E0119`) and is legal beside `impl Show for Wrap<i64>`, which is then the impl a
`Wrap<i64>` receiver dispatches to. Two traits with one method name on one type is
`E0034`; a bare type name naming more than one impl is `E0283`; and an
instantiation chain that *repeats* a template is refused with `BUSTY005` after 16
repeats, while a long chain of distinct templates — ordinary code, and well-formed
in both compilers — is not a recursion and is not refused.

What is not carried, and is refused by name where the refusal is ours: a trait's
`where` clause whose predicate is more than a lifetime promise (`busty-resolve`,
`refusal(diags, ..., "a `where` clause")` under the trait arm), and a trait `impl`
for `[T; {N}]` (`BUSTY002`, which is the wall `quote` stops at — `runtime.rs:143`
in the distance run). Const generics is otherwise the partial row rather than an
absent one: a const parameter and a const argument written in a type are carried,
and `conformance/corpus/expr/const_generic_expr.rs` prints its four lines beside
rustc's. Everything else this page used to list here is carried and has a passing
corpus case: lifetimes are accepted and erased (`&'a T` and `&T` are one type,
below; `macros/lifetimes.rs`), `where` clauses on functions, structs and impls are
judged by `where_bounds` (`items/where_clause_struct.rs` and its siblings), a
generic `trait` carries its parameters (`Shape::Trait { params }`;
`items/generic_trait_assoc_projection.rs`), and a blanket `impl<T> Trait for T`
coexists with a concrete impl and dispatches to it (`items/blanket_dispatch.rs`).

A trait object is in scope, and it is one more object layout: `dyn Trait` is the
fat pointer a slice already is — a data word beside a second word — with this
backend's own table in the second slot rather than a length. The table's layout,
the slots it holds and what this build refuses instead of guessing are written
down in `compiler/corpus/README.md`; nothing outside this backend reads one, so it
is not rustc's vtable ABI and the two compilers' objects are not interchangeable.

A construct outside that list is a **coded refusal naming it** — `BUSTY002` for
something this compiler does not implement (a trait `impl` for `[T; N]`, a trait's
`where` clause over a real predicate, a type parameter's construct the layer has no
row for), and rustc's own code where the error is rustc's (a mismatch, a wrong arity, an
unknown name, a missing or unknown field, a field a type does not have, a method
a type does not have, a non-exhaustive match, a duplicate method, a write through
a `&` or to a frozen binding, a recursive type, a reference field without a
lifetime, a field a literal initialises twice, an assignment to an immutable
binding or to something that is not a place, a `break` outside a loop, an `if`
missing its `else`, an operator that does not apply, a literal that does not fit,
and `main`'s two shape errors). A function whose *return* type is a reference is
refused by name as well: returning a `&local` dangles, and rustc's borrow checker
is what refuses it, so this build refuses the shape rather than emit a pointer
with nothing checking how long it lives. Within one body, a whole-value use of a
struct or an enum **moves** it and a second use is `E0382`; the borrow checker
proper is still the stub §5 describes, so a partial move, an aliased `&mut` and a
reference outliving its referent inside one body are accepted where rustc refuses.
That gap is named, with the programs it accepts, in `compiler/corpus/README.md`
rather than left to be found.

The evidence is a differential corpus rather than an assertion:
`compiler/corpus` holds programs covering exactly that list, and
`compiler/crates/busty-driver/tests/corpus_diff.rs` builds every one of them
through `cargo` with `RUSTC` naming this compiler **and** with rustc, runs both
executables, and compares stdout and exit status; the same test compiles each
refusal and requires its code. That test runs in the `selftest` job, so a
regression is a red check and not a discovery.

The divergences from rustc this layer carries are named rather than left to be
found — four here, and the shapes the pattern and format layers refuse or read
differently in `conformance/README.md`: integer
arithmetic **wraps** where rustc's debug build panics on overflow (the driver
warns on every build that asks for overflow checks), division by zero traps
instead of panicking, `println!` formats integers and booleans only — a float
argument is refused by name rather than printed with a format that differs from
Rust's `Display` — an expression nested more than 256 levels deep and a block nested more than 12
are refused with `BUSTY002` instead of being walked, because every pass recurses
over the tree, what nested blocks cost this build grows superlinearly with depth,
and rustc builds trees this build's stack and its measured cost do not (the driver runs its work on a worker thread whose stack it
sizes for this recursion, which is the margin behind the expression bound, and a
a source nested deeper than `MAX_SOURCE_NESTING` is refused before the parser
recurses over it, as is a run of prefix operators longer than
`MAX_OPERATOR_RUN`, which is a recursion with no bracket in it). The corpus avoids the first
two, `p19_unreachable` pins the reachability rule the overflow and division lints
follow (a branch behind a guard that folds away, a statement after a `return`, and
the code after an `if`, which follows the branch that runs rather than the guard), and `refusals/deep_expression.rs` is the fourth. The constant
folder refuses what rustc's own lints refuse — literals, and immutable bindings
initialised with them, a negated minimum, `MIN / -1` and `MIN % -1` — and leaves a
`mut` binding or a parameter to run time, where this build wraps or traps. Those
three refusals are rustc's lints under rustc's names (`arithmetic_overflow`,
`overflowing_literals`, `unconditional_panic`), so `-A`/`-W`/`-D`/`-F` and
`--cap-lints` set their level the way rustc sets it: `-A arithmetic_overflow`
builds, `-W` warns and builds, and the default denies. A `--force-warn` level
survives both a later `-A` and the cap, as it does under rustc, and a name this
build does not emit is accepted and has nothing to apply to — rustc reports
`unknown lint` (`E0602`) for such a name where this build is silent, because cargo
passes `--force-warn=unused_crate_dependencies` with no dependency checking behind
it.

Reachability is read from the shape of the code, not from a type: `if` unifies its
arms, so `if a { return; } else { return; }` is `!` while its statement reads `()`.
The rule is the reachability rustc's own folding lints follow — an `if` leaves only
the branch its guard takes when that guard folds to a constant, and only both arms
when it does not; `while true` completes only through a reachable `break`, and
`loop` likewise, where a `break` inside a nested loop belongs to that loop and one
after a statement that cannot complete is unreachable. rustc's `unreachable_code`
lint reads the syntax instead and prints nothing for `while true { }`; this build
has no such diagnostic, so what it matches is the folding.
`p19_unreachable.rs` and `refusals/overflow_after_if.rs` pin two ends of it.

## 13. Risks, each with its earliest signal

| risk | why it is real | earliest signal |
|---|---|---|
| rustc's `.rmeta` format moves | the sysroot is not ours and the format is unstable | `busty-meta`'s version check failing on a toolchain bump — one crate, one constant |
| the proc-macro bridge ABI | it is unstable and we are not rustc | the first crate with a `derive` (blueline's clap and serde) |
| trait coverage against a real tree | 30 direct dependencies exercise corners a fixture does not | the first blueline item that fails to check; the instrument is items-checked over items-total |
| borrow-check weakness | a false accept is a miscompile, a false reject is a broken build | the design's rule is reject, so the signal is a rejected-but-valid crate in the conformance set |
| the codegen row with real IR | no prototype prices LLVM with real MIR | `bustc --print=busty-memory` on the first crate with a function in it |
| `std` linkage | objects, unwinding and the sysroot's `.rlib`s all have to agree | the first binary that does not use `#![no_std]` |
| incremental absence | dev builds recompile everything | `cargo build` time on the fixture, from the first crate that builds |

## 14. What this document does not establish

- **No speed claim**, in either direction. The host is busy and wall time is not a
  claimable measurement in this repository.
- **The budget is a composition of prototypes, not a measurement of the compiler.**
  The store, the front half, the feed and the parse cost are measured; the module
  tree, the metadata allowance and the coherence index are judgement; the peak is
  arithmetic on one measured composed arm plus one measured index rate.
- **The real IR's cost is unmeasured.** 32.012 MiB of feed is measured with a
  stand-in IR built from bundle rows. Real MIR may make LLVM's per-module floor
  larger, and the first crate with a function in it is where that shows.
- **The 150 MB internal target is missed by 11.5%** on the design's own peak, and
  the two levers that would narrow it are judged, not measured: with both the
  design reads 3.3% under. The bar that was actually decided — 10x, a tenth of
  rustc's measured 1M peak — is met with 5.22x of headroom.
- **No language-coverage claim.** Everything in §4 is a plan with a refusal for
  each gap, not evidence that blueline compiles.
