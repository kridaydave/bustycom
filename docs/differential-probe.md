# The differential probe

The conformance gate measures the corpus, not the language: `failed` counts rows the
corpus names, so a wrong answer on a shape nobody wrote a row for is a **missing**
row, not a failing one. Two of 16 Dec's worst defects lived through
`ok: true, failed: 0` — `"abc".chars().collect::<String>()` building a `Vec<char>`
(#1151), and `impl Num for S` accepted for a non-`Copy` `S` (#1140). Every wrong
answer found that day was found the same way: somebody wrote five lines, compiled
them with both compilers, and diffed. `scripts/differential.py` is that loop,
standing, over a directory of ordinary programs.

```
./scripts/differential.py --text
./scripts/differential.py --selfcheck --text          # prove it can still fail
./scripts/differential.py --filter string --text      # one family only
./scripts/differential.py --valgrind none --text      # a host without valgrind
./scripts/differential.py --bustc compiler/target/release/bustc --keep ~/.capy/work/tmp/probe-run
```

Exit 0 when every program agreed, 3 when at least one diverged, 2 on bad input. A
divergence is something to look at, not a verdict on the compiler — see
[§5](#5-this-is-not-a-gate).

## 1. What one run does

For each program in `compiler/probe/` (a `.rs` file, or a directory with `main.rs`):

1. Copy it into a scratch tree, one copy per arm.
2. `bustc prog.rs -o prog` and `rustc -C overflow-checks=off prog.rs -o prog`.
3. Run both binaries and compare the four things in [§2](#2-the-four-comparison-rules).
4. Report only what differs, plus the binary each arm was.

A run of the 16 seed programs on master `378d960` (`bustc` release md5
`b99ca7166efdbb02869da77cec3ba074`, `--print busty-backend` = `native`, its mtime newer than
every `.rs` under `compiler/crates` and `compiler/slice`):

```
17 programs, 15 ran under both, 2 diverged (2 build)
borrow_pattern           build   bustc did not compile a program rustc compiles
    bustc {"refused": "error[E0614]: type `i32` cannot be dereferenced", "status": {"exit": 1}}
    rustc {"compiled": true}
filter_reference_param   build   bustc did not compile a program rustc compiles
    bustc {"refused": "error[E0614]: type `char` cannot be dereferenced", "status": {"exit": 1}}
    rustc {"compiled": true}
```

## 2. The four comparison rules

Each one is here because a defect of exactly that shape shipped.

| rule | what is compared | the defect it exists for |
| --- | --- | --- |
| **stdout** | the exact bytes each program prints | `"abc".chars().collect::<String>()` printing `['a','b','c']` where rustc prints `abc` (#1151) — a plausible-looking wrong answer |
| **exit** | the status, or the signal that ended the program | a program that prints the right first line and then segfaults is a defect; #1134's `trim`, #1146's assignment and #1138's double free were all that shape |
| **stderr** | the first *non-blank* line of the run's own stderr, with the panic frame's thread id masked | a panic on the way out. The first line is skipped over blanks because a Rust panic writes `\nthread 'main' (<tid>) panicked at …`: the literally first line of a program that printed correct output and then aborted is the empty string, which agrees with a clean run. The id is the process's, so no two runs print the same bytes and the mask is what lets a frame's place be compared |
| **memory** | `definitely lost` blocks and valgrind's `ERROR SUMMARY`, per arm | #1138's double free printed correct text before aborting. Text alone called it a pass |

The memory rule compares the two arms' *lost blocks* and *error counts*, never their
total allocation counts: rustc's own std keeps two blocks reachable at exit for its
stdout buffer (`in use at exit: 548 bytes in 2 blocks`, all `still reachable`), so a
cross-arm alloc count reports the runtime's bookkeeping on every program and says
nothing about the program. A program that leaks on purpose leaks the same way under
both compilers, compares equal, and stays out of the report.

### The arm command lines

`bustc prog.rs -o prog`, never a bare compile plus a hand `cc` link: the object has no
`main`, and a hand link reports `undefined reference` that reads as a codegen bug.

`rustc -C overflow-checks=off prog.rs -o prog` is the one place the arms are not
identical. This build documents that it wraps on overflow and says so at every compile
(`warning: overflow checks are accepted and not emitted`), so with justice's default
`rustc` panics where `bustc` wraps — a known, documented gap that would otherwise wear
a divergence's shape on every overflowing program and hide the unknown ones.

### Never compile beside the corpus

`bustc` used to write `busty_out.objN/` beside its input, and a build that leaves
anything in a corpus directory is what the assertion below exists for: that directory
is gitignored, so nothing in the working tree shows it, and the next `conformance.py
--gate` failed the whole run with `cannot be read as UTF-8 source`. A per-item object
now goes into a private directory under the temp directory, removed when the build
ends, so nothing is written beside the input at all. Every program is still compiled
from a copy, and the run still asserts afterwards that the corpus directory gained no
`busty_out.obj*` or `.o` — if it did, the run refuses (exit 2) instead of reporting.

## 3. The self-check: prove the rules still fire

A harness that reports nothing is indistinguishable from one that looks at nothing.
`--selfcheck` runs six arms — one compiler against itself, and five copies of the
reference compiler with one defect injected each — and requires each rule to fire with
the right kind and the null arm to report nothing:

```
$ ./scripts/differential.py --selfcheck --text
self-check: every rule fired
  null     -> nothing
  build    -> build
  stdout   -> stdout
  exit     -> exit
  stderr   -> exit, stderr
  memory   -> memory
```

The injected defects are a program rustc refuses, one that prints a different byte,
one that exits non-zero, one that panics after printing, and one that leaks a block.
A failure in any arm exits 2 and says which: the instrument is broken, and its clean
run does not mean anything until it is fixed.

## 4. The corpus: root seeds and groups

Eighty-nine small programs in `compiler/probe/`, one file each, each one a shape
somebody writes. Adding a case is adding a file; there is nothing to register and no
count to edit. [§8](#8-adding-a-program-and-adding-a-group) has the rules and
[§9](#9-the-sweep-of-16-dec-77-programs-what-they-found) what the first sweep found.

The twenty-four at the root were written one at a time when something needed proving. The
rest live one directory per area a user is in when they hit the shape, and a program in
a group is named `<group>/<file>` in every report row:

| group | programs | the surface it sweeps |
| --- | --- | --- |
| `collections/` | 8 | `Vec`, `String`, `BTreeMap`, `HashMap`, `collect` targets, `retain`, `drain`, `get_mut`, a `Vec<String>`, a `&[u8]` slice literal, a byte `Cow` |
| `iteration/` | 11 | adaptor chains, an iterator reused and one dropped mid-way, `enumerate`, `zip`, `flat_map`, `sum`/`product`, an array by value in a `for` loop, that array of a `Copy` enum, and a range kept in a binding |
| `patterns/` | 8 | `@`, `ref`, `ref mut`, or-patterns, ranges, guards, tuple/struct/slice patterns, unused bindings, arm order |
| `derives/` | 6 | `Clone`/`Debug`/`PartialEq`/`Ord`/`Hash`/`Default` over scalars, containers, generics, tuples, enum payloads |
| `ownership/` | 7 | partial moves, reborrows, `mem::{swap, replace, take}`, destructor and field drop order |
| `text/` | 9 | escapes, `char_indices`, `split`, `lines`, format widths and precision, `Display` vs `Debug`, char-boundary slicing, a `Cow` against text, a field through autoderef inside a format argument |
| `numbers/` | 6 | integer bounds, wrapping/checked/saturating, float formatting and comparison, casts, shifts |
| `errors/` | 4 | `?` in an `Option` function and a `Result` function, `map_err`, `From`, a custom error enum |
| `pointers/` | 6 | reference-to-pointer coercion, `slice::from_raw_parts`, `ptr::read`/`write`, a struct two references deep |

The root seeds, in the order they were written:

| file | the shape |
| --- | --- |
| `vec_roundtrip.rs` | a `Vec` filled in a loop, read by index, rebuilt by an adaptor |
| `string_collect.rs` | `chars().collect::<String>()`, and its `rev`/`take`/`skip` neighbours — the #1151 shape |
| `iter_adaptors.rs` | `map`, `filter`, `fold`, `sum`, `zip`, `enumerate` |
| `pattern_forms.rs` | tuple, struct, or-pattern and guarded matches, a destructuring `let` |
| `derive_generic.rs` | `Debug`/`Clone`/`PartialEq` over a generic wrapper, with a `T: Copy` bound |
| `reference_coercions.rs` | `&Vec<T>` to `&[T]`, `&String` to `&str`, `&mut` to `&`, a reference read through |
| `drop_order.rs` | two values with a destructor, in and out of an inner scope |
| `formatting.rs` | widths, integer bases, a composite `{:?}`, floats |
| `string_methods.rs` | `trim`, `contains`, `replace`, `split`, `push_str`, `starts_with` |
| `option_chain.rs` | `Option` through a function, through `?`, mapped, defaulted, `if let` |
| `result_propagation.rs` | `Result` with `?` and `map_err`, matched |
| `nested_collections.rs` | a `Vec<Vec<i32>>` walked by row and by index |
| `enum_payloads.rs` | unit, struct and payload variants, handled by `match` |
| `struct_methods.rs` | a constructor, a chain, a field borrow, a summed field |
| `closures.rs` | a closure as a parameter, one that captures, one that mutates its capture |
| `filter_reference_param.rs` | `filter`'s closure parameter dereferenced — **still refuses**, one reference level short when the item is already a reference; see [§9](#9-the-sweep-of-16-dec-77-programs-what-they-found) |
| `borrow_pattern.rs` | matching a reference: `if let Some(v) = &opt` and `match` over `shapes.iter()` — agrees since #1160 |
| `debug_read_after_ref_binding.rs` | a field bound by `ref`, then read twice through `{:?}` — refused until #1159, green now |
| `cfg_on_pattern_field.rs` | a `#[cfg]` on a pattern field, and a variant pattern naming the whole path (BUST-227's #1176) |
| `field_read_twice.rs` | a field printed and then asked about again, and the same after a `Some(ref v)` match — the read that a move refuses second |

## 5. This is not a gate

There are no golden files and no expected output. `rustc` is the oracle, which is the
point: the moment an expected value is written down, the instrument measures the same
thing the corpus measures.

It is not wired into `selftest`, `gate_lanes.sh`, CI, or anything else, and it must not
be. Its whole value is reporting what the corpus does not name; a gate that fails on it
would be answered by deleting a program, which is the one repair that makes the
divergence disappear without making the compiler right. A row written in the corpus is
what keeps a defect found — the probe is how it gets found.

## 6. What the corpus found on master

Two divergences at `378d960`, one class: **a binding with no declared type over a
`&T` takes the `T`.** rustc's default binding mode binds by reference; this build binds
by value, so the dereference that ordinary code writes on top of it is refused.

`filter_reference_param.rs` — the closure side, in its most ordinary spelling:

```rust
let text: String = "hello world".chars().filter(|c| *c != ' ').collect();
```

`borrow_pattern.rs` — the pattern side, which is the idiom for reading an `Option`
without moving it:

```rust
let opt: Option<i32> = Some(5);
if let Some(v) = &opt {
    println!("{}", *v * 2);
}
```

Both compile under rustc: the first prints `helloworld 10`, the second `10`, then
`dot 3` and `line` from the `match`. `bustc` refuses both with
`error[E0614]: type `char`/`i32` cannot be dereferenced`, because it gives the binding
the scrutinee's payload type instead of a reference to it.

Measured spellings, on the release binary md5 `b99ca7166efdbb02869da77cec3ba074`:

| program | rustc | bustc |
| --- | --- | --- |
| `"abc".chars().filter(|c: &char| *c != 'b')` | `ac` | `ac` — **declared** parameter is passed a reference |
| `"abc".chars().filter(|c| *c != 'b')` | `ac` | `E0614 type char cannot be dereferenced` |
| `v.iter().map(|x| x + 0).filter(|n: &u16| *n % 2 == 1)` | `2` | `2` |
| `v.iter().map(|x| x + 0).filter(|n| *n % 2 == 1)` | `2` | `E0614 type u16 cannot be dereferenced` |
| `v.iter().map(|x| *x * 2)` | `6` | `6` — the item is already `&i32`, so both rules agree by accident |
| `if let Some(v) = &opt { *v }` | `5` | `E0614 type i32 cannot be dereferenced` |
| `if let T::Leaf(n) = &t { *n }` | `3` | `E0614 type i32 cannot be dereferenced` |
| `for (n, c) in pairs.iter() { (*n, *c) }` | `1 a` | `E0614 type {integer} cannot be dereferenced` |

The rule this build implements is *the closure's or pattern's declared type decides how
the item arrives*; rustc's is *a binding with no declared type over a `&T` binds by
reference, whatever arrives*. The two agree whenever the item is itself a reference
(`map` over `iter()`, which is why that spelling works) and disagree whenever the item
is produced by value and the place matched is a reference (`filter`, `any`, `all`,
`chars()`, `if let Some(v) = &opt`, a destructuring `for` over `&` elements).

**The corpus already has a row for this shape, in the annotated spelling only.**
`conformance/corpus/expr/chain_closure_takes_reference.rs` writes `filter(|n: &u16| *n %
2 == 1)` and its header states the rule as "the closure's declared parameter decides how
the item is passed". That row passes, correctly, and it cannot see the divergence because
the program declares the thing whose inference is wrong. `chain_closure_takes_value.rs` is
its by-value control — and the two of them together still do not cover a parameter with no
declared type at all, which is how the shape is written when nobody is thinking about it.

That is the case for this instrument in one example: the table has the row, the row is
green, and the ordinary spelling of it is missing. Filed as its own unit rather than fixed
here — this unit is the instrument.

### What the seed writing hit and did not use

Writing sixteen ordinary programs refused far more than it found wrong, and that list is
itself a measurement of the corpus's gaps — each of these is a shape a user writes, and
none is a probe defect:

- `"a b".split_whitespace()`, `"abc".to_uppercase()`, `c.to_ascii_uppercase()`,
  `c.is_alphabetic()` — `E0599 no method named …`
- `v.sort_by(…)`, `v.reverse()`, `v.contains(&3)`, `v.iter().max()`,
  `opt.take()` — `BUSTY002` "a `Vec`/`Option` method this build does not implement"
- `*counts.entry(w).or_insert(0) += 1` — `BUSTY002` compound assignment to a dereferenced place
- `grid[1][2]` — `BUSTY002` an index into a temporary `&{vec}`
- `Some(Some(7))` — `BUSTY002` an `Option` of an `Option` payload
- `loop { break n * 2; }` — `BUSTY002` a `break` with a value
- `&s[0..2]` on a `String`, `"a,b".split(',').collect::<Vec<&str>>()`
- `let p: *const i32 = &n;` — `E0308 expected *const i32, found &i32`
- `"2.5".parse::<f64>()` — `E0308 expected f64, found i32`
- `97u8 as char` — `E0605 non-primitive cast`

When one of these lands, the probe is where the next person sees it: add the program to
the corpus and the divergence disappears from the list.

## 7. Reading the artifact

`--keep DIR` leaves every compile, binary, stdout, stderr and valgrind log under `DIR`,
one directory per program per arm. Without it the scratch tree is removed. The JSON
carries `programs`, `compared` (both arms compiled and ran), `diverged`, `kinds`, the
`arbiter` block naming both binaries by path and md5, and one `observations` row per
program (`"agreed"`, or the kinds that fired).

## 8. Adding a program, and adding a group

A program is a `.rs` file. Put it at the root when it stands alone, or in the group for
the area a user is in when they hit the shape. Nothing registers it; the walker reads
the root and one level of directories, and a program in a group is named
`<group>/<file>` in the report.

What a program has to be, each rule paid for by a run that measured nothing:

- **Accepted by rustc, and it must print.** A program rustc refuses arrives as
  `kind: corpus` and compares nothing; a program that prints nothing agrees trivially
  with anything. Run `rustc -C overflow-checks=off prog.rs -o /tmp/prog && /tmp/prog`
  before you commit, and make every printed line carry a value a reader could call
  wrong.
- **Deterministic.** No addresses, no `HashMap` iteration order, no time, no
  `capacity()` after a `push`. A program whose two arms print the same thing because
  the thing is random is not a control.
- **Self-contained.** No dependencies and no modules; `bustc` compiles one file. A
  multi-file case is a directory with `main.rs`, which is also how the walker reads it.
- **One surface per program, or one family with a header naming each member.** A
  fifteen-line program that refuses at line five leaves ten lines unmeasured — the
  sweep of §9 had eleven such files and needed a second program without the refused
  construct to see them. When a program cannot avoid a construct this build refuses,
  write its control beside it (`adaptor_chain.rs` beside `adaptor_parts.rs`,
  `at_and_range.rs` beside `at_and_range_vec.rs`).
- **A one-line header saying which user-visible behaviour it pins**, in the shape the
  report quotes back. `// A field moved out of a struct, the rest of the struct still
  read afterwards.`
- **A crash goes through `drop`.** A raw-pointer or destructor program should free what
  it allocates and then let the valgrind rule compare the arms; a leak written on
  purpose leaks under both compilers and stays out of the report.
- **No `#![allow]`, no `#[cfg(test)]`, no `fn main` that calls nothing.** The point is
  ordinary code, in the spelling somebody types when they are not thinking about the
  compiler.

Adding a group is `mkdir compiler/probe/<area>` and putting the files in it. Pick the
directory by the question the user was asking, not by the compiler pass — `text/`
holds `format!` widths because a person formatting output looks there, even though the
checker is the same one that reads `numbers/`. One level only: the walker does not
recurse, so a group cannot silently hold a second corpus.

A group that agrees is a finding and goes in the report as one. The value of a group is
the ratio it measures, and "twelve programs of `numbers/` agree" is a statement about
that surface that nothing else in this repository makes.

## 9. The sweep of 16 Dec: 77 programs, what they found

The probe pack was eighteen programs written one at a time. This is what it looks like
as a sweep: 77 programs in nine groups plus the root seeds, each run under both
compilers with the memory rule on.

```
77 programs, 47 ran under both, 31 diverged (30 build, 1 exit, 1 memory)
bustc  compiler/target/release/bustc  md5 441e27e1a6191eddc987ab9d8671c28a  native
rustc  1.99.0 (b940084d7 2026-09-28)
master 8877270
```

**One wrong answer in 31, and the worst of them is not a refusal.** Thirty of the 31
divergences are `build`: a program rustc compiles and this build refuses, which is a
missing surface or a misjudged rule and never a value a user would read. The thirty-first
is a bug of the other kind, in `zero_sized_boxed_object.rs` — a root seed another unit
landed, not one of the group programs — where the arm dies on `SIGSEGV` and valgrind
counts an invalid free against a clean run on the rustc side. Its repair is #1183, and
the lesson is the one that made the instrument: a crash is invisible to a byte
comparison of anything that was printed before it.

| group | programs | agreed | refused |
| --- | --- | --- | --- |
| `collections/` | 6 | 4 | 2 |
| `iteration/` | 8 | 2 | 6 |
| `patterns/` | 8 | 4 | 4 |
| `derives/` | 6 | 3 | 3 |
| `ownership/` | 7 | 4 | 3 |
| `text/` | 6 | 3 | 3 |
| `numbers/` | 5 | 4 | 1 |
| `errors/` | 4 | 1 | 3 |
| `pointers/` | 6 | 2 | 4 |
| root seeds | 21 | 18 | 3 |

The 30 refusals fall into three classes, and only the third is a candidate for a defect:
13 missing names, 7 acknowledged limits, and 10 valid programs judged by the wrong rule.

### (a) A name or method this build does not carry — 13

Not a wrong answer, a missing surface. Each is one program in the pack, and each
becomes its own unit. (`BTreeMap` keyed by a derived-`Ord` struct belongs here too, but
its program arrives through the wrong door — `E0282` rather than the named refusal — so
it is listed under (c).)

| construct | the build's answer |
| --- | --- |
| `Vec::drain` | `BUSTY002`, names the method |
| `Vec::sort` on a derived-`Ord` enum | `BUSTY002`, names `Ord` as the missing bound |
| `HashMap` keyed by a struct with a derived `Hash` and `Eq` | `BUSTY002`, names the bound |
| `Option::take` | `BUSTY002`, names the method |
| `Result::unwrap_err` | `E0599 no method named \`unwrap_err\`` |
| `str::lines` | `E0599 no method named \`lines\`` |
| `Vec::as_ptr`, then `slice::from_raw_parts` behind it | `E0599 no method named \`as_ptr\``; the path itself answers `BUSTY002` |
| `f64::floor` / `ceil` | `BUSTY002`, names the method |
| `Iterator::product` | `E0599 no method named \`product\`` |
| `zip` over `chars()` | `BUSTY002` "a `zip` of something that is not a sequence" |
| `drop` | `E0425 cannot find function \`drop\` in this scope` |
| `std::num::ParseIntError` | `BUSTY002`, names the item and `std::num` |
| slicing a `String` | `BUSTY002`, names what can be sliced |

### (b) A construct refused by an acknowledged limit — 7 at the sweep, 4 now

At the 16 Dec sweep seven programs refused on a limit rather than a missing name.
Two of them are green now, and their shared cause was an array's element handling
(`#1206` for the array-by-value `for`, `#1220` for the empty literal):

| construct | at the sweep | now |
| --- | --- | --- |
| `for n in [1, 5, 9, 12]` (an array by value) | `BUSTY002`, names the five things it iterates | **agrees** since `#1206` |
| `for x in [A, B]` over a derived-`Copy` enum | `BUSTY002`, named the wrong cause | **agrees** since `#1206` |
| `&[]` (an empty array literal) | `BUSTY002`, element could not be inferred | **agrees** since `#1220` |
| `match v.first() { Some(ref n) => … }` | `BUSTY002`, a `ref` of a temporary's payload | still refuses |
| `vec![vec![..]].iter().flat_map(..)` (a chain over a temporary) | `BUSTY002`, chain over a temporary sequence | still refuses — now `flat_map` on a `Vec` that is not a place |
| `[[1, 2], [3, 4]]` (an array whose element is an array) | `BUSTY002`, element kinds it does not lay out | still refuses |
| `iter_mut()` (the chain hands `&T`) | `BUSTY002`, no `&mut T` item | **agrees in a `for` head** since `#1244`; the chain spelling still refuses |

The three that remain are each a type-level unit, not a spot fix, and none of their
messages says what to write instead — they say what the build does not do:

- **an array whose element is an array** needs an `ElemTy` variant for it. `ElemTy` is
  matched in 479 places across 11 crates (store layout, resolve, typeck, mir, codegen,
  pipeline), because an element has to stay `Copy` and carry its stride. That is the same
  shape `ElemTy::Vec` and `ElemTy::Tuple` already took, one nesting level deeper.
- **`match v.first() { Some(ref n) => … }`** needs the scrutinee temporary's storage to
  live over the arms. This build releases a statement's temporaries where the statement
  ends and the arms are inside it, so the refusal is conservative rather than wrong — but
  the repair is a MIR storage-lifetime change, and getting it wrong is a use-after-free,
  which is worse than the refusal. Bind the temporary first (`let o = v.first(); match o
  { Some(ref n) => … }`) and it compiles today.
- **`iter_mut()` in a chain** needs a `&mut T` chain item; the chain hands `&T` only.
  `for x in v.iter_mut()` and `for x in &mut v` no longer wait for it: `#1244` lowers
  that walk as the sequence's own elements by address, which is the shape a write
  reaches. The refusal now says "in a chain" and names the loop that works.
- **`flat_map` over a temporary sequence** is the adaptor-value shape; the open `#1208`
  (`Map`/`Cloned`/`Flatten` as values) is where it belongs, not here.


### (c) A valid program judged by the wrong rule — 10

These read like defects rather than gaps, because the feature is there and the rule
around it is off. Each has a reduction under `~/.capy/work/tmp/red/` verified on both
compilers at the binary above.

| reduction | rustc | bustc |
| --- | --- | --- |
| `let words = vec![String::from("a")]; let c = words[0].to_string();` | `a` | `E0507 cannot move out of index of \`Vec<String>\`` — `to_string` takes `&self` |
| `nums.iter().filter(\|n\| **n % 3 == 0)` | `3` | `E0614 type \`i32\` cannot be dereferenced` — the parameter is handed `&i32` where rustc hands `&&i32`; the `chars()` half of the same defect now agrees |
| `words.iter().enumerate().collect::<Vec<(usize, &&str)>>()` | `[(0, "a")]` | `E0277 … elements of type \`(usize, &str)\`` — one reference level short in `enumerate`'s item |
| `match &items[..] { [a, .., b] => …, [only] => …, [] => … }` | exhaustive | `E0004 non-exhaustive patterns: \`_\` not covered` |
| `let b: Box<String> = …; b.len()` | `5` | `E0599 no method named \`len\` for String` — auto-deref through `Box` stops short |
| `second.retries` where `second: &&Settings` | `3` | `E0609 no field \`retries\` on type \`&Settings\`` — one auto-deref of two |
| `println!("{}", unsafe { *p } + 1)` | `42` | `BUSTY002` "arguments are not expressions … expected the end of the macro arguments at `+`" |
| `"x,y,z".split(',').collect::<Vec<&str>>()` | `["x", "y", "z"]` | `E0308 expected \`Vec<&str>\`, found \`Split\`` |
| `let mut m = BTreeMap::new(); m.insert(key.clone(), "one")` | `1` | `E0282 type annotations needed` — and the same map keyed by `Key::default()` answers `BUSTY002`, so one gap has two answers and one of them misnames the cause |

One root seed is in this class: `filter_reference_param.rs` (the `**x` row above).
`debug_read_after_ref_binding.rs` was the second until #1159 — a formatting argument is
a read of the field rather than a move of it — and its own header says so now.

### What the sweep closed since §6

Two shapes §6 recorded as refusals now agree on the same binary, and their programs are
the control that says so:

- `let p: *const i32 = &n;` compiles and reads `5` — #1160's coercion at every position.
- `"abc".chars().filter(|c| *c != 'b').collect::<String>()` prints `ac`. The filter
  defect that remains is narrower than §6's table: it needs an item that is *already* a
  reference (`v.iter()`), which the table's `map(|x| x + 0)` rows did not reach.
- `debug_read_after_ref_binding.rs` prints `xy`, `Some("xy")`, `true` since #1159; it was
  the sweep's `E0382` row on the binary before that landing.

Still open, unchanged: `split_whitespace`, `to_uppercase`, `is_alphabetic`, `sort_by`,
`reverse`, `contains`, `iter().max()`, `*m.entry(k).or_insert(0) += 1`, `grid[1][2]`,
`loop { break n * 2; }`, `"2.5".parse::<f64>()` (`E0308 expected f64, found i32`).
`trim_start` and `push_str` now work. `97u8 as char` now agrees (#1207) and is off this
list.

## 10. The re-test of 17 Dec: what the record still owed

The sweep's prose is a snapshot, and by the next night three of its allowances had
closed under it. Each was re-run alone on master `0e7c3d5` (`bustc` release md5
`0321aae7a1eda23f1a465540a0edefe4`, `native`, edition 2021 on both arms), and the
whole pack re-read beside it:

```
84 programs, 59 ran under both, 25 diverged (25 build)
```

So the pack agrees on 59 of 84 and every one of the 25 that differ is a `build` —
a program rustc compiles and this build refuses. There is no wrong value and no crash
in it, which is the state the 16 Dec sweep left after #1183 and has held since.

The three allowances the record still carried and no longer owes:

| record | re-test | the landing |
| --- | --- | --- |
| §9(b) `for n in [1, 5, 9, 12]` refuses | `1 2 3 4 5 6 5 6 7 8 3`, byte-identical | `#1206` |
| §9(b) `[[1, 2], [3, 4]]` … the copy-enum array refuses | `true false false true true true true` | `#1206` |
| §9(b) `&[]` refuses | agrees | `#1220` |
| § "Still open" `97u8 as char` → `E0605` | `a` | `#1207` |

The four §9(b) limits that genuinely remain are listed above with the unit each needs.
Nothing in the pack is a wrong answer, so this re-test changes no verdict on the
compiler: it corrects what the pack says about itself.

