# The language core's differential corpus

Two directories, one test:

- `src/bin/` — thirty-one programs this compiler must compile **and run like rustc**.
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
| `p29_arrays` | `[T; N]` with its length, the literal and the repeat form, an index read and an index write, an array as a parameter and as a return type, an array of structs, `&arr` read as a slice |
| `p30_slices` | `&[T]` and `&mut [T]` parameters, `&arr`/`&mut arr` coercing to a slice, `a.len()`, subslices `..b`, `a..`, `a..b`, `a..=b` and `..`, `for` over a range and over a slice with `break` and `continue` |
| `p31_index_panic` | an index past the end at run time: rustc's panic words on stderr and exit 101 |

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
- **Panics and unwinding.** There is no unwinding runtime: `panic!` and `unwrap`
  do not exist here at all and are refusals. Indexing does exist, and it checks
  its bounds — but the failure path is a call to a small helper the module emits,
  which writes rustc's message to stderr and exits 101 rather than unwinding. The
  message carries no `at src/main.rs:2:13` line: MIR here has no spans, and
  inventing one would be worse than leaving it out. `p31_index_panic` compares
  what the corpus can compare — stdout and the exit status.
- **A constant index past the end.** rustc refuses `let a = [1, 2, 3]; a[5]` at
  compile time, through the deny-by-default `unconditional_panic` lint — an error
  with no code, which neither corpus format can express. This build instead emits
  the run-time check for every index, constant or not, so that program builds and
  panics when it runs. The same holds for a constant subslice end. It is one
  program where a build that rustc refuses succeeds here, and it is named here
  rather than left to be discovered.
- **Arrays and slices: what is a type and what is not.** `[T; N]` and `&[T]` /
  `&mut [T]` are types; a borrow of an array (`&arr`) *is* a `&[T]` here, so
  `&[T; N]` is not a type of its own — a `let` annotation or a parameter of that
  shape is refused (`BUSTY002`) where rustc accepts it, and nothing observable
  differs for a program that only reads through the slice. An array's element is
  a number, a `bool`, a struct or an enum; an array of arrays (`[[T; N]; M]`,
  `refusals/array_of_array.rs`), an array of references and an array of a generic
  parameter are refused by name, because `Ty` carries an element without
  indirection. An array's length must be an integer literal: `[T; LEN]` naming a
  constant is refused rather than folded. A `for` loop's binding is a **copy** of
  each element, where rustc binds `&T` for a borrowed sequence and `T` for an
  array by value. A program that reads the element prints the same either way
  (`total + x`, `println!("{}", x)` are implemented for both), but `*x` and
  `x as &T` shapes do not type here, `for x in arr` over an array by value is
  refused (`refusals/for_over_array_value.rs`), and so is a `for` over a
  `&mut [T]` (`refusals/for_over_mut_slice.rs`), whose writes a copy would drop.
  A subslice has to be borrowed — `a[1..3]` alone is refused
  (`refusals/slice_not_borrowed.rs`) because nothing here holds an unsized place.
  `&str` indexing is not implemented: this build has no `str` type at all.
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

- **Generic items, traits and instantiations.** A generic item is a template and is
  checked once per concrete argument tuple (`p28_generics`), each instantiation its
  own def and symbol. A bound is an obligation everywhere one can be written: at a
  call site (`E0277`), at an instantiation of a declaration that carries it
  (`conformance/corpus/errors/declared_bound.rs`), and on an impl header
  (`refusals/impl_header_bound.rs`), which is where rustc reports `T: Show` for an
  `impl<T>` of a type that requires it.
