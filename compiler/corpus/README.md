# The language core's differential corpus

Two directories, one test:

- `src/bin/` — thirty programs this compiler must compile **and run like rustc**.
  One of them, `p28_modules`, is a directory: a crate root `main.rs` and the modules
  its `mod` declarations reach.
  `crates/busty-driver/tests/corpus_diff.rs` builds all of them twice through the
  interface a build system uses (`cargo build` with `RUSTC` naming `bustyc`, then
  `cargo build` with rustc), runs both executables, and compares stdout and exit
  status byte for byte.
- `refusals/` + `refusals.tsv` — one construct per file, one step above this
  layer or wrong in a way rustc has a code for. The same test compiles each with
  `bustyc` directly and requires exit 1, the code in the table, the phrase in the
  table, and no artifact.

Both halves run in the `selftest` job: `cargo test --manifest-path
compiler/Cargo.toml`. A construct that starts compiling when it should be refused
breaks the table; a construct that compiles to the wrong program breaks the
comparison. Neither is a discovery.

## What the programs cover

| program | the construct it pins |
|---|---|
| `p01_arithmetic` | `+ - * / %` on `i32`, `i64`, `u8`, `u16`, `u64`, unary `-` |
| `p02_float` | `f64`/`f32` arithmetic and comparison, observed through branches |
| `p03_comparison` | `== != < <= > >=` on integers, floats and bools |
| `p04_short_circuit` | `&&`/`\|\|` evaluate their right-hand side only when it decides the answer |
| `p05_params` | parameters of several types, calls between items, forward references |
| `p06_recursion` | self-recursion, a `u64` factorial, a loop-driven power |
| `p07_locals` | typed locals, inference from the expected type, inference from the other operand, shadowing, `mut` |
| `p08_if_else` | `if`/`else` as a statement and as a value, `else if` chains, nesting |
| `p09_while` | `while` with counters, nesting, `break`, `continue` |
| `p10_loop` | `loop` with `break`/`continue`, and a nested pair where only the inner loop breaks |
| `p11_early_return` | early `return` in the middle of a body and from inside a loop |
| `p12_mutual` | mutual recursion between two items |
| `p13_signed_division` | truncating division and remainder across the sign quadrants |
| `p14_narrow` | `i8`/`i16`/`u8`/`u16`/`u32`/`isize`/`usize` arithmetic and printing |
| `p15_blocks` | blocks as values, a block that shadows, tail expressions |
| `p16_workload` | all of it in one program |
| `p17_void` | functions returning `()`, called from a statement, an `if`, a `while` body and recursively |
| `p18_float_nan` | a `NaN` compared with `==`, `!=` and an ordering: `NaN != NaN` is true, which an ordered `fcmp one` got wrong |
| `p19_unreachable` | code that cannot run — behind a guard that folds away, and after a `return` — which carries an overflow and a zero divisor both compilers leave alone |
| `p20_structs` | named-field, tuple and unit structs; construction, field read and write, a struct as a parameter and as a return type |
| `p21_enums` | unit and payload variants, construction, `match` over a known set with bindings, `_`, integer literals and `bool` |
| `p22_methods` | inherent `impl`: `self`, `&self`, `&mut self`, an associated function, method-call syntax, a method returning the struct |
| `p23_nested` | a struct inside a struct, a method called on a field, a method returning a struct, `match` over a `bool` field |
| `p28_generics` | generic structs and a generic enum, a bounded function checked at its call site, a trait with two impls and dispatch through a `&self` receiver, a concrete impl on an instantiation, an associated function, an associated constant and `Self` |
| `p27_self_match` | `match self` in an `&self` method, a match on a receiver field and on a borrow of a local |
| `p26_match_copy` | a `match` over an unannotated integer, and a value matched twice when the arms bind only a scalar payload |
| `p25_enum_loop` | a `match` inside a `loop` whose `break` arm leaves the binding moved only on the path that exits |
| `p24_refs` | `&T`/`&mut T` in a signature, `&place` and `&mut place` borrows, a write through `&mut self` and through a `&mut` parameter |
| `p28_modules` | `mod name;` as a file and as `name/mod.rs`, a nested `mod`, `pub use` re-exporting a function through another file, `use crate::…` into a nested module, `pub(crate)` and a private item, and paths that cross every one of those boundaries |
| `p29_box_drop` | `Box::new` of a struct, a field read and a method borrowed through the box, a value moved out of it, and a `Drop` impl whose glue runs at the end of a scope, on an early `return` and at the end of a body |