- **Coherence and dispatch on generic impls.** Two impls of one trait overlap when
  their self types unify in either direction *and* the reading impl's own bounds
  can hold for what they took: `impl<T: Show> Show for Wrap<T>` beside
  `impl Show for Wrap<A>` is `E0119` (`refusals/blanket_overlap.rs`) while the same
  blanket beside `impl Show for Wrap<i64>` is legal in both compilers and
  dispatches to the concrete impl, because no `i64: Show` exists or can appear in
  this crate. Two traits with one method name on one type is `E0034`
  (`refusals/two_traits_one_method.rs`), and a bare type name that names more than one
  impl is `E0283` when the written arguments cannot tell them apart
  (`refusals/ambiguous_bare_type.rs`). An instantiation chain that repeats one
  template is `BUSTY005` (`refusals/instantiation_limit.rs`); a *long* chain of
  distinct templates is ordinary code and is not refused, which is the difference
  between a repeat count and a depth count — up to a ceiling of 512 distinct
  templates in one chain, which no hand-written program reaches and which is
  refused under its own message rather than as a repeat. A bare type name that
  names two impls is resolved by the written arguments when the item belongs to a
  *trait* impl (`S::join(S { v: 1 }, …)`), which is rustc's rule, and is `E0034`
  when it does not (`conformance/corpus/errors/inherent_assoc_ambiguous.rs`); the same name on two
  impls' associated constants is `E0283` (`conformance/corpus/errors/const_two_impls.rs`).
- **One diagnostic a reviewer can name as a divergence**: a method call whose
  receiver type is still open where the impl it dispatches to declares a bound
  reports `E0277` at the call rather than the `E0599` rustc reports for the same
  program (both refuse it; only the code differs). The same split makes a call
  whose arguments fit no impl report `E0034` where rustc reports `E0308`.
- **What is *not* checked is a template as a template.** This build checks a body
  once per instantiation rather than once generically, so a program is accepted
  here wherever the tuples it actually asks for type-check even though the template
  taken generically does not. The shapes that follow, each verified against rustc:
  a body with a type error that nothing calls; a method not found on a component
  whose bound appears at every instantiation the program does reach (`E0599` in
  rustc); a move out of `&self` (`E0507`); a field of type `T` written with an
  `i64` (`E0308`); and a bounded call that only an unreached tuple makes wrong.
  Refusing these needs the generic check this design does not have, and the two
  named diagnostic-code divergences beside it are the same trade seen from the
  other side. The same hole covers an
  associated constant read through a turbofish path (`Pair::<i64>::N`), which this
  build refuses by name (`BUSTY002`) rather than resolving. Lifetimes and const
  generics are refused by name; a `where` clause is refused by name; a generic
  method with parameters of its own (`fn map<U>`) is refused by name. A reference
  to a type parameter (`&T`) is supported in a *parameter* position — it is
  resolved at the instantiation — but not as a return type, which is refused by
  name like any other function returning a reference (`refusals/ref_return.rs`),
  and a reference to a *primitive* is refused (`refusals/reference_type.rs`): there
  is no `*r` dereference in this build, so nothing a `&i64` allows could be
  written.
- **No prelude.** Only the traits a crate declares exist, and only the types it
  declares: `Box`, `Vec`, `Option`, `String` and `Drop` resolve to nothing, so a
  program naming one is refused (`E0425` for the type, `E0405` for the trait) where
  rustc's prelude would have supplied it. A tree therefore still needs an
  indirection this layer does not have. **This divergence has no case in either
  rig**: a `refuse` case may only carry `BUSTY002`, an `error` case must match a
  code rustc emits, and rustc accepts these programs — so it is named here and
  asserted nowhere, which is the debt this line is.
- **Trait objects.** `dyn Trait` is refused by name (`BUSTY002`): it needs a vtable
  and a data pointer, a new object layout no other pass in this build agrees with.
  Dispatch here is static — one instantiation per concrete type.

## Adding a case

Add a `pNN_name.rs` with a `fn main`, its `[[bin]]` entry in `Cargo.toml`, and —
if it prints — nothing else: the test finds it by name. A refusal case needs a
file in `refusals/` **and** a row in `refusals.tsv`, because a refusal nothing
asserts is a claim nothing holds.