## What the two compilers do *not* agree on, and why the corpus avoids it

The comparison is only honest if the divergences are named. These are real
differences between this compiler and rustc that the corpus does not exercise,
because they are runtime behaviour this layer deliberately does not implement:

- **Integer overflow.** rustc's debug build panics on an overflowing `+`, with a
  message on stderr and exit 101. This build's arithmetic wraps, exactly as
  rustc's release build does, and the driver says so in a warning on every build
  that asks for overflow checks (which cargo's dev profile does). The corpus
  keeps every expression inside its type's range. What *is* refused, because
  rustc refuses it at compile time, is an overflow or a zero divisor that this
  build's folder can see in code that can run: literals in one expression (`let
  x: i8 = 100 + 100;`, `10 / 0`), the same through immutable bindings
  initialised with them (`let a: i8 = 100; let b = a; a + b`, `let d = 0; 10 /
  d`), a negation of the minimum value, and the one quotient and remainder that
  do not fit (`i8::MIN / -1`, `i8::MIN % -1`). All are `BUSTY003`, and `p19` holds
  the other side of the rule: a branch behind a guard that folds away, and a
  statement after a `return`, are not analysed — rustc's lints follow
  reachability, and this build follows the same rule. What can run after an `if` is decided by the branch that runs, never by the guard alone: a constant-true guard whose `then` arm finishes leaves the code after it reachable (`refusals/overflow_after_if.rs` is that program), and a constant-false guard leaves it to the `else`. What the folder does not follow is a value a
  `mut` binding or a parameter carries: `let mut a: i8 = 100; a + 100` compiles
  here and wraps, which is rustc's release behaviour as well, and a divisor this
  build cannot fold traps at run time instead of panicking. The three are also
  lints under rustc's names, so `-A arithmetic_overflow` (or
  `-A overflowing_literals`, `-A unconditional_panic`) builds and `-W` warns.
- **Depth.** An expression nested more than 256 levels deep is refused (`BUSTY002`,
  `refusals/deep_expression.rs`, `refusals/deep_parens.rs`), a block nested more
  than 12 levels deep is refused the same way (`refusals/deep_blocks.rs`), a source
  nested deeper than `MAX_SOURCE_NESTING` is refused before the parser recurses
  over it (`refusals/deep_source_nesting.rs`), and a run of prefix operators longer
  than `MAX_OPERATOR_RUN` is refused before the parser builds it
  (`refusals/deep_unary_run.rs`) — a recursion without brackets, `- - - … 1`, which
  the bracket count cannot see.
  Every pass recurses over these trees: a long chain or 700 nested parentheses
  overflowed the stack and aborted the driver with no diagnostic before the
  expression budget existed, and what nested blocks cost this build grows
  superlinearly with depth — the same fourteen levels were measured at 0.4 s and at
  3 s on this box depending on what else it was running, which is why the bound is
  a count and not a time. rustc builds a 900-term chain and three hundred nested
  blocks, so both bounds are real divergences, named here rather than discovered by
  a user; the driver also runs its work on a worker thread whose stack it sizes for
  the recursion, which is the margin behind the expression budget.
- **Division by zero.** rustc panics with exit 101; this build emits a plain
  `sdiv`/`udiv`, so the CPU traps (SIGFPE) instead of unwinding. No program here
  divides by zero.
- **Float printing.** `println!` formats integers and `bool`s; a float argument
  is refused by name (`BUSTY002`) rather than printed with a format that differs
  from Rust's `Display`. The float programs therefore read their values through
  comparisons.
- **Panics and unwinding.** There is no panic runtime in this build, so
  `panic!`, array indexing and `unwrap` do not exist here at all — they are
  refusals, not runtime divergences. Nothing can unwind, so **drop glue never runs
  on a panic**: rustc would run it while unwinding and this build has no unwinding
  path to run it on. There is no case here whose observable behaviour depends on
  it, because a program that panics is not a program this front end accepts.
- **Boxes and drop glue.** `Box<T>` is one `malloc`-sized allocation holding the
  value, freed with libc's `free`; `Box::new`, `*b`, `&*b` and `&mut *b` of a
  struct or enum pointee, `*b = v`,
  field reads and writes through the box, a value moved out of it, and a method
  borrowed through it are all lowered — including a field read off a `Box` that is
  not a local place (`Box::new(P { x: 5 }).x`). Drop glue runs for a body's locals and
  parameters, for a value in statement position (`Box::new(x);`), and for the
  value an assignment overwrites; fields of a struct and the live variant of an
  enum are released after the type's own `Drop::drop`, exactly in rustc's order.
  What is narrower than rustc, and why the corpus keeps to these shapes:
  - **Moves are tracked by a drop flag per binding.** Every binding whose type has
    glue carries a runtime `bool` — true while it holds a value, cleared where the
    value moves out and set again where one is stored — and every drop, at a scope
    end or before an assignment, is guarded by it. A value moved on one branch and
    kept on the other is released exactly once on each path, which is what rustc
    does. A value moved out of a *field* is still the field-move refusal above: a
    field carries no flag.
  - **A temporary's base is released where it is read, not at the end of the
    statement.** `H { k: 5, m: N { .. } }.k` copies the field out and then drops the
    rest of the base, once, before the rest of the statement runs; rustc keeps it
    alive to the end of the statement (`println!("{}", H { .. }.k)` prints the
    value and *then* the destructor there, and here the destructor comes first).
    Holding a temporary to a point later on only some paths needs a drop flag per
    temporary in every block that reaches it, which this MIR does not carry. A
    temporary that lives only as an intermediate (`Box::new(x)` passed straight
    into a call that keeps it) is the callee's to free, and a temporary that is the
    receiver of a method call is released by the call: a receiver that was not a
    place (`N { .. }.get()`, `Box::new(N { .. }).get()`) is dropped where the call
    happens — once, and including the allocation behind a `Box` receiver — which is
    earlier in the statement than rustc's. Neither this nor the base position above
    is pinned by a corpus case: a case has to match rustc's bytes, and a divergent
    order cannot. The divergence is this paragraph, and the shape is checked by
    hand against rustc.
  - **`Box<T>` of a generic parameter is refused** (`BUSTY002`): monomorphisation
    would have to substitute inside a pointee row, which this build does not do
    yet. A **zero-sized pointee** is refused the same way, whether it is written
    (`Box<Marker>`, `Box<()>`) or inferred (`Box::new(Marker)`): a value with no
    bytes has no allocation to point at.
  - **A generic `Drop` impl is refused** (`BUSTY002`): glue is one body per type,
    and a generic impl's would have to be substituted per instantiation.
  - **Reading a field that owns something out of a struct or a temporary is
    refused** (`BUSTY002`, `Holder { b: Box<i64> }` then `let out = h.b;`, and the
    same read off a temporary, `Holder { b: Box::new(1) }.b`). rustc moves the
    field and leaves the parent partially moved — its own E0509 when the parent
    implements `Drop`; this build copies a field out of a place and carries no
    per-field move state, so the parent's glue would release the same allocation
    twice. One rule covers both bases. A `Copy` field, and a field of a struct that
    owns nothing, still copy as they always have.
  - **A dereference of a value that is not a place is refused** (`BUSTY002`,
    `*make_box()`). rustc materialises the temporary and reads through it; here the
    place walk would produce its E0070, the code for a *write* to something that is
    not a place, and an `E####` on a valid program reads as an error rather than as
    busty declining the surface. A box held in a local, a parameter, or a `Box`
    that is itself a temporary base (`mkb().x`, `Box::new(P { .. }).x`) is read
    through as before.
  - **A method with a `&self`/`&mut self` receiver may return a reference.** Its
    elided return borrow is the receiver's, which is what makes
    `fn deref(&self) -> &Target` lowerable at all; every *other* reference return
    (a free function, or a method that takes `self` by value) is still refused by
    name, because this build checks no lifetimes.
  - **`Deref` is spelled `impl std::ops::Deref for …`.** It is not in the
    prelude, so a bare `impl Deref` is rustc's E0405 here too, and this build's
    import rules refuse `use std::ops::Deref;` — the qualified path in the `impl`
    header is the spelling that both compilers accept.
  - **A user `Deref`/`DerefMut` impl is reached by method calls, one level deep.**
    `w.method()` on a wrapper whose `Target` has `method` runs the wrapper's own
    `deref` first. What rustc reaches through the same impl and this build does
    not is refused by name rather than reported as a diagnostic on a program
    rustc accepts: field access through a user `Deref` (`w.field`, which rustc
    autoderefs), a *place* use of `*w` (`&*w`, `&mut *w`) — which the write
    `*w = v` shares — and a method more than one wrapper deep. A name that
    exists on no level keeps its `E0609`/`E0599`. `Box`'s own dereference is the language's and is
    not a `Deref` impl.
  - **A box held in a struct field is reached, not moved out of.** Read and copy
    (`h.b.v`, `*h.b` where the pointee is `Copy`) lower; moving the pointee out
    (`let x = *h.b;`) is refused by name with `BUSTY002`, because it is the same
    partial move the field read refuses — the parent would free the box and drop the
    pointee again.
  - **A *write* whose place mixes stars and fields is refused** (`*h.b = v`). A
    place here is written as leading stars and then fields, so rustc's `*(h.b)` and
    its `(*h).b` are one tree and there is nowhere to keep them apart; the write
    declines rather than landing in whichever program the walk happens to reach.
    The parenthesised spelling is refused earlier, by the parser, which does not
    accept a parenthesised base as a place at all. Whole-place writes through a box
    (`*b = v`) and field writes through a plain struct (`h.b = v`) are unaffected.
  - **A value read through a reference is refused when it would move.** `let x = *r;`
    and `match *r { .. }` want the value behind the reference; rustc gives E0507 for
    the first and matches in place for the second, and this build has no lowering for
    either — a reference owns no storage to release, so both decline by name. The
    place forms do lower: `&*r`, `*r = v`, a field read or write through `r`, and
    `match r { .. }`.
  - **A by-value receiver through a box is refused** by name: moving the value on
    the heap into a `self` parameter is a dereference-and-move this build has no
    lowering for, and `Box`'s `Deref` cannot be called explicitly to fake one.
- **Optimisation and codegen shape.** Every item is one module assembled by a
  system `llc`, so `-C opt-level` reaches LLVM and nothing above it. Programs
  whose result depends on optimiser behaviour (uninitialised reads, pointer
  provenance) cannot arise: this language has no pointers beyond a `&T` to a
  declared type.
- **Moves and the borrow checker.** A whole-value use of a struct or an enum moves
  it, and a second use is rustc's `E0382` (`refusals/use_after_move.rs`): including
  a borrowed method receiver (`p.get()` after `p` moved), a write into a moved
  value, and a value moved again on the next turn of a loop, which rustc reports as
  a move "in a previous iteration". A reassignment puts a value back, a move in a
  branch that cannot complete does not reach the join, a move in both arms of
  one `if` is not a second use, a `break` carries its moves out of the loop it
  exits (`loop { let x = a; break; } println!("{}", a.n);` is `E0382`), and a
  `match` moves its scrutinee only when an arm binds a value that moves — binding
  a scalar payload copies, so `match s { Step::More(n) => .. }` with `n: i64`
  leaves `s` usable and the state-check idiom `loop { match s { Step::Done =>
  break, _ => {} } }` compiles (`p25_enum_loop`). A reference scrutinee is
  matched through one dereference (`match self` in an `&self` method,
  `refusals/move_out_of_ref.rs` for the receiver that cannot), a non-scalar
  payload read through one is refused by name (`refusals/pattern_moves_payload.rs`),
  and a scalar bound out of a reference is a copy here where rustc binds a `&` to
  it — `p27_self_match` prints the same either way. What is *not* checked is the rest of rustc's borrow
  checker: a field read does not move the field, so `let a = p.inner;` leaves `p`
  usable; a `&mut` that aliases another live reference is accepted; a move while a
  borrow is live (`let r = &p; let q = p;`, rustc's `E0505`) is accepted; and a
  reference that outlives its referent inside one body — `let r = { let q = p; &q };`
  — is accepted. Those are programs rustc rejects and this build compiles, so the
  corpus keeps to shapes both accept, and a value is never read twice in one body.
  One refusal runs the other way: `make().n = 2;`
  (`refusals/assign_temporary_field.rs`) writes to a temporary's field, which rustc
  compiles and this build has no place for, so it is refused by name.
- **Recursion by value.** A type that contains itself with no indirection is
  rustc's `E0072` here too (`refusals/recursive_type.rs`), and a reference field
  needs a lifetime parameter, which this build refuses as `E0106`
  (`refusals/ref_field.rs`). So the recursive shapes here are a recursive
  *function* over values, not a recursive *type*: a list or a tree needs `Box` or a
  lifetime-annotated `&`, and both sit above this layer.

- **Modules and paths, what is not resolved.** `mod name;` finds `name.rs` or
  `name/mod.rs` beside the file that declares it (the crate root's own directory,
  any module file's stem directory), and `use`, `crate::`, `super::` and `self::`
  resolve across files with `pub`, `pub(crate)`, `pub(super)` and private items
  enforced wherever an item is *named* — a path, a field access, a struct literal,
  a method call or a re-export. Where a private type has to be *named* the two
  compilers agree (`E0603` for the enum, `E0616` for the field). Where it is reached
  by *inference* they do not, and that is a named divergence: for
  `mod a { enum E { V } pub fn mk() -> E { E::V } }` and `let e = a::mk();` rustc
  1.96.1 warns `private_interfaces` at the declaration and then *refuses* the use
  with an uncoded `type `E` is private`, while this build compiles the program. The
  warning alone is not conformance (this build has no lints), and the refusal cannot
  be a corpus row because rustc gives it no code for a row to compare. The *order* of two errors can differ as well: a private field that a
  literal initialises and a later statement reads is `E0451` first here and
  `E0616` first in rustc, so the corpus pins the pure-initialising shape
  (`crate/private_field_init`) where rustc's first code is `E0451`, and a program
  that does both is refused by both compilers under one code or the other.
  What is *not* implemented, each refused by name
  under `BUSTY002` rather than resolved wrongly: a glob import (`use path::*`),
  importing an enum variant (`use E::V`), a name imported from another crate
  (`use std::fmt;` — this build reads no crate's metadata), `pub(in path)`,
  `#[path]`/`#[cfg]` on a `mod` — any attribute on a `mod` or on a `use`, and any
  non-doc inner attribute of a crate root — an inner attribute in a module file, and
  a macro path that starts with `::` (`::println!("x")`, which rustc answers with
  `E0433` because it names an external crate). An import from another crate is
  refused by name when it is written `use std::fmt;`; written as a global path
  (`use ::std::fmt;`) it is an unresolved import, `E0432`, because the global path
  names a crate this build does not read. A path
  *through* a crate — in expression position (`std::process::exit(0)`) or in a type
  (`fn f(x: std::string::String)`) — is a different case: it fails as an unresolved
  path with rustc's `E0433`, where rustc resolves the sysroot crate. That is a
  divergence the corpus avoids by keeping to this crate's own items, and it is the
  shape the metadata reader closes. A `mod` nested more than 64 levels deep is
  refused under `BUSTY002` where rustc builds it: the crate root is level 0, every
  file a `mod` loads adds a level, and every inline `mod` adds one too. It is a depth
  and not a count: seventy modules beside the root build, a chain of 65 files builds
  and a 66th file in the chain is refused, and a chain wrapped in one inline `mod`
  per file builds at 33 files and is refused at 34.
  `crates/busty-driver/tests/module_depth.rs` builds each of those four facts, so the
  bound cannot move silently.
## Adding a case

Add a `pNN_name.rs` with a `fn main`, its `[[bin]]` entry in `Cargo.toml`, and —
if it prints — nothing else: the test finds it by name. A crate with modules adds a
directory `pNN_name/` whose root is `main.rs` (the `[[bin]]` path points at it) and
whose other `.rs` files are the modules it declares; a module file beside
`src/bin/pNN_name/main.rs` is `src/bin/pNN_name/<module>.rs`, and one declared by
that module is `src/bin/pNN_name/<module>/<child>.rs`. A refusal case needs a file
in `refusals/` **and** a row in `refusals.tsv`, because a refusal nothing asserts is
a claim nothing holds.
