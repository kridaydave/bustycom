# The language core's differential corpus

Two directories, one test:

- `src/bin/` — one program per construct this compiler must compile **and run
  like rustc**, one file each. Two of them, `p28_modules` and `p36_use_consts`,
  are directories: a crate root
  `main.rs` and the modules its `mod` declarations reach.
  `crates/busty-driver/tests/corpus_diff.rs` builds all of them twice through the
  interface a build system uses (`cargo build` with `RUSTC` naming `bustc`, then
  `cargo build` with rustc), runs both executables, and compares stdout and exit
  status byte for byte.
- `refusals/` + `refusals.tsv` — one construct per file, one step above this
  layer or wrong in a way rustc has a code for. The same test compiles each with
  `bustc` directly and requires exit 1, the code in the table, the phrase in the
  table, and no artifact.

Both halves run in the `selftest` job: `cargo test --manifest-path
compiler/Cargo.toml`. A construct that starts compiling when it should be refused
breaks the table; a construct that compiles to the wrong program breaks the
comparison. Neither is a discovery.

## What the programs cover

<!-- corpus:programs (rendered from compiler/corpus/programs.tsv by scripts/compiler_corpus.py) -->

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
| `p29_macros` | `macro_rules!` expansion: a recursive arm with a repetition, an item-level macro writing a function, a statement expansion that is several statements, `$x:pat`, `$x:ty`, `$x:literal`, `$x:ident` and `$x:tt`, a macro that calls another, and two arms told apart by a leading identifier |
| `p27_self_match` | `match self` in an `&self` method, a match on a receiver field and on a borrow of a local |
| `p26_match_copy` | a `match` over an unannotated integer, and a value matched twice when the arms bind only a scalar payload |
| `p25_enum_loop` | a `match` inside a `loop` whose `break` arm leaves the binding moved only on the path that exits |
| `p24_refs` | `&T`/`&mut T` in a signature, `&place` and `&mut place` borrows, a write through `&mut self` and through a `&mut` parameter |
| `p28_modules` | `mod name;` as a file and as `name/mod.rs`, a nested `mod`, `pub use` re-exporting a function through another file, `use crate::…` into a nested module, `pub(crate)` and a private item, and paths that cross every one of those boundaries |
| `p29_box_drop` | `Box::new` of a struct, a field read and a method borrowed through the box, a value moved out of it, and a `Drop` impl whose glue runs at the end of a scope, on an early `return` and at the end of a body |
| `p29_arrays` | `[T; N]` with its length, the literal and the repeat form, an index read and an index write, an array as a parameter and as a return type, an array of structs, `&arr` read as a slice |
| `p30_slices` | `&[T]` and `&mut [T]` parameters, `&arr`/`&mut arr` coercing to a slice and `&mut [T]` narrowing to `&[T]`, `len()` on an array, a slice, a subslice and a borrow passed through a generic function, subslices `..b`, `a..`, `a..b`, `a..=b` and `..`, `for` over a range and over a slice with `break` and `continue` |
| `p31_index_panic` | an index past the end at run time: the same stdout and the same exit status, 101, as rustc's binary (the message it writes to stderr is rustc's; the panic line around it is this build's, and no rig compares stderr) |
| `p32_vec` | `Vec` through `Vec::new` and `Vec::with_capacity`, `push` with `std`'s growth, `len` and `capacity`, an index read and write, `&v` and `&v[a..b]` as slices, `for` over a vector by reference and by value, `pop` with the `Option` tag it answers, `clear`, a vector of structs, a vector in a struct field, and a vector passed in and returned |
| `p32_io_fs` | the file surface: `create_dir_all`, `File::create` and `fs::write` making two files, `Read::read` reading them back and `str::from_utf8` printing their text (with the `Utf8Error` arm of its `Result` taken), `Metadata::{len,is_file,is_dir}`, `Seek::{seek}` with `SeekFrom::{Start,End,Current}`, `?` propagating an `io::Error` out of four `Result` bodies and `Ok(())` as one of their returns, `read_dir` counted through a `for` loop over a `Result` per turn, `remove_file`, and `io::Error::{kind}` reporting `ErrorKind::NotFound` for a path that is not there |
| `p34_consts` | module-level `const` and `static` items of array, tuple-struct and `char` types, read by index and through a field; a constant folded from another constant; a `char` compared with a literal in both its true and its false branch |
| `p38_hashmap` | `HashMap`: `new` from the annotation, `insert` replacing an existing key, `get`/`get_mut` through the `Option` their lookups answer, `contains_key`, `remove` with the value it took out, `len`, `entry().or_insert()` writing through the reference it returns, iteration over `&map` and over `map.iter()`, a map in a struct field, a map passed to a function, and 200 integer keys with a third of them removed — every printed number independent of the table's order |
| `p35_prelude` | `Option` named as a return type, `Some`/`None` built at the expected type, `unwrap_or` on both tags, `is_some`/`is_none`, `impl From<u32>` and `From::from` called through the type, and `&str` as an annotated type whose `len()` is read |
| `p36_use_consts` | a `const` and a `static` imported from another module as one name, through a group, under an alias and by a `pub use` re-export through a third file; a constant whose initialiser reads one it imported; the same values read through `tables::LEAF`, `crate::tables::…` and `crate::reader::…` |
| `p36_casts` | the `as` matrix a crate writes: between integer widths in both directions, a `bool` widened, a reference cast to a raw pointer and on to `usize` and back, and every result printed so a wrong width is the wrong program |
| `p38_iterators` | an iterator chain over a slice, an array and a vector: `iter` and `into_iter`, the adapters `map`, `filter`, `take`, `skip` and `rev`, the consumers `collect` into a `Vec<i64>`, `count`, `sum`, `for_each`, `last` and an iterator bound to a name that `next` advances twice and then exhausts, a `for` loop over a chain, and `skip` then `take` as one window |
| `p39_iter_lazy` | where an adapter pulls from: `take` asks the sequence for one item at a time and stops asking, so a `map`/`filter` written above it runs exactly as often as rustc's does — twice for `take(2)`, never for `take(0)` — while `skip` pulls and discards, so a `map` above it runs for the skipped items too; every closure counts its own calls and the counts are printed beside the items they produced |
| `p33_fmt` | `core::fmt`: `Display` and `Debug` on a user type, dispatched by `{}` and `{:?}`, written through `write!` and `Formatter::write_str`, ending in the nominal `fmt::Result::Ok(())`, plus `{{`/`}}` literal braces, `format!` into a `String` (raw through `{}`, quoted through `{:?}`), the `\0`/`\u{..}` escapes `{:?}` puts on a `str`'s control bytes, and `eprintln!` off stdout |
| `p33_assert` | the prelude's other macros: `assert!`, `assert_eq!`, `assert_ne!`, `debug_assert!`, `debug_assert_eq!`, `debug_assert_ne!`, `assert!(cond, "message")` and `matches!`, every passing check as a print, an index read checked and asserted on in one function, and a failing `assert_eq!` at the end that ends the program with rustc's status 101 after those lines have been written |
| `sync_atomic` | `AtomicUsize`, `AtomicU64` and `AtomicBool`: `load`, `store`, `fetch_add` on the two integer widths, `compare_exchange` won and lost, and all five `Ordering` values accepted |
| `sync_arc` | `Arc<T>`: a heap value with a reference count, `Arc::clone` raising it, `drop` lowering it, `ptr_eq`, and the value read through the handle |
| `sync_mutex` | `Mutex<T>`: `lock` handing out a guard, the guard read and written through, and one guard at a time across blocks |
| `sync_oncelock` | `OnceLock<T>`: `get` before the write, `set` writing once and refusing the second write, and `get_or_init` leaving an already-written cell alone |
| `sync_rwlock` | `RwLock<T>`: two readers holding at once, `try_write` reporting the readers, a writer excluding `try_read` and writing through its guard, and both sides free again once the guards go |
| `p37_reference_to_primitive` | a reference to a primitive as a type: an annotated parameter and return, a `&mut` write through the caller's binding, and a struct field borrowed out of a place |
| `p38_build_script` | the surface a published crate's build script is written in: `Command::new(..).arg(..).output()` over a real child, `Output::{status, stdout, stderr}`, `ExitStatus::{code, success}`, `str::from_utf8` on the child's bytes, `str::split(char)` with `next()`, `str::parse` at the width the expectation names, `?` on an `Option`, `Option<&str>` compared with `Some(..)`, and a `Command` built a statement at a time |
| `mem_ops` | `core::mem`: `size_of` on a scalar, a `char`, a struct, an array, a `Vec`, a `String`, an enum with a payload and an `Option`; `align_of` on a scalar and an array; `size_of_val` on a borrow; `swap` on two scalars and on two structs; `replace` on a scalar and a struct; `take` on a scalar; `forget` on a `Box`; `drop` on a value with its own `Drop` impl; and `MaybeUninit` through `uninit`, `write` and `assume_init`. Every number is compared with rustc's, so the program is a claim that this build's layout and rustc's agree on these shapes |
| `cfg_macro` | `cfg!(…)` folded at compile time: the target's pointer width and OS, `unix` and `windows`, `all`/`any`/`not`, a key written without a value, the same predicate deciding an item's `#[cfg]` and an `if` at run time, and `debug_assertions` |
| `p38_dyn` | trait objects: `&dyn Trait` and `&mut dyn Trait` parameters, `Box<dyn Trait>` owning its value, two concrete types behind one object, a supertrait's method dispatched through the same table, a write through `&mut dyn` reaching the local behind it, and a `Drop` impl on one concrete type running from the table's slot 0 — the drop site names no type at all |
| `p39_dyn_error` | `Box<dyn Error>` as a return type: `Result<i64, Box<dyn Error>>` built by a function and read by a caller that cannot name the error, `Error`'s two supertraits flattened into one table so `description()`, `{}` and `{:?}` all dispatch through it, and an object in a struct field released by the struct's glue |
| `p40_derives` | the builtin derives written from a type's own shape: `Clone`, `Copy`, `Debug`, `PartialEq`, `Eq`, `PartialOrd`, `Ord`, `Default` and `Hash` on named, tuple and unit-shaped structs and on a `match`-like enum — `Debug`'s shape per struct kind and per variant, `==` as field conjunction, `Ord`'s declaration order (two values that differ only in the *second* field), a `Copy` value used after being passed by value, a clone that copies a `String`'s bytes, and `Default`'s zero for a number, a `bool`, a `String`, a `Vec` and an `Option` |
| `p40_dyn_temp` | an object a call builds and a dispatch consumes with no binding (`make(2).show()`): the table's slot 0 releases it right after the call, so its destructor prints before the value the dispatch answered; a receiver that is a binding is borrowed twice and released once at the scope's end, and a `&dyn` argument releases nothing |
| `p41_copy_generic` | a `Copy` impl whose field is a bound parameter: `impl<T: Copy> Copy for Wrapper<T>` with its `Clone` beside it, a value handed to a function by value and used again, and the same value copied twice — rustc's accepted program for the shape `refusals/derive_copy_unbounded_parameter.rs` refuses |
| `p41_fmt_drop` | `{}` of a value the statement built and of a binding it borrows: the temporary's destructor prints after the text it was formatted into, the binding is dropped where it was declared rather than by the format call (a `{}` borrows, so the value is still usable afterwards), and both orders are rustc's |
| `p42_path_ffi` | `std::path`, `std::ffi` and `std::process::Stdio`, the three items a proc-macro crate's build script meets before anything else: a table of the path edge cases `Components` decides — trailing separators, a `.` that is not a component, a root with no parent, a name of only dots, the extension after the last dot — for `parent`, `file_name`, `extension` and both `join` shapes, and the same table again through `with_extension` with an extension to add and with an empty one that takes the dot away; `OsString` as a value with `to_str`, `is_empty` and `==` against a `&str` and against another; `env::var_os` answering rustc's `Option<OsString>` for a set and an unset name; `Path::new(&OsString)`, `PathBuf::from`, `exists` and `is_dir`; and `Stdio::{null, piped, inherit}` on `Command` through `status` and `output`, with `env` and `env_remove` deciding what the child inherits |
| `p43_derives_containers` | the builtin derives over container fields: `Clone`, `Debug`, `PartialEq`, `Eq`, `PartialOrd` and `Ord` walk a `Vec<T>`, an `Option<T>`, a `Box<T>` and a `[T; N]` element by element — `Debug`'s brackets and `Some`/`None`, a clone that gives the copy its own buffer (growing the clone leaves the original), equality over a length and an element deep inside one, `Ord`'s lexicographic order over vectors and `None` before `Some`, and a `Box` of a struct cloned, compared and ordered through its pointee |
| `p_derive_nested_container` | a container whose element is itself a container under `Debug` and `Clone`: `Vec<Vec<T>>` and `Vec<Vec<String>>` in a struct field, `Vec<Vec<u8>>` in a tuple variant and `Vec<Option<String>>` in a named one, a `[Vec<i64>; 2]` slot and a three-deep `Vec<Vec<Vec<u8>>>`, printed at every depth and cloned into buffers of its own — the element type printing through a manual `impl Debug` and cloning through its derive, which is clap_builder's `MatchedArg` shape |
| `p_derive_borrowed_payload_compare` | the four derives that compare, order and hash a payload they do not copy: `PartialEq`, `Ord`, `PartialOrd` and `Hash` over a variant carrying a `String`, a `Vec<String>` and a `Vec<Vec<String>>` — equality on an equal and a differing pair, both directions of the order, and a `DefaultHasher` answer that is rustc's byte for byte — beside a struct field whose rows are vectors of text walked at every depth, with both operands dropped after the last comparison so a walk that copied a buffer would free it twice rather than print |
| `p44_let_patterns` | a `let` whose left side destructures, written in a `macro_rules!` transcriber: an array pattern, a named-field struct pattern, a struct pattern with `..`, a struct-variant pattern in a `match` the same transcriber writes, an annotated binding, and a `let`-`else` whose `else` block diverges; every binding is a def-site name, so the caller's `a`, `name`, `tag`, `v` and `x` keep their values |
| `p44_globs` | `use path::*` from a module and from an `enum`: a glob brings a function, a constant, a struct, a nested module and an enum's variants into scope; a local item and an explicit `use` shadow a glob; two globs naming one thing are one binding and two globs naming different things are one binding neither (never used here, which is the point — an ambiguity is an error only where the name is used); a glob inside a function body and its names going out of scope with the block; a module the glob brought in reached through its name; and a prelude-style module re-exporting through a glob of its own |
| `p43_wide_integers` | `u128` and `i128` as values: the limit literals and `i128::MIN` written in decimal, `+ - * / %` at 128 bits, shifts past 64, bitwise ops, casts both ways, comparisons, `parse` above `u64::MAX` and its out-of-range rejection, and `println!` of both widths |
| `p43_tuples` | tuples as values: construction and `.0`, a multi-value return read back through its fields, a tuple in a struct field and in a `Vec`, `Copy`/`Clone`/`Debug`/`PartialEq` on tuples of types that have them (including a derived struct and a `&str` element), a unit tuple and a one-element tuple, and the drop order of a tuple that owns two droppable values |
| `p45_impl_trait_params` | `impl Trait` in parameter position: each bar is an anonymous type parameter with the written bound, so a caller infers it from the argument — exercised as a call bound (`impl FnOnce`, `impl FnMut`), as a trait bound (`impl Display`), beside a written parameter in the same list, taking a reference, with two bars in one signature, and with two functions each declaring their own |
| `p43_let_uninit` | a `let` with no initializer: a typed binding a later statement fills in, one whose type comes from its first assignment (through the `i64` the function returns), `mut` and a reassignment after it, a value assigned on both branches of an `if`, on every arm of a `match` and on the way out of a `loop`, a shadowed name, and a destructor that runs only on the paths that assigned it |
| `p46_const_array_lengths` | array lengths that are constant expressions: a module-level `const` by bare name, through its module and through `crate::`, arithmetic over one, `size_of::<T>()` and `align_of::<T>()`, a `bool` comparison cast to `usize`, and the same lengths in a field type, a type annotation and a repeat expression |
| `p43_alloc_surface` | the `alloc` and `core` import surface a real crate opens with: `extern crate alloc;` and the `alloc::{vec, string, boxed}` paths, `alloc::alloc`'s `Layout`/`alloc`/`dealloc` (one `malloc` and one `free`, the block written and read back), `core::fmt::Alignment` as an enum and `core::fmt::Write` implemented by a crate's own sink, `core::num::{NonZeroU64, NonZeroUsize}`, `core::ptr::NonNull`, `core::str::FromStr` and `core::iter::FromIterator` imported by the paths semver uses, and `core::usize`/`core::isize` as modules whose `MAX`/`MIN`/`BITS` are printed |
| `p47_ref_containers` | a reference whose pointee is a container (`&Vec<T>`, `&mut Vec<T>`, `&String`, `&Option<T>`): a method called through one is the pointee's, a write through `&mut` lands in the caller's vector, a `&mut` reference passed on keeps its referent rather than coercing to a slice, and a field reached through a `&mut` struct is a place |
| `p46_if_let` | `if let` with and without an `else`, an `else if let` chain, a struct pattern, slice patterns, the `if let` as a value, `while let` with `continue` and a chain that leaves on either clause |
| `p45_generic_methods` | a method that declares its own type parameter, in itoa's shape: `fn format<I: Integer>(&mut self, i: I)` settled from the argument at each call, its bound asked of that argument, the body checked once per instantiation so two calls at two types answer differently, a turbofish naming the parameter instead, and a method that carries both its own parameter and a generic impl's |
| `p44_auto_traits` | the auto traits `Send` and `Sync` as markers: both named through `core::marker` imports that rename them, both implemented for a crate's own type with an `unsafe impl`, a generic function whose `T: Send + Sync` bound admits the value it is handed, and a `&T` admitted by a lone `Sync` bound |
| `p48_deref_str_target` | `impl Deref` with `type Target = str`: the one place `str` names a type without a `&`, because `Deref::Target` is `?Sized` — the block's own binding answers `Self::Target` in the `deref` signature and the call hands back the string view, for two types |
| `p49_ref_scrutinee` | A pattern over a reference scrutinee (`match r` / `if let Some(v) = r` / `while let` where `r: &Option<T>` or `&mut Option<T>`, and `&self.slot`): rustc's default binding mode reads the reference through, so the variants match what it points at and the borrow of an `Option` is a `&Option<T>` |
| `p48_ref_to_array` | a reference whose pointee is an array (`&[u8; N]`, `&mut [u8; N]`): an index read and written through the reference, the array's own `len()` and `is_empty()`, a slice of the referent, an iteration over it, and a reference handed on to another function that writes through it |
| `p45_hash_hasher` | `std::hash::Hasher` as a trait and `Hash::hash` generic over it: a crate's own `impl Hash` written as `fn hash<H: Hasher>`, a `mix<H: Hasher>` that passes the sink through to it, `std::collections::hash_map::DefaultHasher` built by rustc's path, and a `#[derive(Hash)]` mixing through the same bound — the answers printed are equal-values-agree and a-changed-field-differs, since the sink is FNV-1a here and SipHash there |
| `p49_self_assoc_in_macro` | `Self::Assoc` inside a `macro_rules!` transcriber: a `fn` the macro writes freshens its own parameter names and keeps `Self::` as the impl's associated type — in a parameter position (`&mut Self::Buffer`), a return position and a `let` annotation, with an associated `const` read through `Self::` in the body |
| `p48_fs_dirs` | `std::fs`'s directory calls and the `io::Error` behind each: `create_dir` making a directory and refusing an existing one (`ErrorKind::AlreadyExists`, `raw_os_error` 17), `remove_dir` refusing a directory that still holds an entry (`DirectoryNotEmpty`, 39), `remove_dir_all` emptying a tree and answering `NotFound` (2) for a missing path, and the text `{}` prints for an error — `strerror`'s message, then ` (os error N)` |
| `p50_str_impl` | a trait implemented for `str`: two methods whose bodies run on the caller's own two-word view (`self.len()`, and `self.sides()` reaching the other method), called on a `&str` literal, an empty string and `String::as_str()`, plus `Hash for str` reached by hashing a `&str` — equal strings hash equal, a changed character does not |
| `p51_prelude_methods` | the prelude's traits are in scope without a `use`: the four `PartialOrd` methods (`lt`, `le`, `gt`, `ge`) called on a derived struct, which resolves only because `PartialOrd` is a prelude trait — the refusal case `trait_not_in_scope` is the other half, where `Hasher` is not |
| `p50_maybe_uninit_copy` | `MaybeUninit<T>` is `Copy` when its payload is: a struct holding one copies twice, a pair of them copies as one value, `size_of` agrees with rustc on both, and a payload written into a local is read back through `assume_init` |
| `p51_byte_strings` | a byte-string literal as `&[u8; N]`: an index and a length on one, `*` over one as the array itself (a `const` byte table read a digit pair at a time), `b'x'` as a `u8`, a raw `br#"…"#`, an empty `b""`, and the literal's own type at a `&[u8; 4]` parameter |
| `p52_shift_literal_width` | a shift takes its width from the integer around it: itoa's `n < 1 << 83` on a `u128`, a `>>` of the high half, an explicitly typed count, a `u128` shift of `1 << 100` in a division, and a `u8 << 7` |
| `p50_where_bounds` | A `where` clause on an `impl` block and on a method: the clause folds into the same bound set the parameter list writes, on a method`s own parameter and on the impl`s, which is the shape semver writes at `impls.rs:148` |
| `p51_assoc_bound` | An associated-type binding in a bound (`F: Feed<Item = i64>`, in a `where` clause and in a parameter list): the binding is carried, the trait bound is the ordinary one, and the call is judged against what the impl binds `Item` to |
| `p52_into_iterator` | `IntoIterator` as a bound (`I: IntoIterator<Item = i64>` in a `where` clause and in a parameter list): the trait is declared in the floor, its impls are the shapes the `for` lowering walks (`Vec<T>`, `[T; N]`) rather than `impl` blocks, and the item the bound asks for is checked against what the subject yields |
| `p53_type_args_on_type` | a type's type arguments are its call's: `MaybeUninit::<u8>::uninit()` and `MaybeUninit::<u16>::uninit()` with `size_of_val` reading the instantiation back (one byte and two), and the same spelling on a crate-declared generic |
| `p53_lifetimes` | a lifetime as a generic parameter and an erased one: `struct Borrowed<'a>` with `&'a str` fields, `impl<'a>` methods, a `'b: 'a` bound, a `for<'a> Fn(&'a str)` where-clause, and `#[derive(Clone, Debug, PartialEq)]` on the type |
| `p54_str_order` | `&str` ordered by bytes: a difference inside the shorter string decides, a tie there is the shorter one first, empty against non-empty, a pair differing only past the shorter length, the whole `< <= > >=` family on equal strings, and the same order through `#[derive(PartialOrd, Ord)]` on a `&str` field |
| `p54_array_of_instantiation` | an array whose element is a written instantiation: `[MaybeUninit::<u8>::uninit(); 4]` and `[MaybeUninit::<u16>::uninit(); 3]` with a payload read back at the element's own width, and a repeat over a `Copy` struct |
| `p56_repr_usize` | `#[repr(usize)]` on two fieldless enums: the discriminant read through a `match`, an `as usize` cast of a variant, and an `as i64` cast of one whose discriminants start at zero |
| `p49_build_script_glue` | `env::var` answering `Result<String, VarError>` with `VarError`'s `Display`, `Debug` and `==`, `String::split(char)` walked by a `for` loop and read segment by segment, a `const` declared inside a block, a function whose body ends in `process::exit` so the block types `!`, and `Option::unwrap_or_else` with a closure that answers the payload's type where the option is empty |
| `p55_format_args` | `format_args!` as the value a `write!` and a `Display` impl carry: a `#[derive(Clone)]` struct holding a `fmt::Arguments` field, printed through its own `Display`, a bare `format_args!` printed with `{}`, and the struct moved after being cloned |
| `p50_iter_adapters` | `Option::filter` and `into_iter`, `Vec::chain` with a vector, an `Option` and `iter::once`, and `next` leaving the rest of the elements behind it in order |
| `p57_generic_trait` | A trait whose parameter is not `Self`: the declaration, an impl at a concrete argument, an impl whose argument is the block's own parameter (`impl<K: Mirror> Carrier<K> for Tally`), a call through a bound that names the argument (`C: Push<u8>`), a bound whose argument is another parameter of the same function, and a trait parameter with a bound of its own |
| `p58_const_parameters` | a struct parameterised by a value: `Cell<T, const N: usize>` declared over `[u64; N]`, its impl header written `Cell<T, N>`, three instantiations at three widths, and a const parameter passed on as another template's argument (`Pair<const N>` holding `Cell<u8, N>`) |
| `p59_primitive_receiver` | a number as a receiver: `impl<K: Kernel> Carrier<K> for u64` with `fn carry(&self)`, `&mut self`/`&self`/`self` receivers on `u64` beside the same trait on a struct, one generic body checked at both, and `rotate_left`/`rotate_right` at three widths including a rotation by zero |
| `p60_compound_assignment` | all ten compound operators on one place, a field of a struct, an index at a constant and an index at a name — each `a op= b` desugared to `a = a op b` where the place may be read twice |
| `p61_const_parameter_values` | a const parameter read as a value in one body: `[value; N]` as a repeat's count, `while i < N`, `N as u64` and `N - 1`, checked at two widths that answer differently (`24` against `25`) |
| `index_borrow` | A borrow of an indexed place (`&ps[0]`): the element is named bounds-checked, as an index read is, and the callee reads it through the reference |
| `tuple_pattern` | A tuple pattern (`let (a, b) = pair;`): the elements bind apart by their fields |
| `utf8_unchecked` | `str::from_utf8_unchecked` in both homes, core's and std's: the bytes come back as text with no validation |
| `fat_ptr_cast` | A fat raw pointer (`*const [u8]`): a slice cast keeps its length word and `&*` over it is the slice itself |
| `int_try_into` | Integer `try_into` in its chain forms: plain `Result`, `unwrap`, `expect`, `unwrap_or`, range-checked at the width the position names |
| `const_generic_expr` | A const argument written as an expression in braces: a literal, arithmetic over a module constant, a primitive's associated constant |
| `rev_range` | A reversed range (`(1..4).rev()`, `(1..=3).rev()`, an empty reversed range) walked by a `for` loop |
| `i128_compare` | Signed 128-bit compares with equal high words: the low words decide as magnitudes |
| `index_place_write` | A `&mut self` method on an indexed element (`buf[i].write(v)`) writes the element itself |
| `unsafe_fn` | An `unsafe fn` called under an `unsafe` block, its raw-pointer read inside it |
| `as_ptr_cast` | `as_mut_ptr().cast::<[T; N]>()` written through `&mut *ptr` |
| `float_bits` | float `to_bits`/`from_bits` round-trips at both widths, through a variable and a literal pattern |
| `str_replace` | `str::replace` with overlapping matches, an empty replacement, and a miss: non-overlapping, left to right |
| `cfg_args` | `#[cfg]` on a statement and on a call argument: only the host arm is kept, the other dropped before checking |
| `maybe_uninit_ptr` | `MaybeUninit::as_ptr`/`as_mut_ptr` with `ptr::write`/`ptr::read`: the slot's address, not a copy |
| `tup_ref_field` | tuple fields read through a `&(u64, u64)`: `.0`/`.1` on a reference and through a slice index |
| `ptr_arith` | raw-pointer `add`/`sub`/`offset` and `ptr::copy`/`copy_nonoverlapping`: overlapping shifts copy as if through a temporary |
| `string_as_bytes` | a `String` passed where `&[u8]` is wanted (`fs::write`): the owned text is its own bytes, written whole |
| `pattern_moves_payload` | a variant payload bound through a `&` scrutinee binds as `&payload` (rustc's default binding mode), so a field read on the binding goes through the reference; a `Copy` payload still binds by value |
| `path_attr` | a `#[path = "..."]` module: the file the attribute names, beside the declaring file, is read instead of the by-name search (`name.rs` / `name/mod.rs`) |
| `derive_generic_parameter` | a `#[derive]` on a generic type writes the trait as each parameter's bound, so the field walk operates through the bound (`self.inner.clone()` on `T: Clone`) at every instantiation |
| `char_case` | `char::to_lowercase`/`to_uppercase` one-scalar mappings, `char::from_u32` at the range edges and the surrogate gap, and `_` elements in a tuple pattern |
| `generic_bound_calls` | builtin-trait bounds (`Clone`, `PartialEq`, `Default`, `Debug`) dispatching through a generic receiver, as user traits do |
| `nested_items` | items declared inside function bodies: a nested `fn`, a nested derived enum (its `Copy`/`PartialEq` derives and a `match` over it, steered by `char::is_lowercase`/`is_uppercase`/`is_alphanumeric`), a nested struct with an `impl`, and an enum in an inner block |
| `impl_trait_return` | an opaque `impl FnOnce` return type settled from the tail closure's signature, then called by the caller |
| `macro_dollar_crate` | `$crate` in a transcriber is the defining crate's root, so `$crate::helper` reaches a helper written beside the macro |
| `macro_item_fragment` | `$item:item` takes a whole item — a braced `struct` and a `macro_rules!` definition — and hands it back |
| `macro_block_fragment` | `$b:block` matches one `{ … }` group and hands it back: a plain block and one carrying statements, both in a value position |
| `macro_ambiguous_shorthand` | `$ty:ident { field }` reads as a struct literal's field list (an ident cannot take a block), so the shorthand is written out |
| `macro_vis_fragment` | `$v:vis` matches a visibility and the empty one — `pub`, `pub(crate)` and nothing in front of a `struct` — and `$v:vis $name:ident` with and without one |
| `macro_decoy_mod` | a macro-produced `mod inner;` inside `outer.rs` resolves in `outer/`, not beside `outer.rs` where a decoy `inner.rs` sits |
| `macro_produced_mod` | `mod name;` a macro writes after the parse phase is read during expansion, in the invoking module's directory (the crate root's for a `mod` at the root, `outer/` for one inside `outer.rs`) |
| `p_alias_plain` | `type Name = T;` names an existing type, used in a binding and a signature |
| `p_alias_generic` | `type Pair<T> = (T, T);` substitutes its argument in a signature and a local annotation |
| `p_alias_nested` | an alias naming another alias declared below it resolves to the same type |
| `zst_slot` | a zero-sized marker field: the layout gives it the slot `()` gets and no bytes, so a struct holding one keeps the size and alignment of its real field and reads it back |
| `p_io_result_alias` | `std::io::Result<T>` is a public type alias for the prelude `Result` with the io `Error`, nameable in a signature |
| `p_include_data` | `include_str!`/`include_bytes!` read files beside the source at compile time — text with and without a trailing newline, and a binary blob with a zero byte |
| `p_include_stmt` | `include!` at statement position splices a single expression into the block |
| `p_alias_import` | `use m::Pair;` binds a type alias and a use expands through it |
| `p_vec_element_owns_a_buffer` | `Vec<Inner>` where `Inner` holds a `Vec` — the element's glue releases its buffer on `clear`, in a by-value `for`, and at the end of scope |
| `p_vec_of_hashtables` | `Vec<HashMap<i64, i64>>` — each element's table block goes back where the vector gives the element up |
| `p_ref_return_generic` | a function returning `&T`/`&mut T` for a type parameter, sourced from a reference parameter, with the writes going through the returned reference |
| `p_zst_enum_payload` | a zero-sized payload in an enum variant (`Result<T, Unit>`, `Option<Unit>`), whose tag is the whole value |
| `p_ref_return_plain` | `fn f(p: &P) -> &P { p }` — the concrete reference return a parameter supplies, which replaces the retired `ref_return` refusal |
| `p40_user_iterator` | the user-implementable iterator protocol: a struct with its own `impl Iterator` walked by `for`, by `while let` and by `?`, a struct item, an empty iterator whose body never runs, `break`/`continue` inside a walk of the user's `next`, and `impl DoubleEndedIterator`/`FusedIterator` walked backwards by `it.rev()` — by hand and behind an `I: DoubleEndedIterator<Item = u32>` bound |
| `p_alias_default_param` | `type Res<T, E = Boom> = Result<T, E>;` takes its default in a one-argument use, the obvious two-argument use writes it, and a bare `Row` defaults every parameter |
| `p41_range_value_for` | a `for` over a range value held in a local (`r = 0..4`) walks the counter the range names, with the bounds read from two locals as well as written in place |
| `asm_comment_barrier` | an `asm!` block whose template is only a comment, over one `inout(reg)` place — the optimisation barrier `zmij` writes, which the program reads back unchanged |
| `p42_array_value_for` | a `for` over an array by value (`for x in a` binds a copy of each element) and the same array read again through `&`, which prints the numbers the walk left in place |
| `p_duration_surface` | `Duration`: the width rustc lays out (16), the constructors and sub-second splits round-tripping through `as_secs`/`subsec_nanos`, and `ZERO`/`MAX` |
| `p_supertrait_sized_through_copy` | a supertrait applied to `Self` by value (`Add<Output = Self>`) is discharged by the `Copy` bound beside it, which promises `Sized` |
| `p_supertrait_prelude_traits_resolve` | a trait whose supertraits are prelude names the crate never imports (`From`, `PartialOrd`) resolves its rows, where before the declaration stopped at `E0405` |
| `p_prelude_from_partialord_rows` | the prelude impl rows for the primitives an impl must discharge: `u32: From<u8>`, `u32: Into<u64>`, `u32: PartialOrd` |
| `p43_user_into_iterator` | a `for` over a container whose walk is its own `impl IntoIterator`, with no `use` in the file: the loop desugars to the container's `into_iter` and steps the iterator that call answers |
| `format_spec` | a placeholder's flags reach the runtime leaf: `{:x}`, `{:#06x}` and the three alignments of a width, which this program pinned as a refusal until the record was laid |
| `p_struct_literal_turbofish` | a struct literal with a turbofish on its template (`Wrap::<i64> { v: 5 }`), which both front ends used to fold into the type name |
| `char_spec` | a `char` at a placeholder's flags: a width with a fill and each alignment, and a precision that truncates the scalar — the program that took the question `refusals/char_width.rs` used to answer |
| `p_struct_field_release` | a struct owning a `String` releases it when the struct drops, and the destructors run in rustc's order: a value's own `Drop::drop` first, then its fields in declaration order |
| `p_ref_mut_string` | a `&mut String` borrowed with no expected type, passed to a `&mut String` parameter |
| `p_ref_container_for_loop` | a `for` loop over `&Vec<T>`, walking the vector's slice |
| `generic_ref_builtin` | `&U` at `String`, `Vec<u8>` and a struct by turbofish — a reference to a builtin argument |
| `p_ref_mut_str` | a `&mut str` parameter reached from a `&mut String`, the bytes written through `str::as_bytes_mut` |
| `p_vec_of_strings` | `Vec<String>` — the reader, the writer, `join`, vector equality, `pop`/`clear`/`extend`, an array of `String`s, and a vector in a struct, with every element buffer released |
| `sync_atomic_widths` | the six atomic widths below eight bytes: their layout, a store/load at each, and fetch_add/fetch_sub/compare_exchange at both signs |
| `p42_into_through_generic` | the caller's expectation settling a call's own generic parameter — `id("x".into())`, a bounded `T: From<u8>`, a struct field, a `Result` payload and an `Option` payload, each converted at the type the position names |
| `p_vec_of_vec` | a `Vec<Vec<i64>>` and a `Vec<Vec<String>>`: a push of a literal and of a built inner vector, `extend` from another outer vector, a walk by reference reading each row's own length, an inner row's length read through the outer index, an element that owns a buffer of its own (`String`), and every inner block released where the outer gives it up |
| `p_system_time_shape` | `SystemTime`'s shape with no clock reading: its width, `UNIX_EPOCH` at zero, five seconds added and read back, and both directions of a distance |
| `p_vec_len_temporary` | a vector temporary answering `len`/`is_empty`, released where the statement ends |
| `p_saturating_shape` | `Saturating<T>`: rustc's tuple-struct layout for `u8`/`u32`/`u64`, the field reached through a blanket impl over the parameter, and `std::num`/`core::num` proven to be one type |
| `p_concat_over_stringify` | `stringify!` over a keyword (`self`, `Self`, `crate`), `concat!` folding a `stringify!` argument, and `format!` whose format string is that whole `concat!` |
| `p_iter_fold_temporary` | `fold` over a receiver that is not a place: an array literal, a vector built in place, and a `filter` above a `fold` over a temporary array |
| `p_str_split_wider_separator` | `str::split` with a separator wider than one byte and with a separator computed at run time: the walk compares the scalar's own UTF-8 bytes, so `"aéb".split('é')` and `"a😀b".split('😀')` are two parts each and every segment is text of the length printed beside it |
| `deref_self_target_slice` | `impl Deref` with `type Target = [u8]` and `fn deref(&self) -> &Self::Target`: a reference to a slice is the slice, so the projection and the `&[u8]` the body answers are one type |
| `deref_slice_target_len` | `impl Deref` with `type Target = [T]`: a method call on the wrapper reaches the slice's own `len`/`is_empty` through the `Deref` level rustc's probe walks, on a wrapper whose target is an array subrange and one that answers a literal slice |
| `p_tuple_order` | a tuple's order, which is `PartialOrd` over the fields in declaration order: the first differing field decides, a tie defers to the next, `<=`/`>` are that order plus equality, and a nested tuple and a `&str` field order as their own types do |
| `p_cmp_min_max` | `core::cmp::min` and `core::cmp::max` over `u8`, `i64`, `u128`, `char`, `&str` and `Ordering`, in both spellings (`core::cmp::max`, `std::cmp::min`), with the tie going to the first argument and both arguments still usable after the call |
| `p_dyn_two_bounds` | an object whose bound list names an auto trait (`&(dyn Shape + Send)`): the object is one trait's table either way, and the markers are carried in the type so `Box<dyn Error + Send>` and `Box<dyn Error + Send + Sync>` stay two types |
| `p_option_of_parameter` | `Option<T>` whose `T` is the function's own type parameter: the returned value read back at `u8` and `i64`, and the slot sized at the call (2 for `u8`, 32 for `u128`) — the program `refusals/option_type_parameter.rs` became |
| `p_refcell_counter` | `RefCell`: the borrow count enforced at run time — two shared borrows, `borrow_mut` and `try_borrow_mut` refused while one is alive and taken after, the write through the guard, `replace` and `into_inner` |
| `p_static_storage` | `static` storage: a folded constructor initialiser, one address, a `static mut` written under `unsafe`, and an atomic static |
| `p_pattern_ranges` | `lo..=hi` and `lo..hi` patterns over an integer, a `char` and a `u8`, a negative lower bound, and a range beside a literal in one or-pattern — clap_lex's `is_number` answers among them |
| `p_pattern_literal_signs` | a pattern's own literal forms: the negated integer `-1`, the `char` `'x'` and `'\n'`, and the `u8` byte literal `b'.'` |
| `p_match_guard` | `match` arms with a guard: `pattern if condition => …` over a binding (`b if b.is_ascii()`), three guarded arms in a row on one `Option`, a variant payload the guard reads and a second arm that binds it again when the guard is false, and a guard on a nested pattern's own binding — the program `refusals/match_guard.rs` became |
| `float_to_int_saturates` | `as` from a float: `1e300 as i64` and `NaN as i64` at the edges, `300.9 as u8` and `-300.9 as u8` at a narrow one, `-1.0 as u32`, and two fractional values that must still truncate toward zero |
| `float_own_constants` | `f64`'s and `f32`'s own constants: the seven counts folded into an array length, and the four values, each with rustc's number |
| `p_vec_of_zero_sized` | `Vec<Empty>` of a zero-sized element: the length is the count, no buffer exists, and `push`/`pop` move the count alone |
| `supertrait_obligation_on_scalar` | `trait Label: Display` implemented for `u32`/`u64`/`char`: the supertrait obligation asks the same question every bound asks, beside the associated types the impls bind |
| `p_bytes_iterator_and_len` | `str::Bytes` satisfies `I: Iterator<Item = u8>`, and `ExactSizeIterator::len` steps down as the walk consumes bytes |
| `assoc_const_expression_folds` | an associated constant whose initialiser is an expression: a trait default and an impl's own, each folded by the layout pass and by the checker so the printed value and the length agree |
| `p_chars_iterator_bound` | `str::Chars` satisfies a bound of `Iterator` with `Item` pinned to `char` |
| `p_char_indices_byte_index` | `str::CharIndices` yields the **byte** index of each scalar, through a bound and through a loop |
| `p_bytes_double_ended` | `str::Bytes` is a `DoubleEndedIterator`: `next_back` shares the front walk's window, and `.rev()` asks it for every step |
| `p_chars_consumer_methods` | `count`, `last`, `nth` and `size_hint` on the text iterators, the consumers rustc provides on `Iterator` |
| `p_char_indices_backward_walk` | `str::CharIndices` from the back: the index `next_back` reports is the byte offset a front walk gives |
| `p_text_iterator_chain` | `bytes()`/`chars()`/`char_indices()` as iterator chain heads — `count`, `collect`, `map`, and the byte offset in the pair |
| `p_static_reference_constant` | `static` holding `&7`, `&[&str]` and `&[i64]` — a reference to a constant placed in read-only data |
| `p_unary_operand_expectation` | `!a` and `-a` under a typed binding, with a shift literal under the operator |
| `labelled_loop_outer_exit` | `break 'a` / `continue 'a` leave the loop the label names, from a `while` inside a `for` and a `for` inside a `while`, with the unlabelled jumps still innermost |
| `p_compound_assign_call_index` | `a[f()] op= b` reads the place once, `+=` and `|=` through a call index |
| `p57_promoted_static` | const promotion: a constructor, a unit struct and a struct literal handed back as `&'static dyn Trait`, and a `'static` binding in a body read twice |
| `p58_raw_pointer_reborrow` | `&*p` through a thin raw pointer: a `static` table's element handed out as a `'static` reference and read back after the call returned |
| `macro_label_hygiene` | a label a `macro_rules!` transcriber writes is the expansion's own name: its `continue 'outer` reaches the loop it wrote, and a call-site `'outer` of the same spelling is a different loop |
| `p_unit_struct_path_args` | a generic unit struct's arguments from the field it fills, under a qualified path and a shortened one |
| `p_cfg_tail_survives` | a `#[cfg]` block dropped after a kept one leaves the kept block as the body's value; a kept one in the middle stays a statement |
| `p59_widening_bound` | a bound `T: Into<u64>` discharged at each widening width, plus a crate-declared `From` and a concrete `.into()` |
| `p62_projection_carried_bound` | a bound carried by an associated-type projection, read where the body's local holds only the settled type; and two parameters whose bounds sit in the opposite order to their positions |
| `p66_impl_proves_its_marker_supertrait` | an `impl` proves its trait's marker supertraits — `impl Num for S` under `trait Num: Copy` for a derived-`Copy` struct, a hand-written `impl Copy`, a tuple, and a two-deep chain |
| `p65_copy_through_a_supertrait` | `Copy` promised by a supertrait of a parameter's bound — `T: Num` with `trait Num: Copy`, one and two levels deep — so a value of `T` is read twice without moving |
| `p64_bound_path_conversion` | a conversion named through a declared type: `UInt::from(1)` answered from a parameter's own `From` bound with an untyped literal, and `Self::Sig::into(..)` / `T::into(..)` reaching the one target their bound names |
| `p63_cpu_features` | `is_x86_feature_detected!` for every x86 feature this build answers, read from the running machine and compared with rustc's own answers |
| `p68_impl_subject_local` | a trait `impl` whose subject or argument names a type this crate declares: a foreign trait on a local struct, a local trait on a shipped container, a local trait on a shipped container of a local type, a generic impl for a local struct, and a foreign trait whose local argument follows a covered parameter |
| `p67_copy_sized_subjects` | the subjects a `Copy` promise is asked of that *have* a size — `impl Num for [u8; 4]`, for a tuple of copyables, for a `&str` literal and for a derived-`Copy` and a hand-written-`Copy` struct — each handed to a function by value and read again afterwards, which is the use the three unsized refusals beside it are the other half of |
| `p_slice_from_raw_parts` | slice a buffer from an address and a length through `slice::from_raw_parts` — an array's `as_ptr`, a pointer walked on by `.add`, a `&[T]` parameter and a `MaybeUninit<u8>` array cast to `*const u8` — read back by index, by `len`, as `u16` elements and as text through `from_utf8_unchecked` |
| `p69_blanket_argument_at_subject` | two `impl`s of one trait whose trait arguments are one type only where their self types leave them open: the subject settles the parameter to `u8`, so the arguments are `u8` and `i64` and the pair is rustc's accept, not `E0119` |
| `p69_exclusive_borrow_read_twice` | a `&mut` binding handed to a function twice and the value read afterwards — the reborrow rustc inserts at a call, which this build answers as a copy of the reference — beside the shared-reference `impl`s of a `Copy`-supertrait trait that the same rule must keep accepting |
| `p70_empty_array_literal` | the empty array literal in every position that can name its element — a `let` annotation, a `&[T]` and a `&mut [T]` binding, a `[T; 0]` and a `&[T]` parameter, a struct field, a turbofish substitution, a return type and a `const` item — and an element that owns heap memory, which owns nothing at zero length |
| `p71_mut_ref_iteration` | a mutable walk of a sequence — `for x in &mut a`, `for x in &mut v`, `a.iter_mut()` and `v.iter_mut()`, a helper's `&mut Vec<T>` and `&mut [T]` parameters, a `String` grown and a struct mutated through the item, an empty array and an empty vector, and a `break` mid-way — with every read after the loop of a value the loop wrote |
| `p71_as_ptr_sequence` | `str::as_ptr` and `Vec::as_ptr` on `&str`, `Vec<T>` and `String`: the data word a slice's fat pointer holds — a subslice's pointer is the base plus the cut, a vector element sits at its width, and a byte read through the pointer is the text's or the buffer's own |
| `p_generic_trait_bound_selects_impl` | One generic trait implemented twice on one type, and a method call in a body bounded by `C: Push<u8>`: the bound names the argument list and selects the impl, where `1` fits both impls and the receiver alone cannot decide |
| `float_rounding` | a float's `floor`, `ceil` and `sqrt` at both widths — the rounding a sign separates from truncation, a root that squares back to `2.0000000000000004`, a `NaN` and an infinity passing through, `-0` kept by `ceil`, and a negative root that is a `NaN` |
| `p72_deep_chain` | 300 `^` terms in one expression — the depth the front end now builds, past the 256 it used to refuse |
| `p_array_of_array` | an array whose element is an array — `[[i32; 2]; 2]` indexed at both levels, a nested array of `&str`, an empty nest, and a repeated nest — with each element read at its own width |
| `p73_slice_iter_mut_named` | the mutable slice walk named at both paths a dependent spells it — `std::slice::IterMut` as a struct field beside `core::slice::IterMut` in a signature, with the `std::slice::Iter` walk stepped and a `for` loop writing through `iter_mut()` |
| `deref_str_target_inherent_method` | a `Deref<Target = str>` wrapper that answers `as_str` itself — the inherent method looked up before the deref step, through three `filter`/`map` chain bodies like clap`s `Command` aliases |
| `p74_iter_mut_chain` | `iter_mut()` as a chain value — the `&mut T` item written through `for_each`, through a walk bound to a name and stepped with `next`, through `find`'s `Option<&mut T>` payload and through a struct's field — with a `count` that never reads it and a helper's `&mut Vec<T>` / `&mut [T]` parameter, every read taken after the chain ended |
| `p75_closure_in_closure_capture` | a closure inside a closure reading the enclosing body's bindings — the parent's own local, its parameter, a binding the parent captured (a field of the parent's environment, not a slot of its frame), and a name only the grandparent holds, which the parent captures in turn; plus a chain whose two closures each capture from the body that wrote them |
| `p76_owned_item_iterator` | an iterator value whose items own a buffer (`impl Iterator<Item = String>` from `map(|l| l.to_string())`, clap`s `possible_values()` shape) walked by `count` at a call's answer, by a binding spent through `map`+`collect`, by `any`, by `filter`+`collect`, by `flat_map` into owned values and by `for` over rows that are themselves `Vec<u8>` |
| `p77_expect_message_from_a_const` | the message `Option::expect` prints as a *value* rather than a literal — clap_builder's `self.get_num_args().expect(INTERNAL_ERROR_MSG)` (`src/builder/arg.rs:4349`): a module-level `const &str`, a `static &str`, a path to a constant in another module, an alias constant whose initialiser is another constant, and the same reads on `Option<&T>`'s own `expect`, every payload read after the call |
| `p78_option_copied_cloned` | the item an `Option<&T>` hands out by value — clap_builder's `self.ext.get::<ValueHint>().copied()` (`src/builder/arg.rs:4374`): `copied` on a `Some` and a `None`, `cloned` of a `String` payload beside the original it read, a `&&str` reference payload, an `Option<&mut T>`'s shared read, a `Copy` struct's `cloned`, and a payload whose value is read again after the copy |
| `p79_unwrap_or_default_body` | `Option::unwrap_or_default` on a payload whose `Default` is a body — clap's `get_num_args().unwrap_or_default()` over a `ValueRange` (`clap_builder/src/builder/arg.rs:4441`): a derived `Default` struct on the `None` and `Some` arms, an enum's hand-written `Default`, and a default that allocates a `String` |
| `p80_static_in_a_block_is_a_place` | a `static` declared inside a block as a *place* — clap_builder's `get_value_parser` (`src/builder/arg.rs:4487`) declares `static DEFAULT` in the `else` arm of an `if let` and returns `&DEFAULT`: a module static, a static in a nested block, one in a block's tail, one in each arm of an `if`, one at the top of a body, two calls naming one address, and a read beside the borrow |
| `p81_option_payload_equality` | `==`/`!=` between two options whose payload is a crate struct — clap_builder's `self.num_vals == Some(ValueRange::EMPTY)` (`src/builder/arg.rs:4580`) where the payload derives `PartialEq`/`Eq` and no `PartialOrd`: equality on both arms and against `None`, beside the derived `PartialOrd`'s lexicographic walk (first field decides, then only the second, then equal) and the same walk behind an option |
| `p82_option_ref_and_then` | `Option<&T>::and_then` — clap_builder's `self.action.as_ref().and_then(|a| a.default_value_parser())` (`src/builder/arg.rs:4611`): a closure over a `Some`, a `None` that never runs it, and a reference answer that keeps the niche'd option |
| `p83_join_over_a_chain` | `join` over a sequence with no place of its own — clap_builder's `iter().map(|n| format!("<{n}>")).collect::<Vec<_>>().join(delim)` (`src/builder/arg.rs:4635`): a collected chain's answer, a bound vector beside it, an empty sequence, a filtered chain, and two temporaries in one statement |
| `tuple_clone_owned` | `Clone` on a tuple with an owning member is elementwise and deep — clap_builder's `Arg` derives `Clone` over `Vec<(ArgPredicate, Id)>` (`src/builder/arg.rs:59`), whose id wraps a string that can own a buffer: a pair whose first element owns one, a three-tuple, a vector of owning tuples, and the derived `Arg` itself, with every original read after its copy |
| `p84_closure_tail_answers_a_caller_view` | a closure's tail that answers another item's `-> impl Trait` keeps the caller's view of it — clap_builder's `.flat_map(|x| x.args.args())` (`src/builder/command.rs:4080`): the view held by a generic parameter, the same view at a `let` then mapped and collected, an opaque handed to a generic consumer, and one opaque inside another closure's answer |
| `p85_append_moves_a_vector` | `Vec::append` moves every element of `&mut Vec<T>` onto the receiver and leaves the source empty with its own buffer — clap_builder's `sorted.append(&mut sub.get_subcommands_containing(arg))` (`src/builder/command.rs:4114`): a bound source, a temporary behind the borrow, an empty source (twice), an element that owns a buffer, and a `&str` element |
| `p86_extend_a_drain` | `Vec::extend` of a vector's `drain` in the argument position — clap_builder's `self.args.extend(args.drain(..).map(f))` (`src/mkeymap.rs:132`): the drain as the last thing the argument does, the same drain bound to a name first, a mapped drain, a narrower and an inclusive range, a function named rather than closed over, the plain vector and range walks the same `extend` also takes, an element that owns its buffer, and a source drained twice |
| `p87_lifetime_through_a_type_argument` | a returned reference whose lifetime elides from a parameter`s type argument — `R<u32>` where `R<'a, T>` — beside the shape that has no input lifetime at all |
| `p88_lifetime_through_a_marker_argument` | a lifetime carried through a marker type`s argument — `PhantomData<&'a T>` in a named and in a tuple struct — elided from a returned reference when no `&` appears anywhere |
| `p87_as_ref_os_str_bound` | the `AsRef<OsStr>` bound at every type rustc writes the impl for — clap_builder's `find_subcommand(id)` (`src/builder/command.rs:4340`): a `&str`, an owned `String`, an `OsString` by value and behind a borrow, an `OsStr` view, and a `PathBuf` by value and behind a borrow, each printed, measured and tested for emptiness |
| `mem_take_of_a_declared_default` | `core::mem::take` is rustc`s `replace(dest, T::default())`: a struct whose default is not all-zero bytes (five taken out, three written back), a `u8` and a `String` below it, and the destination read afterwards to show the default the type declares rather than zeros |
| `p90_fmt_result_unwrap` | `Result<(), std::fmt::Error>::unwrap` — clap_builder's `write!(sc_names, "|--{l}").unwrap()` (`src/builder/command.rs:4514`): the unit payload read back out of the nominal `core::fmt::Result`, two `write!`s through `std::fmt::Write` into one `String`, the generic enum's `unwrap` at a scalar payload and at `Result<(), u32>`, `Option<()>::unwrap()`, the two borrowed tests on both tags, and `?` carrying the `Err` out of an alias-returning body whose answer is then unwrapped |
| `p90_fmt_result_unwrap_on_err` | `Result<(), std::fmt::Error>::unwrap` on `Err` — the panic rustc ends the program with, at exit status 101 rather than a silent return |
| `p89_max_min_over_a_chain` | `Iterator::max`/`min` as consumers over the chain loop — clap_builder's `filter_map(..).max().unwrap_or(0)` (`src/builder/command.rs:4455`): the value chain the crate writes, an empty chain answering `None`, `max` keeping the last maximal element and `min` the first minimal one (told apart by address), a vector by value and by `.iter()`, a `map`/`filter` above it, text ordered by its bytes (`&str`, `&&str` and `String`), a `char`, a `bool` and a `&u32` |
| `p91_deref_to_an_unsized_target` | the borrow `&*place` a user `Deref` to an unsized target answers — clap_builder's `&*sc.name` (`src/builder/command.rs:4539`) with `Str`'s `Deref<Target = str>`: a bare argument, a `&str` parameter and a `format!` argument, a `&self.name` at a return site, a `Deref` to `[u32]` read as a slice, and a sized-target `Deref` beside them |
| `p92_deref_coercion_at_an_argument` | rustc's deref coercion at an argument whose parameter is an inference's answer — clap_builder's `display_name.as_deref().unwrap_or(&self.name)` (`src/builder/command.rs:4551`) on an `Option<&str>`, its `&mut` half, the same coercion at a `&str` parameter, and a `Deref` to `[u32]` at the same argument |
| `p95_join_over_borrow_str` | `join` over elements whose text is reached through `Borrow<str>` — clap_builder's `args_missing_help.join(", ")` over `Vec<Id>` (`src/builder/command.rs:4700`), where `Id: Borrow<str>` over a newtype so the element's own words are not text: a `Vec`, an array, a slice and a chain's collected answer, the empty and single-element cases, a type whose `Borrow<str>` and `Deref` disagree, and a `Vec<String>` beside them on the path that reads its elements where they sit |
| `p93_projection_over_a_reference` | an associated type of an instantiation holding a reference — csv 1.4.0's derived `Clone` over a `Vec<u8>` field (`src/byte_record.rs:88:10`): `<W<&u8> as Has>::Out` in binding and argument position, the same at a `&str` and through two instantiations, and a `Vec<&u8>` element |
| `p94_derive_debug_over_a_boxed_field` | `#[derive(Debug)]` over a `Box` of an applied type — csv 1.4.0's `pub struct Error(Box<ErrorKind>)` (`src/error.rs:19:10`): a boxed named pointee and a boxed `String`, each under `{:?}` and `{:#?}`, and each box read again after it prints |
| `p96_option_or` | `Option::or` — clap_builder's `self.long_version.as_deref().or(self.version.as_deref()).unwrap_or_default()` (`src/builder/command.rs:4895`): an `Option<i32>`/`Option<u8>` with each receiver side winning, an `Option<&str>`, an `Option<String>` whose losing buffer is freed once, an `Option<&T>` of a struct, a chain of three, and the eager argument (`side(..)` prints on both paths) that separates `or` from `or_else` |
| `p97_vec_empty_from_later_use` | `vec![]` whose element a later use names — clap_builder's `let mut args = vec![];` (`src/builder/command.rs:5056`): a suffixed and an unsuffixed `push` (the latter falling back after the body is walked), a `&mut Vec<u8>` argument, a `String` element read back out, a struct element behind a field, and a borrow annotated at the binding |
| `p95_collect_over_a_declared_iterator` | `collect` over an iterator the crate declares and a method hands back — csv 1.4.0's `let fields: Vec<&str> = self.iter().collect()` (`src/string_record.rs:72:33`, `StringRecordIter` wrapping `ByteRecordIter`): the elided-lifetime method, the same with a named `'a`, the value bound to a name first, the iterator built in place and collected through a written target, and a declared iterator that owns its state |
| `p96_borrow_of_a_fieldless_variant` | a borrow of a fieldless enum variant — csv 1.4.0's `self == &Trim::Fields` (`src/lib.rs:243`): the comparison inside a `&self` method, a `&V` bound to a name, a bare `&Z` of a unit struct, and a payload variant still compared by value and by reference |
| `p99_constructor_field_coercion` | a constructor call's field coerces to the field's declared type — a `&Vec<T>` written at a `&[T]` field is the slice view of the vector, as it already is at a `let` annotation, a function argument and a named struct literal: a `u8` vector and a wider-element one, a `String` at a `&str` field, a `&Box<T>` at a `&T` (rustc's deref chain), a nested constructor, a tuple variant carrying each text shape, a `&mut` view written through, and a generic constructor whose parameter the argument settles |
| `p98_iter_over_a_field_through_a_reference` | `iter()` over a field read through a reference — clap_builder's `self.groups.iter().find(..).expect(..).args.iter()` (`src/builder/command.rs:5059`): the chain in place in a `for` head and as a `collect`/`count` receiver, the same over a bound `find` answer, an array field, a field of a `Box` temporary, and a field of a struct literal taken by value |
| `p100_vec_sequence_family` | `contains`, `reverse`, `swap_remove`, `split_off` and `retain_mut` — clap_builder 4.6.10's `args.contains(n)` over a `Vec<Id>` (`src/builder/command.rs:5068`, wall 11): the byte-compared elements against the ones whose own `PartialEq` the walk calls, a reference element compared at its pointee, the two ends walked towards each other, the last element into a removed slot, the tail moved into a vector of its own at both ends, and the compaction walk with a `&mut` element, each on a copy element and on one that owns a buffer |
| `p99_chain_read_after_a_format_argument` | `find(..)` answers read after a formatting argument has used another read of the same body — clap_builder's `self.groups.iter().find(..).unwrap().args` shape: the reported two-chain reduction, its controls (no formatting argument, the read before it, the argument between two chains, one chain in the file), the read as `len`/`count`/index/field/for-sum, and the same read taken twice in one run, which is what emptied the group |
| `p101_os_str_as_ref_view` | the view `as_ref()` answers for a `&str` where rustc writes `impl AsRef<OsStr> for str` — clap_builder's `fn view(s: &str) -> &OsStr { s.as_ref() }` shape, held past the statement that made it, the refusal this replaces now that `OsStr` is the unsized pointee type |
| `p103_from_impl_by_argument` | `X::from(arg)` where `X` has more than one `From` impl — clap_builder 4.6.10's `std::ffi::OsString::from(name).into()` at a `PathBuf` position (`src/builder/os_str.rs:149`): the impl picked by the argument's own type, `OsString::from(&OsStr)` against the `From<&str>` row beside it, and the `PathBuf` rows from an `OsString`, a `String` and a `&str`, whose absence refused `serde_core`'s and `csv`'s build scripts |
| `p102_retain_mut_reborrow` | `retain_mut`'s closure parameter is the `&mut T` rustc's is: the walk hands a `&mut String` the closure writes through (`s.push('!')` on an owning element, and the same write deciding whether the element survives), a `&mut Vec<T>` element's own `push`, the scalar `*x += 10` beside it, `retain`'s shared parameter reading rather than writing, and a `&str` element borrowed rather than moved — each printing what rustc prints |
| `p103_copied_option_of_a_borrowed_element` | `copied`/`cloned` on an option whose item is itself a borrow — `Vec<&OsStr>::first().copied()` (`Option<&&OsStr>` → `Option<&OsStr>`), the shape that read `E0308 expected Option<&{struct}>, found Option<&OsStr>`: the annotated and inferred spellings, `last`, `cloned` on a `Copy` item, the empty vector, a struct and a number item, `&str`, and `pop` |
| `p102_vec_find_map` | `find_map` — `filter_map`'s closure at `find`'s terminal: the answer written at a `let` and in a return position (both settle `B` the way rustc's inference does), a chain nothing matches, the answer taken out with `unwrap`, an address payload out of an `iter()`, an owned payload, a walk behind a `filter`, an owned walk and an array; the wall it answers is the consumer table's missing name, where a chain fell past `iter_chain_call` to the `Vec` table's `find_map`-is-not-a-place fallback |
| `p103_temporary_field_read_drops_in_declaration_order` | a `Vec<Id>` field of a **temporary** read through a method's receiver is a borrow, so the temporary releases its fields in declaration order — `drop 4` before the three `drop 1/2/3` — where master released the copied vector's elements first; beside it the same read on the temporary itself, two reads in one statement, the field moved out by value on a parent that is not `Drop`, a parent whose own destructor runs before its fields (master's `E0509` for a read rustc borrows), and a named binding |
| `p102_indexed_field_read` | a field read of an element indexed out of a `Vec` — `g.items[0].args.len()`: rustc projects the index in place, so the element is borrowed where the vector holds it and the field read walks that borrow instead of copying the element out of a slot the vector still owns. The row also pins the neighbours: a second read of the same field, a `Copy` field, an index of a `u8` field, the same shapes over an array, and a field read inside a formatting argument as a receiver rather than as the value formatted |
| `p105_into_bytes` | `String::into_bytes(self) -> Vec<u8>` moves the string three words into the vector rather than copying — length, a byte, a push on the moved buffer, and a temporary receiver each print what rustc prints |
| `p104_into_boxed_str` | `String::into_boxed_str(self) -> Box<str>` moves the buffer into the box rather than copying it — the length, the printed text, the deref to `&str`, and the receiver being a temporary bound to a slot each print what rustc prints |
| `p106_rfind` | `str::rfind`/`String::rfind` from the end — the byte index of the last occurrence (proven by a multi-byte character before the match), the empty pattern at the length, and the absent pattern as `None`, each printing what rustc prints |
| `p107_default_containers` | `Default` on a container is the empty value — `BTreeMap`/`HashMap`/`BTreeSet` default have no entries (`len` 0, `get` none, `contains_key` false) — and `String::default()` is empty; the call resolving is not enough, the emptiness is asserted |
| `p108_default_by_type` | `Default` keyed on the resolved type, not a path table — Vec::default capacity 0, Option::default None, String::default empty, plus bare Default::default; the emptiness is asserted under both compilers |
| `p103_method_receiver_behind_a_second_reference` | one deref worked and two did not — `b.as_str()` on a `&String` behind another reference (`let r = &s; let b = &r;`): the names no impl row declares (`as_str`, `as_bytes`, `get`, `split`, `trim`, `count_ones`, `is_some`) reached through every layer of references and through a box, the user type whose own method and whose `for &&Num` impl must still be found on the receiver as written, and the shared-borrow writes that stay `E0596` |
| `p108_partial_ord_from_partial_cmp` | the comparison traits' *provided* members, answered from the one method an impl must write — `impl PartialOrd` stating `partial_cmp` alone, which is the shape every hand-written impl has: the four operators (with the unordered `None` row that must be `false` four times), the derive over such a field, the `lt`/`le`/`gt`/`ge` method spellings and the trait-qualified one, `PartialEq::ne` from `eq` on a struct and on a `u8`, and `Ord`'s `min`/`max`/`clamp` from `cmp`; the wall was `E0277 binary operation `<` cannot be applied to type `Inner`: it has no `PartialOrd` impl` and `E0599 no method named `ne`` |
| `p115_range_bounds_borrowed` | `RangeInclusive<&T>: RangeBounds<T>` — `&low..=&high` over a caller's bindings, read through `start_bound`/`end_bound` and both `Bound` arms, which is how a crate hands a parser a range it did not build; the owned `a..=b`, `a..b`, `a..`, `..b` and `..` impls answer beside it, and the pair is legal in rustc because `T = &T` is no type |
| `p117_as_mut_family` | `as_mut` on the containers a crate mutates through — `&mut Vec<u8>` (the reflexive `AsMut<Vec<T>>`, where procmacro2's `into_iter().for_each(|x| push(f, x))` sits), `&mut [u8]` over a `Vec`'s elements, `String::as_mut` as a `&mut str` written through `as_bytes_mut`, and `Option::as_mut`; every row asserts the write's effect rather than the call resolving |
| `p116_from_string_conversions` | `From` over the builtin text and sequence types — `Vec<u8>: From<String>` in all three spellings (`.into()`, `Vec::from`, `From::from`), `Vec<u8>: From<&str>` both ways, `Vec<T>: From<&[T]>` through `.into()` where only `Vec::from` answered before, and `Box<str>: From<String>`; `String: From<Vec<u8>>` is deliberately absent because rustc has no such impl |
| `p114_osstring_into_string` | `OsString::into_string` — the buffer as a `String` where a `match` reads both arms, the `?`-terminated form narrowed through `map_err`, an empty string and one built with `push`; the `Err` type stays the `OsString` rustc's signature names even though every buffer here is UTF-8 |
| `p109_result_answers_fmt_result` | `Result::map`/`map_err` whose answer is `core::fmt::Result` — the floor's nominal two-variant enum, so the answer's payload types are the declared variants' own fields rather than the generic `Result`'s arguments: the `Err` arm runs the closure and answers `Err`, the `Ok` arm runs neither and carries the payload, `map` answers from the closure and carries the error, the `?`-terminated form stops the body, and the generic-`Result` answer beside them is unchanged; the wall was an internal error at `busty-mir/src/lib.rs:7612` (`index out of bounds: the len is 0 but the index is 1`) on a program rustc runs |
| `p112_bool_then_some` | `bool::then_some` — the value in an `Option` where the flag is set and `None` where it is not, over an integer, a `&'static str` and a computed argument, with a counter printed beside both arms because rustc builds the argument either way (the `then`-with-a-closure distinction); a `.then_some` written on a literal flag is the same row |
| `p113_str_is_ascii` | `str::is_ascii` and `String::is_ascii` — every byte below 0x80, over a literal, a borrowed `&str`, an owned `String`, a `String` read out of a `Vec`, the empty string and a UTF-8 `é` that is two bytes above the limit; the `char`/`u8`/byte-string spellings that already answered are asserted beside it |
| `p111_iter_cloned_owning` | `Iterator::cloned` over an item that owns its storage — a `String`, a struct holding one, and a struct nested one deep — answered by the item's own `Clone` (rustc's `cloned` is `map(|x| x.clone())`) rather than a byte read, with the source sequence's bytes printed after the copy so a header copy would read as a released buffer; `.copied()` over a `Copy` item is unchanged, and a `for` head walks the same chain |
| `p109_option_ok_or_else` | `Option::ok_or_else` — the payload where there is one and the closure's error where there is not, over the bare spelling, a `Result` alias, the `?`-terminated form and a closure that captures and mutates; the closure runs on the empty arm alone, so the `Some` path leaves the counter untouched |
| `p110_fmt_result_map_err` | `map_err` on `core::fmt::Result` — the type `write!` answers, spelled bare and through a `type Fmt = std::fmt::Result` alias, with the error closure's counter printed beside both arms so an eager call would read `1` where rustc reads `0`; the `?`-terminated form narrows the unit-returning result into the body's `String` error |
| `p111_int_method_on_a_captured_local` | an integer method whose receiver names a closure-captured local read the closure body's empty frame slot instead of the environment field — `n.wrapping_add(*x)` over a captured `n` printed `851` where rustc prints `16`, while `n += *x` on the same local was right: `wrapping_add`/`wrapping_sub`/`wrapping_mul`/`checked_add`/`saturating_add`/`pow` in a borrowing closure, in a `move` closure, on a nested closure's captured local and on a local nothing captured, each beside its operator spelling; the wall was a silent wrong value, so nothing compared it |
| `p109_bool_then_some` | `bool::then_some` — clap_builder's `ValueRange::num_values` (`range.rs:116`). Both conditions; the payload typed by the argument and by a written `Option<T>` answer; the argument's side effect on both paths (`then_some` is eager, unlike `then`); an owning payload released once on each path; a `String` payload; and clap's own `usize` line. The wall it answers was `E0599 no method named then_some found for bool` |
| `p111_display_forwarding_to_a_scalar` | a `Display` body forwarding to a field's `fmt` — clap_builder's `impl Display for ValueRange` (`range.rs:194`). The header's trait answers the body's lookup, and the scalar now carries the impl the call lands on: `u8`, `usize`, `bool`, `f64` and `String` fields; and the guard that must not move — a type implementing both `Display` and `Debug` printed through a `Display` body's forward and through a `Debug` body's forward, with neither trait imported |
| `p118_copy_move_capture_keeps_the_outer_local` | a `move` closure over a `Copy` local copies it and the binding keeps its value — `u8`, `u64`, a `bool` and a `char` captured together, a two-field `Copy` struct read by field and whole, an array, a reference, a read before the capture beside one after, two closures over one local, a closure whose body uses the capture it copied, and a nested pair — each printed after its closure was built, where the capture lowered as a take had zeroed the place it copied from (`3` read as `0`) and the reference segfaulted |
| `p119_bound_pair_contains_included_excluded` | `(Bound<T>, Bound<T>): RangeBounds<T>` with `contains` — clap_builder's `RangedI64ValueParser` (`value_parser.rs:1333`). An `Included` start answers at its own endpoint and an `Excluded` end answers `false` there and `true` one step inside, with `0` and `9` outside the pair answering `false` so a `contains` that always answered `true` cannot pass |
| `p119_bound_pair_contains_item_behind_a_binding` | the same pair read with the item behind a binding (`pair.contains(&three)`), which is the spelling a call site writes and the one clap writes: the trait's own `U` is settled from the reference's pointee, and an item outside the pair answers `false` |
| `p119_bound_pair_contains_borrowed_ends` | `(Bound<&T>, Bound<&T>): RangeBounds<T>` — the pair over endpoints that are already references, which is how a caller hands a parser two borrowed ends; the receiver has two impls at two trait arguments and the argument's pointee picks one, so the pair over `&i64` answers `contains(&3i64)` over `i64` and refuses both ends `Excluded`/`5` |
| `p119_bound_pair_contains_unbounded_ends` | `Unbounded` on either side of a pair: two open ends hold every item and a pair open at the start only holds everything below its `Excluded` end and answers `false` at the end itself, so an implementation answering `true` for every pair fails three of the six lines |
| `p119_bound_pair_contains_excluded_start` | an `Excluded` start against an `Included` end in one pair, so the two arms are told apart on both sides: the excluded endpoint itself is outside, one step past it is inside, and the included end answers `true` at itself and `false` past it |
| `p119_bound_cloned_copy_payload` | `Bound::<&T>::cloned` over a `Copy` payload — clap_builder's `value_parser.rs:1339` — with the source local written after the clone so the copy reads `7` and the source `99`; `Excluded` and `Unbounded` are read through the same `match` beside it |
| `p119_bound_cloned_owning_payload` | `Bound::<&T>::cloned` over a payload that is `Clone` and not `Copy` — a struct holding a `String`: the bound is `Clone`, the copy is independent, and the original is mutated after the clone so a pointer copy would print the mutation twice |
| `p119_deref_to_str_method_on_a_reference_receiver` | a `Deref<Target = str>` method one wrapper deep reached from a *reference* to the wrapper — clap_builder's `str.rs:147` (`self.as_bytes()` inside `impl AsRef<[u8]>`, where `self` is `&Str`). `trim`/`as_bytes` by value and by reference, `len` through the deref, the impl's own body, a `Deref<Target = [u8]>` and a `Deref` to a user type through a reference, and the guard: a wrapper's own `as_bytes` and its trait method answer before the text's |
| `p_alias_qualifies_an_associated_fn` | an alias as the qualifier of an associated function — `String`, `Vec<u8>` and `BTreeMap<String, u8>` targets, a chain of aliases, and an alias declared in another module; the shape serde_json 1.0.157's first wall writes at `map.rs:53` (`MapImpl::default()`) |
| `p_alias_generic_in_every_position` | a parameterised alias in every position that reads a type — a parameter, a return type, the expected type of a constructor, and a qualifier with the list written on the alias (`Res::<u8>::Ok`) |
| `p_alias_pattern_scrutinee` | a `match` whose scrutinee and both arm paths are written at an alias name, directly and through a chain, where comparing the alias as itself answered `expected `Result`, found `Result`` |
| `assoc_value_path_calls` | the value path and a path call whose receiver is written, so the refusal it guards cannot over-refuse |
| `p119_fn_value_markers` | the marker bounds a function value takes — `Copy`, `Clone`, `Send`, `Sync`, `Sized` on a function item, a function pointer and a closure (including a `move` closure over a `Copy` local), each asserted by the value handed back, which is clap_builder's `F: Fn(..) -> T + Clone` on `TypedValueParser::map` |
| `two_references_a_user_deref` | a method reached through two shared references and then a user `Deref` — `rr.clone()` on an `&&S` answers `&S` and `c.len()` is `str::len`, where the `deref` call was handed the reference as written and the body died with an internal `BUSTY001` |
| `p120_trait_written_unsized_argument` | a trait's written argument may name a type with no size where the declaration relaxes it — `AsRef::<[u8]>::as_ref(&s)` and `AsRef::<str>::as_ref(&s)` written on the *trait*, which rustc reads as `<S as AsRef<..>>::as_ref`; the list is the declaration's, so `?Sized` is the parameter it is measured against (measured against the method's empty list the call was refused with `E0277 a call's type argument is `Sized``), and a type with two `AsRef` impls is decided by the written list alone |
| `p120_deref_target_in_place_position` | a `Deref` impl's target read in place position — clap_builder's `str.rs:154` (`(**self).as_ref()` inside `impl AsRef<OsStr>`). `(**self).as_bytes`/`trim`/`len` inside a trait impl and through a plain fn, `(*w).len()` by value, a `Deref<Target = [u8]>` read for its length and first element, the field of a sized target, and the guards: a `len` with no star, the wrapper's own method and its own `as_bytes`. A *method* on a sized target in place position is still refused, so it is not here; the two-level chain `(**o)` still refuses by name |
| `p_btree_map_owning_value` | a `BTreeMap` of values that own buffers — `insert`, `get`, an `insert` that displaces and answers the old value, and `remove` — where the table's release now runs the value's own glue over its column (serde_json 1.0.157's `Map<String, Value>` at the width that needs no other wall) |
| `p_btree_map_by_value_walk_owning` | a `for (k, v) in map` and an `into_values()` walk over a value column that owns buffers, where each step empties the slot it took so the table's release gives nothing back twice |
| `p120_clone_on_a_reference_answers_the_reference` | `clone` on a shared reference answers the reference — rustc's three candidates in order (the pointee's own `Clone`, then the blanket `impl<T: ?Sized> Clone for &T`, then a `Deref` step), where this build took the `Deref` step and answered `&str` for a `&S` whose `S: Deref<Target = str>` and `Inner` for a two-deep chain; every line prints a size so the two answers cannot print the same bytes, and the guards print `&Own` as `Own` and `&Bytes` as `Bytes` |
| `p121_clone_on_a_shared_pointer_answers_the_pointer` | `clone` on `Rc<String>` and `Arc<String>` answers the handle and not the `String` it shares — a method call on the handle and on a reference to it, each printing the strong count beside the size, where a clone of the value prints the same text, one count instead of two; the guard keeps `Cow<str>`'s clone a `Cow` |
| `p120_deref_target_readers` | the readers of a `Deref` impl's unsized target: `(**self).as_bytes()` inside `impl AsRef<[u8]>`, `(**self).as_ref()` inside `impl AsRef<OsStr>` (clap_builder's `builder/str.rs:154`), the `((**s).len(), (*s).len(), (**s).trim().len())` triple through `&Text`, `(**s).to_string()`/`chars()`/`is_char_boundary(..)`, `(**b).len()` and `(**b).first()` on `Deref<Target = [u8]>`, and the explicit `&(**s)` — every one prints rustc's bytes, while the value-position reads refuse in `refusals/deref_target_read_in_value_position.rs`, `refusals/deref_target_read_in_as_ref_str.rs` and `refusals/deref_target_slice_read_in_value_position.rs` |
| `p_btree_map_through_a_generic_impl` | a `BTreeMap` reached through a field of an instantiated impl — `self.map.insert/len/is_empty/clear` inside `impl Map<String, String>`, the shape serde_json uses at every one of `Map`'s methods — where the receiver is an open application rather than a declared type or a reference |
| `p_btree_map_append` | a `BTreeMap::append` through a generic impl — serde_json 1.0.157's `self.map.append(&mut other.map)` shape, where both receivers are open applications and the source is left empty with every buffer it owned now owned by the destination only |
| `p122_temporary_string_deref_borrow` | `&*` on a `String` the expression built — clap_builder's `builder/value_hint.rs:76` (`match &*s.to_ascii_lowercase()`): the view is read through the temporary's own buffer in a `match` scrutinee, a `let` initialiser, a call argument and a method receiver, a loop that rebuilds the string each round prints the bytes rustc prints, and the old "borrow of a temporary" refusal is gone for this shape |
| `p_btree_map_clone` | a `BTreeMap::clone` through a generic impl — serde_json 1.0.157's `self.map.clone()` shape, where the copy owns independent key and enum-value buffers |
| `p_btree_map_entry` | the entry API over a `BTreeMap` with owning keys and values — `entry`, `or_insert`, `or_insert_with`, `OccupiedEntry::get/get_mut/into_mut`, `VacantEntry::insert`, and an entry dropped unused — where an occupied `or_insert` releases both offered arguments and an inserted value is owned once |
| `p_proc_macro_token_stream_extend` | a `proc_macro::TokenStream` extends from an iterator chain of `TokenTree` and of `TokenStream` (proc-macro2 wrapper.rs:244), where an inherent `Vec` parameter refused the carried body |
| `p122_collect_into_from_iterator` | `collect()` into a local collection with its own `FromIterator` impl through the inferred and turbofish spellings — the bag builds from a vector and from a range and prints the same lengths and first/last items rustc prints |
| `p_btree_map_clone_from` | a `BTreeMap::clone_from` through a generic impl — serde_json 1.0.157's `self.map.clone_from(&source.map)` shape, where the destination's old entries are released and the copy owns independent key and enum-value buffers |
| `p_btree_map_debug` | the `Debug` of a `BTreeMap`: `{:?}` and `{:#?}` in key order with quoted, escaped keys and an owning enum value, a generic impl forwarding `self.map.fmt(formatter)` (serde_json 1.0.157's `impl Debug for Map` shape), and the empty table |
| `p_flatten_and_capture_receiver` | a closure calling a `&mut self` method on its capture, and `flatten` over a user type with its own `IntoIterator` — the two proc-macro2 `Extend` shapes on quote 1.0.47's ladder |
| `p_btree_map_eq` | a `BTreeMap::eq` through a generic impl — serde_json 1.0.157's `self.map.eq(&other.map)` shape, where owned keys and enum values compare through their own `PartialEq` |
| `p_any_value_parser_blanket_impl` | a blanket impl selected by an associated-type equality — `impl<T, P> AnyParser for P where T: Clone, P: Parser<Value = T>` reaches a concrete parser through its own `type Value = bool` and a generic parser through the parameter its header binds, then calls both through `&dyn AnyParser` |
| `macro_hygiene` | a `match` arm a transcriber writes binds its names fresh, so a call site writing `value` still reads its own binding |
| `slice_not_borrowed` | a range index read as a value is a slice place; the refusal it replaces was "a slice that is not borrowed (a range index read as a value)" |

<!-- /corpus:programs -->

The table is rendered from `programs.tsv`, one row per program, which is the file a
branch edits: adding a program adds its row there and leaves this page alone (the
push job on master re-renders, the `derive` workflow). The table states
no total — how many programs there are is what `src/bin` holds — and both the
bijection and the rendering are checked: `scripts/compiler_corpus.py --check` (and
`--mutate`) for the rendering, the corpus test for the rows. On a branch the table
above is one row behind `programs.tsv` until the writer next runs, and `--check` says
so in `stale`.


## What the two compilers do *not* agree on, and why the corpus avoids it

The comparison is only honest if the divergences are named. These are real
differences between this compiler and rustc that the corpus does not exercise,
because they are runtime behaviour this layer deliberately does not implement:

- **`format_args!` formats eagerly, and its value owns the text.** rustc's
  `core::fmt::Arguments` is a list of pieces borrowed from the arguments of the call
  that built it, so it cannot outlive that call: returning one is a lifetime error.
  This build's `Arguments` holds the formatted `String`, so it can outlive the call
  and can be stored in a struct — `p55_format_args` clones one, prints it through a
  `Display` impl and moves it afterwards, which is a shape rustc accepts here too,
  while

  ```rust
  fn text(x: i64) -> core::fmt::Arguments<'static> {
      // rustc: E0515 twice — "cannot return reference to temporary value" and
      // "cannot return value referencing function parameter `x`".
      format_args!("value {}", x)
  }
  ```

  compiles here where rustc refuses. The bytes printed are the same either way; the
  divergence is the borrow (and the allocation that replaces it), not the output.

- **Lifetimes are accepted and erased, so the borrow checker's refusals are not
  ours.** A lifetime parameter is a legal generic parameter here (`struct
  Borrowed<'a>`, `impl<'a>`, `fn f<'a>`, a trait, a `where` clause, an associated
  type), a lifetime argument on a type or a call is dropped (`Metadata<'static>`,
  `f::<'a, i64>`), a lifetime bound (`T: 'static`, `T: 'a`) and a `for<'a>` binder
  decide nothing, and `&'a T` and `&T` are one type: `p53_lifetimes` prints what
  rustc prints for every one of those shapes. What erasure cannot do is check how
  long a borrow lives, so a program rustc's borrow checker rejects compiles and runs
  here, and behaves exactly as written. Two mutable borrows of one place is the
  shape to hold in mind:

  ```rust
  let mut x = 1;
  let a = &mut x;
  let b = &mut x;   // rustc: E0499, `x` is already mutably borrowed
  *a = 2;
  *b = 3;
  println!("{}", x); // prints 3 here; rustc builds nothing at all
  ```

  A reference field is accepted with or without the lifetime rustc requires written
  on it, so `struct Holder { node: &N }` — rustc's `E0106` — compiles here too, and
  the field is a pointer this build stores and reads. Mutability is not a lifetime
  and is not erased: `&` and `&mut` stay different types, so a write through a `&`
  is `E0594` here as it is in rustc, and a function that returns a reference is
  accepted only when a `&` parameter or the receiver can supply it — `Deref`'s
  `fn deref(&self) -> &Target`, `fn id<T>(x: &T) -> &T`, and the slice form of the
  same rule, `fn as_bytes(&self) -> &[u8]`, which is one pair where a `&str` is
  (`items/slice_return_views`). A slice return whose source is a local is refused by
  name at the body's tail (`refusals/slice_view_of_local`,
  `refusals/slice_view_of_temporary`), and so is one with no source at all
  (`refusals/slice_return_without_source`) or a `&mut` one through a `&self` receiver
  (`refusals/slice_mutable_return_from_shared`).

  A `&mut` view that outlives its borrow is the same erasure seen from the other
  side: `let view = store.as_bytes_mut(); view[0] = 9; store.bytes[0] = 9;` runs here
  and prints `9 9`, where rustc refuses the second write as `E0506` — and the shape
  is not the slice's, because `fn b(&mut self) -> &mut i64` over a plain field does
  the same. Nothing here tracks a live borrow, so a write beside one is not refused;
  that is the borrow checker's unit, not this one's.

- **The `alloc`/`core` import surface, and what it does not carry.** `extern crate
  alloc;` binds a shipped `alloc` module (`__busty_alloc_crate` in
  `crates/busty-driver/src/pipeline.rs`), so `alloc::vec`, `alloc::string`,
  `alloc::boxed` and `alloc::alloc` resolve from the crate root and from any module.
  `Vec`, `String` and `Box` are builtins of this compiler rather than
  declarations, so `use alloc::vec::Vec;` binds a name the prelude already
  provides and the three keep the shapes `p32_vec` pins. `Box` and `Vec` also
  resolve written as a path — `alloc::boxed::Box<u8>` in a field or a return type
  is the same type, which is how `memchr`'s `cow.rs` spells one — and `String`
  does not, because it takes no arguments and a written path to it is resolved by a
  different site. `alloc::alloc` is real:
  `Layout` is a `(size, align)` pair, `alloc`/`dealloc` are one `malloc`/`free`,
  and `handle_alloc_error` ends the process at 101 where rustc aborts.
  `core::fmt::Alignment` is an ordinary three-variant enum and `core::fmt::Write`
  declares `write_str`, with `write_char` and `write_fmt` provided beside it —
  an impl owes `write_str` alone, which is what `anyhow`'s three sinks write —
  and `String` implementing it; `write!` still
  lowers to a `&mut Formatter`, so `write!` on a crate's own `Write` impl is
  refused where rustc accepts it, and `p43_alloc_surface` sinks through the
  trait's methods directly.
  `core::str::FromStr` declares `type Err` and `from_str` returns
  `Result<Self, Self::Err>`, so an `impl FromStr` binds its own error type; the
  integer and `String` impls bind the floor's nominal `ParseError` and delegate to
  the `str::parse` intrinsic, which does not itself dispatch through the trait. `core::ptr::NonNull<T>` is a nominal wrapper over one `*mut u8`:
  `new_unchecked`, `new`, `as_ptr` and `as_mut_ptr` take and answer a `*mut u8` and
  instantiate by any `T`, so only `NonNull<u8>` is a type rustc would spell
  identically and the pointee type parameter is not carried.
  `core::iter::FromIterator` and `core::ops::Deref`/`DerefMut` are importable by
  their real paths; a `Deref` whose `Target` is unsized (`str`) is the
  unsized-type refusal, and `FromIterator`'s generic `from_iter` is the
  generic-method refusal. An `extern crate` naming a crate this build does not ship
  is refused by name.
- **`HashMap`'s order, and what a key may be.** The table is open addressing
  with a runtime behind it (`compiler/crates/busty-driver/src/hashmap_runtime.c`),
  so its iteration order is the slot order of a linear probe and **not rustc's**
  — rustc seeds its hasher per process, which means two of its own runs do not
  agree with each other either. No corpus case depends on the order: `p38_hashmap`
  sums and counts what it walks. The hash is FNV-1a over the key's bytes as this
  build lays them out — the value's own width for a scalar, the string's content
  for a `&str` — and equality is `memcmp` at that same width or a length and
  `memcmp`. A *value* is an element type — a number, a `bool`, a `char`, a struct
  or an enum — because every lookup answers it as `&V` or as an `Option<V>`; a
  `&str` value is refused for the same reason a `&str` slice element is. A key this
  build cannot hash that way is refused *at the instantiation* by name
  (`refusals/hashmap_struct_key.rs`, which carries `BUSTY002`: rustc accepts the
  map and refuses the first `insert` with `E0599`, so this is a missing feature and
  not a construct both compilers refuse): integers, `bool`, `char` and `&str` are
  the keys, and a struct, a float or a `String` key is refused with `BUSTY002`
  rather than a table that hashes bytes this rule does not describe. rustc accepts a
  `String` or a float key outright, and refuses a struct key without a `Hash` impl
  only at the first `insert` (`E0599`), so all three are missing features here,
  named rather than hidden. `iter()` answers
  a borrow of the map — there is no `Iter` type here — and a `for` loop over a
  map binds the key as `&K` (`&str` for a `&str` key, not rustc's `&&str`) and the
  value as `&V`. `get_mut`, `or_insert` and `Value`-style mutation hold a raw
  address into the table, so a `remove` between the lookup and the write is a
  dangling write where rustc's borrow checker would have refused the program. A
  `&str` key is stored as the pointer and length it is, so the bytes it points at
  must outlive the map — rustc's own rule for `HashMap<&str, _>`, unchecked here
  because there is no borrow checker to check it.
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
- **Depth.** An expression nested more than 2,048 levels deep is refused (`BUSTY002`,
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
  **The expression bound is measured, not copied.** On the driver's 64 MiB stack a
  chain of 3,328 terms builds and 3,584 aborts with exit 134, so the walk's ceiling
  is about 3.45k; 2,048 sits 1.6x under it, and its last raise was to reach the
  1,423-term `entry()` a generated 444k-line portable crate builds, which 256 could
  never reach. `p72_deep_chain` is the other side of that: 300 terms compile and
  print rustc's bytes, where the same program was a refusal until this bound moved.
  The abort is not free even below the ceiling — 3,072 terms peak at 79 MB against
  55 MB at 2,048, because the frames are stack the process touches.
- **`macro_rules!` expansion, and where it stops.** Definitions are real
  (`crates/busty-syntax/src/macro_rules.rs`): matchers and transcribers, the
  `expr`, `ty`, `ident`, `pat`, `literal`, `tt`, `path` and `lifetime` fragments,
  `$( … )*`/`+`/`?` with separators and nesting, and invocations in item,
  statement and expression position — an invocation inside an `impl` or `trait`
  body is refused by the resolver, so a macro that writes methods is not yet usable
  where most real ones are called. An expansion is tokens the front end parses
  again, so an item a macro writes is an ordinary item for every phase after it,
  and a statement arm may write several statements. What is *not* there is named
  here rather than left to be found:
  - **Hygiene is a rename, and one shape is a refusal.** rustc gives a local
    written in a transcriber its own syntax context, so a macro's `x` and the
    caller's `x` are different names. This build renames the names a transcriber
    binds — a `let` binding, a `fn` parameter, a closure parameter and a loop
    label — per expansion
    (`x` becomes `x__macro<serial>_<n>`), which keeps the two apart for the
    resolver that follows. A parameter's scope ends where its list does: a closure's
    at the next `,`, a `fn`'s at its body, so a return type's comma does not unbind
    its parameters. The programs are: `hygiene.rs`, `shadow.rs`, `members.rs`, `receivers.rs`,
    `rebinding.rs` and `shorthand.rs` are the programs that need it, and all print
    what rustc prints. A loop label is a binding too, whose uses are `break 'x` and
    `continue 'x`: those are renamed with it, so a loop a macro wraps around the
    caller's tokens is one the caller cannot jump out of by name — rustc's `E0426`
    (`refusals/labelled_break_from_expansion.rs`) — while an expansion's own jumps
    still reach the loop it wrote (`macro_label_hygiene`). A label a transcriber
    only *reads* is a free name and keeps its spelling, which is the rule the
    free-identifier paragraph below states for every free name.

    Three positions are exemptions, and they are positional
    rather than guessed from the name: a word after `.` is a field or a method, a
    word after `::` is a path segment, and a word that opens a brace group's field
    list is a struct-literal label. A field shorthand (`P { x }`) is both a label
    and a use, so it keeps its label and has its value renamed
    (`P { x: x__macro… }`). Telling that brace from a block is the one place this
    reads position and not grammar, and it reads three answers: a field list, a
    block, or — when the head is a metavariable that could be a path — neither. The
    last is refused by name rather than resolved to one reading
    (`refusals/macro_ambiguous_shorthand.rs`); an `ident`/`ty`/`tt` head is the one
    refused. A `path` or `expr` metavariable head is read as a field list's, which
    rustc does not do — it refuses a metavariable immediately before a brace with
    "macro expansion ignores `{`" — so that reading is an accept-more divergence of
    this build's. Every *use* of a
    binding moves with it — a receiver (`x.go()`), a field read (`x.n`), a value
    filling a field (`P { n: x }`) — and a `let` that rebinds a name it already
    bound reads the earlier binding in its initialiser. The cost of the scheme is
    that a program of its own named `x__macro<serial>_<n>` would be shadowed by a
    rename. What is not renamed is a name bound in a *pattern* a transcriber
    writes, because renaming it means rewriting the arm it belongs to; a call whose
    own tokens write that name is refused by name instead
    (`refusals/macro_hygiene.rs`). A name a repetition's body binds is refused by
    name too (`refusals/macro_repeat_binding.rs`): a repetition is transcribed once
    per iteration from one template, so the binding would have to be fresh in each
    of them, and binding it once reads the wrong value without saying so. The corpus
    exercises every half.
  - **A macro call written with braces is left as written, or refused.** Its body is
    the inner macro's tokens, and renaming a name inside it would change what the
    inner matcher sees, so a body that names nothing this expansion binds is spliced
    unchanged, and one that does name a binding is refused by name
    (`refusals/macro_brace_body.rs`). rustc resolves such a name by context and does
    neither. A parenthesised call — `println!("{}", n)` — is an ordinary expression
    position and is renamed as a use.
  - **A brace-delimited call in a block's tail is spliced as statements.** `five!()`
    and `five![]` are expressions wherever they stand, but `fn f() -> i32 { five! { } }`
    is read as a statement whose expansion is spliced, so the block has no value —
    `E0308` rather than rustc's answer. Written as `five!()` it is the tail
    expression rustc sees. Everything else about a brace-delimited call — item
    position, statement position, several statements in one arm — behaves as rustc's.
  - **A definition this build cannot read is refused when it is called, not when it
    is written.** `macro_rules! bad { ($x:expr) => }` is accepted here and rustc
    refuses it at the definition, so a program with a broken definition that is
    never called compiles here; and a `{ … }` matcher, which rustc accepts, is
    refused only when a call needs it.
  - **An `expr` fragment is substituted inside a group of its own, beside an
    operator.** rustc wraps a parsed fragment in invisible delimiters, so `$e * 2`
    with `1 + 1` is `(1 + 1) * 2`; this build writes the parenthesis, and a one-token
    fragment is left exactly as written. It writes it only where the parenthesis is
    the same tree: beside an operator (`+ - * / % ^ & | < > !`, the `=` of `==`/`!=`,
    or `as`). A fragment that is a place (`$e.m = v`), or one whose neighbour is a
    lone `=`, is spliced as written, since a parenthesis there would make the place a
    temporary. A `ty`, `pat` or `path` fragment is spliced as written too: those
    layers do not take a group where rustc's invisible delimiter sits.
  - **Five fragment specifiers are refused by name** (`BUSTY002`, never matched as
    something else): `item`, `stmt`, `block`, `meta` and `vis`. So is `$crate`,
    which this build has no crate-relative path for.
    `refusals/macro_item_fragment.rs` and `refusals/macro_dollar_crate.rs`.
  - **Matching backtracks** where rustc's matcher commits: a fragment takes the
    longest token range that parses and still leaves the rest of the matcher a
    match. The difference is one-directional — this build accepts a few ambiguous
    matchers rustc answers "no rules expected" for, and never the reverse.
  - **A definition's follow set is not checked.** rustc refuses a matcher that
    puts an `expr` fragment before a token an expression cannot be followed by
    (`($x:expr + 1)` is a definition error there); this build accepts the
    definition and matches it. Accepting more, the same direction as above.
  - **A transcriber's free identifier resolves at the call site.** rustc's
    def-site hygiene makes `macro_rules! pick { () => { x } }` an `E0425` unless
    `x` exists where the macro is *written*; here it finds the caller's `x`. This
    is the mirror of the refusal above: the build refuses where a *binding* in a
    transcriber could capture a caller name, and does not refuse where a
    transcriber *reads* a name only the caller has. A label is one of those names:
    `break 'outer` written in a transcriber that defines no `'outer` itself keeps
    its spelling and reaches a caller's `'outer`, where rustc refuses it with
    `E0426` — the same accept-more, and unreachable for a macro this build can
    register, since a `macro_rules!` is an item and no label encloses one.
  - **Produced code carries the invocation's span and names the macro only in its
    origin.** Every token an arm writes is positioned at the call, so a
    type error inside an expansion points at the macro call rather than at the
    line the arm wrote, and a later phase's diagnostic says "did not implement"
    about the invocation rather than the macro's name.
  - **Scope is a module and the order the walk reaches items in.** A definition is
    in scope for the items and bodies after it, inside the module that writes it and
    the modules inside that. A call above its definition is refused by name
    (`refusals/macro_before_definition.rs`); a module's `m` does not shadow the
    file's `m` (`macros/mod_scope.rs`); a module a macro writes is that module for
    this purpose (`macros/mod_written.rs`, `macros/produced_scope.rs`); and a
    `macro_rules!` an expansion writes is in scope for the code after it in that
    module, as a written one is, because rustc's scope is textual
    (`macros/expansion_scope.rs`). Every item carries that scope — its module path
    and its place in the walk — because items a macro writes all keep the
    invocation's span, and a span cannot order them. Two consequences are named
    rather than left to be found: a definition written in *another* file is not
    visible at all, so a call to one is refused under `BUSTY002` rather than
    expanded without its `use` path being understood, and a module loaded from
    another file is that other file for this purpose; and where rustc refuses two
    definitions of one name in one module as `E0659` — a written one and an expanded
    one, or two expansions' — this build takes the last, which is the same direction
    as the other over-acceptances here. A `use`d macro is not resolved either, and
    a `macro_rules!` written inside a body is not registered at all, so a call to
    one is refused rather than expanded.
  - **Bounded, and the bound names the macro.** A chain of expansions bounded at
    rustc's own `recursion_limit`, a per-crate invocation count and a per-crate
    token-volume budget are refused under `BUSTY004`, and the numbers live in
    `RECURSION_LIMIT` in `compiler/crates/busty-syntax/src/macro_rules.rs` and
    the two per-crate budgets in `compiler/crates/busty-syntax/src/lib.rs`
    rather than in this page:
    `refusals/macro_recursion_limit.rs` is a macro that expands to itself, and the
    token budget is the bound a macro that *duplicates* its arguments meets. rustc refuses the same program with an uncoded "recursion limit
    reached while expanding `echo!`", which is why this row carries this build's
    code and no `E…`. The same holds for a call no arm accepts —
    `refusals/macro_no_rule.rs`, rustc's uncoded "no rules expected" — and for an
    arm whose expansion is not what its position needs.
- **Division by zero.** rustc panics with exit 101; this build emits a plain
  `sdiv`/`udiv`, so the CPU traps (SIGFPE) instead of unwinding. No program here
  divides by zero.
- **Float printing.** `println!` formats integers and `bool`s; a float argument
  is refused by name (`BUSTY002`) rather than printed with a format that differs
  from Rust's `Display`. The float programs therefore read their values through
  comparisons. A `&str` is written through the same `Formatter` leaves as a
  `&[u8]` slice — a pointer and a length — so a string that is a window on
  somebody else's buffer (what `str::from_utf8` returns) prints exactly its bytes
  and cannot run to a terminator it does not have.
- **Panics unwind, and the frames release what they own.** `panic!` writes its
  message to stderr, runs the drop glue of every live local in every frame above
  it — innermost frame first, newest local first inside a frame, and a value moved
  out on the path that panicked is not released again — and then ends the process
  with rustc's status, 101. The message goes out before any glue runs, which is
  also rustc's order: a destructor that prints appears after the panic text. The
  frame around the message is rustc 1.99's —
  `thread 'main' (<tid>) panicked at <file>:<line>:<col>:`, the message, then the
  backtrace note, with the tid the process's own — and
  `crates/busty-driver/tests/panic_frames.rs` compares it byte for byte against
  rustc for `assert!`, `panic!`, an index read and a subslice. No case here
  records stderr, so the corpus still compares the exit status and the stdout.

  The mechanism is a chain of per-frame records rather than LLVM's
  `invoke`/`landingpad`: a body that owns something pushes a record — the previous
  frame's, its own cleanup, and the address of each droppable local and of its drop
  flag — into one `linkonce_odr` chain head, and `busty_unwind` walks it. What a
  frame releases is exactly what its own return would, without the one case a
  return cannot have: a destructor that panics. Seven consequences are worth naming,
  and the first four have corpus cases:
  - **A destructor that panics while the stack is already unwinding aborts**, as
    rustc's does: the walk stops, `abort` runs, and the process dies of `SIGABRT`
    (`conformance/corpus/items/drop_unwind_aborts.rs` records that status as `-6`).
    rustc's abort text is not here; the status and the stdout are.
  - **A destructor that panics while a field is overwritten is not run a second
    time.** `p.first = x` releases the old `p.first`, and a field carries no drop
    flag, so a panic inside that release would otherwise meet the value again as
    the enclosing value's glue runs. The new value is stored before the old one's
    glue runs instead, and what the glue then releases is the value the assignment
    wrote — which is what rustc does with the expression's temporary
    (`items/drop_unwind_field_assign.rs`, `items/drop_unwind_field_assign_kept.rs`).
  - **A vector a binding has given away is not released a second time.** `for x in
    v` and `v = w` copy the three words and leave the binding's copy stale, so the
    frame's unwind trusts the checker's move record, exactly as the frame's return
    does (`vec/drop_unwind_after_for.rs`, `vec/drop_unwind_after_assign.rs`).
  - **A signed/unsigned index panic, a subslice range panic, a capacity overflow,
    an `assert!` and a formatted `panic!` all take the same path.** The bounds
    helpers the module emits print rustc's words and call the walker instead of
    `exit`. `unwrap` on an `Err`/`None` reaches the walker through the prelude's
    `__busty_panic`, and the formatter's own exit — the one a formatted `panic!`
    reaches after its flush — calls the same walker; no corpus case pins the
    `unwrap` path because `unwrap` is refused for most receiver types.
  - **A value released where it is consumed is not released again, and a temporary
    a statement registered is released by the unwind.** An owned temporary carries
    a drop flag of its own, and a temporary the statement registered — the base of a
    field read, a borrowed receiver, an owned `dyn` receiver — is in the frame's
    unwind record, so a panic raised while it is live releases it exactly once. A
    temporary that is *not* registered is released where it is consumed, and a panic
    between its creation and its consumption leaks it. The window is wider than one
    statement in one place: a by-value `for` moves its buffer into a loop local that
    is live for the whole body. A vector binding the checker has marked moved but
    whose move has not run yet leaks the same way. The alternative, releasing a
    temporary through a slot no path has written, is a drop of an uninitialised
    value, which is worse than a leak: it is unsound.
  - **There is no `catch_unwind`, no `resume_unwind` and no panic hook**, so nothing
    can stop an unwind before it reaches the top: a panic is always fatal here.
    Nothing in this corpus catches one either; a program that would is out of reach.
  - **The chain is one global, not one per thread.** `std::thread::spawn` exists
    (see below), and a panic in one thread unwinds through that one global head:
    a thread's frames are the ones on top while it runs, so a single panicking
    thread unwinds its own — but two threads panicking at once interleave on one
    chain, and the process ends either way.

  What used to be here — a message and `exit(101)` with no glue at all — is gone,
  and with it the unsoundness a `Drop` type relied on: a resource a binding owned at
  the panic is released. `unwrap` remains a refusal for most receiver types.
- **Boxes and drop glue.** `Box<T>` is one `malloc`-sized allocation holding the
  value, freed with libc's `free`; `Box::new`, `*b`, `&*b` and `&mut *b` of a
  struct or enum pointee, `*b = v`,
  field reads and writes through the box, a value moved out of it, and a method
  borrowed through it are all lowered — including a field read off a `Box` that is
  not a local place (`Box::new(P { x: 5 }).x`). Drop glue runs for a body's locals and
  parameters, for a value in statement position (`Box::new(x);`), for a temporary
  that a `dyn` dispatch or a format argument owns (below), and for the value an
  assignment overwrites; fields of a struct and the live variant of an enum are
  released after the type's own `Drop::drop`, exactly in rustc's order. A panic
  is not an exception to that: the frames above it release what they own on the way
  out, a `Box<dyn Trait>` among them through slot 0 of its own table.
  What is narrower than rustc, and why the corpus keeps to these shapes:
  - **A boxed slice is refused.** rustc's `Box<[T]>` is two words — the data beside
    its length — and this build's `Box<T>` is one word with no allocator of its own,
    so `Box<[T]>` written anywhere (a field, a parameter, a return type) is refused
    by name rather than laid out at 8, and `Vec::into_boxed_slice`, which is how one
    is built, is absent with it. `conformance/corpus/items/box_of_slice_refused.rs`
    pins the refusal and `box_path_spelling.rs` the path spelling beside it.
  - **Moves are tracked by a drop flag per binding.** Every binding whose type has
    glue carries a runtime `bool` — true while it holds a value, cleared where the
    value moves out and set again where one is stored — and every drop, at a scope
    end or before an assignment, is guarded by it. A value moved on one branch and
    kept on the other is released exactly once on each path, which is what rustc
    does. A value moved out of a *field* is still the field-move refusal above: a
    field carries no flag.
  - **A temporary lives to the end of the statement that built it.** `H { k: 5, m:
    N { .. } }.k` copies the field out and releases the rest of the base once the
    statement's own value is complete, in reverse creation order, which is where
    rustc releases it: `match D(7).0 { 7 => … }` runs the arm and *then* the
    destructor, and a field read off a temporary that owns a buffer prints after the
    arms too. The release is guarded by the temporary's own drop flag, which is what
    makes a `return`, `break` or `continue` that leaves the statement release it on
    that path exactly once, and what the unwind record releases at a panic. A
    temporary that lives only as an intermediate (`Box::new(x)` passed straight into
    a call that keeps it) is the callee's to free, and a receiver that was not a
    place (`N { .. }.get()`, `Box::new(N { .. }).get()`) is the same statement's
    temporary, released at the statement's end and not by the call. A value a
    `format` argument built (`println!("{}", make())`) is released once the bytes
    have gone out, by the format lowering's own list.
    `conformance/corpus/expr/match_scrutinee_temp_statement.rs` pins the order and
    the count of six of these shapes against rustc's bytes.
  - **`Box<T>` of a generic parameter is refused** (`BUSTY002`): monomorphisation
    would have to substitute inside a pointee row, which this build does not do
    yet. A **zero-sized pointee** is refused the same way, whether it is written
    (`Box<Marker>`, `Box<()>`) or inferred (`Box::new(Marker)`): a value with no
    bytes has no allocation to point at.
  - **A generic `Drop` impl runs one body per instantiation.** `impl<W: io::Write>
    Drop for Writer<W>` is the shape `csv` writes, and the destructor is the one
    body nothing calls from a resolved call site: the release names its symbol
    directly, so the body is minted the first time a type of that instantiation is
    released and remembered against the type. Bounds on the impl's parameters are
    the declaration's, as rustc's `E0367` requires, and the body is checked at the
    instantiation it is minted for.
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
  - **`str` names a type without a `&` in one place: `Deref::Target`.** rustc's
    `Deref` binds `Target: ?Sized`, so `impl Deref for T { type Target = str; }`
    is the shape `semver` writes for its `Prerelease` and `BuildMetadata`. This
    build reads that binding as its `&str` view, answers `&Self::Target` in the
    `deref` signature from the block's own binding, and refuses `str` by value
    everywhere else (`refusals/str_by_value.rs`, rustc's `E0277`):
    `p48_deref_str_target`, `conformance/corpus/items/deref_str_target.rs`. What is
    still refused by name: `&mut str`, and a method whose only home is the `str`
    behind such a `Deref` (`n.len()` where `n` derefs to `str` — the `deref` call
    itself is what a program writes, `n.deref().len()`).
  - **A reference may point at a container.** `&Vec<T>`, `&mut Vec<T>`, `&String`
    and `&Option<T>` are references whose pointee is the container this checker
    already knows: the layout is one word, a method called through one is the
    pointee's own method, a write through `&mut` is a write through the reference
    (and through a `&` it is rustc's `E0596`), and a `&mut Vec<T>` handed to
    another function keeps its referent instead of coercing to the `&mut [T]` a
    bare borrow of a vector becomes (`p47_ref_containers`,
    `conformance/corpus/items/ref_container_pointee.rs`). A `&mut String` parameter
    is a reference whose `push_str` writes the caller's buffer
    (`conformance/corpus/string/mut_ref_param.rs`), and its bare borrow — `let r =
    &mut s;` with nothing settling the type — is still refused by name
    (`refusals/ref_string_mut_untyped.rs`). An instantiation with open arguments
    stays what it was (`&Wrapper<T>` is an applied reference). Still refused by
    name: a `for` loop over a reference to a container — this build's loop over a
    vector moves its three words, which would free the caller's buffer
    (`refusals/ref_container_for_loop.rs`). A pattern over one is read through (see
    below).
  - **A pattern is read through a reference scrutinee.** `match r { Some(v) => … }`,
    `if let Some(v) = r` and `while let Some(v) = &mut n` where `r: &Option<T>` are
    rustc's default binding mode: the reference is read through before the variants
    are matched, so `&o` on an `Option` is a `&Option<T>` (`Ty::RefTo` over the
    pointee row) and a `&self` method matches its own field's option the same way.
    The tag and payload of a `&Option<T>` are loaded from the option the reference
    points at, not extracted from the word that points there. A payload bound
    through a reference is by value in this build, so `*v = …` inside the arm is
    `E0614` rather than a write through a `&mut`: `p49_ref_scrutinee`,
    `conformance/corpus/items/ref_scrutinee.rs`.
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
    `deref` first. A *field* is reached the way rustc reaches it: `w.field` on a
    wrapper that does not declare the name **autoderefs** the chain, one `deref`
    call per level of any depth, and reads — or borrows — the field inside the
    target the last call points at (`field_through_user_deref`). The wrapper's
    own field wins over anything behind it, a field that owns a buffer cannot
    leave the target by value (rustc's `E0507`), and a name that exists on no
    level keeps its `E0609` on the wrapper. What this build does not reach
    through the same impl, and refuses by name rather than reporting a
    diagnostic on a program rustc accepts: a *write* through the chain (`w.field
    = v`, `&mut w.field`), a mixed chain where a user `Deref` hands back a
    `Box` whose pointee holds the field, a *place* use of `*w` (`&*w`, `&mut
    *w`) — which the write `*w = v` shares — and a method more than one wrapper
    deep. `Box`'s own dereference is the language's and is not a `Deref` impl.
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
  `index out of bounds: the len is 3 but the index is 7`,
  `range start index 5 out of range for slice of length 3`,
  `range end index 9 out of range for slice of length 3` and
  `slice index starts at 2 but ends at 1`, checked in that order, which is
  rustc's. The message carries no `at src/main.rs:2:13` line: MIR here has no
  spans, and inventing one would be worse than leaving it out. **No rig compares
  stderr** — both compare stdout and the exit status — so the wording is a
  convention held by review, not a gate; `p31_index_panic` and
  `conformance/corpus/arrays/{index,range}_panic.rs` compare what the rigs can
  compare.
- **A failed assert writes rustc's text.** `assert_eq!` and `assert_ne!` write
  rustc's three lines — ``assertion `left == right` failed``, `  left: <Debug>`,
  ` right: <Debug>`, with rustc's own two-space and one-space labels — for an
  integer, a `&str`, a `String`, an `Option`, a `Vec` and a struct with a derived
  `Debug`. A message the caller wrote joins the first line after `: `; that is
  `assert_eq!`'s form and not `assert!`'s, whose message replaces the line the way
  rustc's `panic!` does. Both operands are compared through references, as rustc's
  expansion compares them, so each is evaluated once and neither is moved.
  `compiler/crates/busty-driver/tests/assert_values.rs` compares the whole of stderr
  with only the thread id masked, on the native encoder and the `BUSTY_BACKEND=llvm`
  text arm; no corpus rig can, because they compare stdout and the exit status.
  Two differences remain, neither of them in the corpus: `assert!(cond)` with no
  message writes `assertion failed` where rustc appends the condition's own text,
  and a panic raised inside the spliced `core` names `<core>:<line>:<col>` where
  rustc names the library file that text came from — the marker is honest about a
  splice, and a panic in a file the build read names that file, as rustc does.
  An assert's message is
  a *format string with arguments*, as rustc's is: `assert!(cond, "bad {}", code)`
  and `debug_assert!(len >= n, "length {}, at least {}", len, n)` write the formatted
  text through the same sink `println!` uses and then exit 101, so
  `conformance/corpus/macros/debug_assert_formatted_message{,_panic}.rs` and
  `conformance/corpus/fmt/panic_value.rs` pass. A message a placeholder cannot be
  read from is still refused: `"{}"` with no argument, a lone `{`, `{0}`, `{a.b}`.
  `panic!`, `unreachable!`, `todo!` and `unimplemented!` refuse a message that
  carries a brace by name, except `panic!` with arguments after it, whose message
  goes to the same formatter as the asserts'.
  `p33_assert` compares what the rig can compare — stdout and the exit status 101.
- **`debug_assert!` honours the off switch.** `-C debug-assertions=off` compiles the
  three `debug_assert*` checks out of the program, as rustc's release profile does:
  the check and its message are still written out and still checked (a format string
  with a missing argument is refused in either arm, because rustc type-checks the
  dead branch too), but the condition is never evaluated and the panic is never
  reached. `#[cfg(debug_assertions)]` follows the same flag, so an item gated on it
  and a `debug_assert!` cannot disagree about one build.
- **`core::fmt`: what a formatter is, and what a `&str` is.** `Display`, `Debug`,
  `Formatter`, `Error` and a nominal `Result` ship as a `core::fmt` module the
  compiler parses beside the crate root (`CORE_PRELUDE` in `busty-driver`), so
  `use core::fmt::…` and a `std::fmt` re-export resolve; the leaves that touch a
  buffer — the sink, the integer and bool conversions, the escaped-byte writer —
  are intrinsics the compiler lowers, and everything above them is source. Three
  divergences follow, none of them observable in the corpus. A `&str` is the byte
  slice `&[u8]`: this build has no `str` of its own, and `Formatter::write_str`
  takes `&[u8]`, so a parameter or annotation of `&str` is the one spelling a
  program cannot write. `write!` and `writeln!` answer `fmt::Result`, as rustc's
  do — the writes this build lowers cannot fail, so the value is always
  `Ok(())`, but its type is the one a `fmt` body returns, and `write!(f, …)?`
  propagates it through that body. `String` is a `core::fmt::Write` sink, rustc's
  own: `buf.write_str(x)?` and `buf.write_char(c)?` append through `push_str`/`push`
  and answer the trait's `fmt::Result`, which is what lets a `Display` body buffer
  its text before handing it on. `writeln!(&mut s, …)` is still refused, for the
  macro's reason rather than the trait's — `write!` lowers to a `&mut Formatter`,
  and this build has no reference to a `String` to make that borrow. The trait
  carries rustc's provided `write_char`, which encodes one scalar as UTF-8 and
  hands it to `write_str`, so a sink that writes `write_str` alone answers a
  `write_char` call (`conformance/corpus/fmt/write_char_provided.rs`), and its
  provided `write_fmt`, which appends the `Arguments`' own
  text, so a sink's `w.write_fmt(format_args!(…))` runs
  (`conformance/corpus/fmt/write_fmt_methods.rs`); a fully-qualified
  `Write::write_fmt(&mut w, args)` — serde_core's spelling inside a trait default
  body — still fails to link, because a provided body reached that way is never
  instantiated. `write!(w, …)` itself takes a crate's own `fmt::Write` sink, not
  only a `&mut Formatter`: each piece is formatted into a buffer of its own and
  handed to the sink's own `write_str`, at the granularity rustc's adapter writes
  at, with the sink borrowed rather than moved
  (`conformance/corpus/fmt/write_to_sink.rs`). The divergence there is rustc's
  constant folding: a placeholder whose argument is a literal is folded into the
  text before the call (`write!(s, "n={}", 7)` is one `write_str("n=7")` under
  rustc and two pieces here) and a literal `char` reaches `write_char` there and
  `write_str` here. A variable argument — every call site in the reference tree —
  agrees byte for byte. A sink whose type carries a generic parameter
  (`fn f<W: Write>(w: &mut W)`, anyhow's `Indented<'_, D>`) is refused by name:
  its `write_str` is reached through the bound, and the call this build emits
  names a body monomorphisation never instantiates, so the program used to
  type-check and then fail to link
  (`conformance/corpus/fmt/write_to_generic_sink_refused.rs`).
  `fmt::write(&mut sink, format_args!(…))` — the call `anyhow`'s `ensure!` renders
  a value through, at `src/ensure.rs:83` of 1.0.100 — hands the whole `Arguments`
  to the sink as one `write_str` and answers that sink's own `Result`; the bytes
  are rustc's, width, precision, radix and fill included, and
  `conformance/corpus/fmt/write_function.rs` pins a successful render, a sink that
  refuses the text it cannot hold, and a `Display` body that answers `Err` against
  rustc. The last one is rustc's own adapter state kept on the sink instead of
  returned piece by piece: a `Display`/`Debug` body that answers `Err` marks the
  formatter's buffer, nothing after the refusal is written, and
  `Write::write_fmt` answers `fmt::Result::Err`, so `fmt::write(…).is_ok()` is
  `false` exactly where rustc's is and the failure is never a panic. One
  divergence survives it, and it is the eager formatting above: rustc hands
  `write_fmt` one piece at a time (a literal, then the argument's own writes —
  for `Debug for str` the opening quote, the body and the closing quote) while this
  build's `Arguments` is one string, so a sink that refuses *inside* a render keeps
  fewer bytes than rustc's would. The answer is the same, and a caller that
  branches on `is_ok` never reads the difference. A `&mut String` is still not a
  `&mut dyn Write`: the coercion is keyed by the concrete type's `DefId`, so only a
  struct or an enum the crate declares has a table, and `fmt::write(&mut a_string,
  …)` is `E0308` while `anyhow`'s own `Buf` sink is `Ok`.
  A box forwards its pointee's `Debug` and `Display` through the floor's
  `impl<T: Debug> Debug for Box<T>` and its `Display` twin, beside the `PartialEq`
  and `Clone` rows it already carried (`conformance/corpus/fmt/display_fmt_of_a_box.rs`).
  `Debug::fmt`/`Display::fmt` on a `Box<dyn Error …>` dispatch through the object's
  table, reading the object out of the box exactly as a method call on it does
  (`conformance/corpus/fmt/debug_fmt_of_a_boxed_trait_object.rs`); a table carries
  two `fmt` rows there, one from each supertrait, and the trait the call *names* is
  the row taken — a name alone picks whichever sits first in vtable order
  (`conformance/corpus/fmt/display_fmt_of_a_trait_object.rs`).
  `Formatter::debug_struct`, `debug_tuple` and `debug_list` ship with
  `DebugStruct`, `DebugTuple` and `DebugList` (`field`, `entry`, `entries`,
  `finish`) and `Formatter::pad`, so a `Debug` body that fills a builder prints
  rustc's bytes — `conformance/corpus/fmt/debug_struct_methods.rs` and its two
  siblings pin the four shapes. Two divergences sit under them. A builder takes
  its value as `&dyn Debug` in rustc; this build has no `&T`-to-`&dyn Trait`
  coercion, so `field` is generic over `T: Debug` and the floor carries the
  `Debug` impls a field value needs (`i8`..`i64`, `isize`, `u8`..`u64`, `usize`,
  `bool`, `f32`, `f64`, `String`); `char` and `&str` are not among them, and a
  `&str`-valued field is refused by name rather than printed with the wrong
  quotes (`conformance/corpus/fmt/debug_struct_str_field_refused.rs`). A
  reference *to* a `&str` — which is what `field("sym", &self.sym)` spells — is
  refused everywhere (`BUSTY002`): a `&str` is the two-word pair itself here, and
  the borrow used to be read as one word over its first element. The
  `fmt::Result` this
  build declares is its own nominal enum, `Ok(()) | Err(Error)`, not the generic
  `core::result::Result`: a `std::io::Result` is a differently-declared type with
  a different `DefId`, and `conformance/corpus/fmt/result_nominal.rs` pins that a
  same-shaped user type is `E0308` rather than accepted. A placeholder's flags
  reach the runtime's leaves for the values this build prints itself — an
  integer's radix, sign, `#` prefix and zero padding; a width with a fill and an
  alignment; a float's precision and exponent form; a string's width and
  truncation — and `conformance/corpus/fmt/spec_surface.rs` pins that matrix
  against rustc. The flags stop at the leaf, and every other shape is refused by
  name (`BUSTY002`) rather than printed unpadded: rustc pads *through* a value's
  own `fmt`, so `{:>3?}` of `Some(1)` is `Some(  1)` and `{:>8?}` of a derived
  struct pads its field, and this build cannot carry a spec into an impl. A `char`
  is not one of those: rustc's `Display for char` pads the scalar through the
  formatter, so a spec'd `char` reaches the string leaf and prints
  (`src/bin/char_spec.rs`, which retired `refusals/char_width.rs`). `{:?}` of a
  `&str` or a `String` accepts a width and ignores it, which is what rustc does —
  its `Debug` for text writes its own quotes and never pads — and `{:e}`/`{:E}` on
  an integer prints the digits in exponent form with rustc's shortest mantissa and
  half-to-even rounding, while a spec on a 128-bit integer stays a refusal
  (`refusals/int128_spec.rs`), because the leaves read an `i64`/`u64` and
  truncating the value would be a wrong answer.
- **A `const fn` body is compiled, not checked for const-callability.** The
  qualifier no longer refuses at all: a `const fn` body is checked and codegen'd
  like any other function's, and what `const` decides is where that body can be
  *evaluated*. rustc goes further and checks each `const fn` body for calls it
  could not make at compile time even when nothing evaluates it —
  `const fn main() { println!("x"); }` is `E0015` there and compiles here. The
  check is the follow-up; until it lands, that program is the divergence.
- **A constant index past the end.** rustc refuses `let a = [1, 2, 3]; a[5]` at
  compile time, through the deny-by-default `unconditional_panic` lint — an error
  with no code, which neither corpus format can express. This build instead emits
  the run-time check for every index, constant or not, so that program builds and
  panics when it runs. It is the one place an index's constant end moves a
  refusal to a run time: a constant *subslice* end (`&a[0..5]`) is a run-time
  panic in rustc too, so there the two agree.
- **Arrays and slices: what is a type and what is not.** `[T; N]` and `&[T]` /
  `&mut [T]` are types; a borrow of an array (`&arr`) *is* a `&[T]` here, so
  `&[T; N]` is not a type of its own — a `let` annotation or a parameter of that
  shape is refused (`BUSTY002`) where rustc accepts it, and nothing observable
  differs for a program that only reads through the slice. An array's element is
  a number, a `bool`, a raw pointer, a struct or an enum; an array of arrays (`[[T; N]; M]`,
  `refusals/array_of_array.rs`), an array of references, an array of a generic
  parameter *in a signature* (a local's element has been substituted by then, so
  `let a: [T; 1] = [v]` inside the body is accepted) and an array of a
  *zero-sized* struct are refused by name, because
  `Ty` carries an element without indirection and a `[N x void]` is not a type
  anything lays out. An array's length is an integer literal, an associated
  constant read through its type (`[u8; Self::N]`, `[u8; i128::MAX_STR_LEN]`), or a
  constant expression folded against the module-level `const`s registration read:
  a `const` by its bare name, through its module or through `crate::`, integer
  arithmetic, comparisons, `!`, unary `-`, `as` casts, and `size_of::<T>()` /
  `align_of::<T>()` — `[u8; 8 * (PTR_BYTES < 8) as usize]` is what `semver` writes
  to pad a struct to a word, and its `const TAIL_BYTES` is that expression over a
  `const PTR_BYTES = mem::size_of::<NonNull<u8>>()`
  (`p46_const_array_lengths`, `conformance/corpus/arrays/const_len_expr.rs`). The
  same folder reads a repeat length (`[0; TAIL_BYTES]`) and materialises a
  `const` whose initialiser folds to a scalar, which is what makes a `size_of`
  constant readable at all. A length that does not fold is refused by name with the
  reason: a call (`refusals/array_len_call.rs`, rustc's `E0015`), an associated
  constant inside a larger expression
  (`refusals/array_len_associated_in_expr.rs`, where rustc accepts `[u8; Self::N +
  1]`), a negative value, a shift past the width, a division by zero, or a value
  that does not fit a `usize`. A length that is *written* must also be at most
  65535 elements (`refusals/array_too_long.rs` and the same bound through a type in
  `refusals/array_type_too_long.rs`): measured, `llc` crashes in X86 instruction
  selection at 65536 elements and not at 65535, in both element widths tried, so
  65535 is the last length below the first failure found — the boundary above it is
  not clean, since 65537 assembles. rustc accepts all of them. That bound is one
  rule, checked wherever a length is written — a literal
  (`refusals/array_literal_too_long.rs`), an annotation
  (`refusals/array_annotation_too_long.rs`) and a type in a signature or a field
  (`refusals/array_type_too_long.rs`, `refusals/array_field_too_long.rs`), plus
  `conformance/corpus/arrays/written_len_over_bound.rs`, which pins an annotated
  70000-element array beside an accepted repeat of the same count — and measured
  again over a whole type, because `llc` builds one node per element of the type it
  lays out: a struct's fields are summed
  (`refusals/aggregate_too_long.rs`), so are an enum's variant payloads
  (`refusals/enum_aggregate_too_long.rs`), and an array of an aggregate is its
  length times what the element holds (`refusals/array_of_aggregate_too_long.rs`),
  so two 40000-element fields are 80000 however separately they were written and
  `[P; 2]` with a 40000-element field in `P` is refused too. The same measure
  reaches the places a type is *composed* rather than written: a literal's
  elements (`refusals/array_literal_of_aggregate_too_long.rs`, where the count of
  elements is 2 and the type is 80000), an instance of a generic type
  (`refusals/type_arg_too_long.rs`, where every length written is 2 or 40000 and
  substitution makes the instance 80000, and
  `refusals/type_arg_annotation_too_long.rs` for the same type written as a body
  annotation), and a construction whose arguments inference settles
  (`refusals/inferred_instance_too_long.rs` and
  `refusals/enum_variant_too_long.rs`, where no type is written at all). A value
  that is a temporary is refused where it was built
  (`refusals/instance_temporary_too_long.rs`), and a value that nests two
  instances is one diagnostic at the line that built it
  (`refusals/nested_instance_too_long.rs`), because one over-long type is one
  thing to fix and the reader is owed one place to start. A repeat's count is *not*
  a written length and is not held to 65535: `[v; N]` is one value and one length,
  and codegen fills the array with a loop, so the assembler is handed one store
  rather than a node per element. That holds for `llvm`, the alternate backend, too:
  it once kept the 65535 bound and refused an over-long array by name, and the
  ceiling turned out to be its own text rather than `clang`'s — the copy of an array
  value out of the temporary a repeat fills was a `load` of the whole aggregate, which
  X86 instruction selection expands into one access per element. A wide aggregate is
  copied as bytes now, so all three large-repeat cases pass on both encoders. A
  repeat's count is held to `busty_store::MAX_REPEAT_LEN`,
  1048576 — `conformance/corpus/arrays/large_byte_repeat.rs` is a 524288-element
  byte repeat whose elements read back at both ends, in the middle and in a full
  sum, `conformance/corpus/arrays/large_i64_repeat.rs` is 100000 eight-byte
  elements, and
  `refusals/array_too_long_by_one.rs` walks one past 1048576 — and the array a
  repeat builds is not measured again as a laid-out list, so `a.len()` and
  `let b = a` on one are accepted too. A count is not the ceiling that matters,
  though: a repeat *frames* `count * size_of(elem)` bytes, and the native backend
  reserves four times an array value's bytes in one `i32` frame — measured from the
  emitted prologue, 4.00x, a 1 MiB array framing 4,195,696 bytes. So a repeat's
  bytes are held to `busty_store::MAX_REPEAT_BYTES`, 1048576: the accepted side is
  `conformance/corpus/arrays/repeat_bytes_at_bound.rs` (`[0u8; 1048576]`, exactly
  the ceiling, a 4 MiB frame that runs), the first refused side is
  `conformance/corpus/arrays/repeat_bytes_over_bound.rs` (`[0u16; 524289]`, two
  bytes past it, rustc runs it), and the shape that made the byte bound necessary —
  a 520-byte `Copy` struct repeated 1048576 times, 545 MB of array — is the pin
  `refusals/repeat_bytes_too_large.rs`. Several large repeats in one frame add up,
  and what catches that is the *frame* bound: `native::lower`'s `MAX_FRAME_BYTES`
  (5 MiB of a default 8 MiB stack, leaving three for the caller chain) refuses a
  function whose whole frame is past what a stack holds, where each array on its own
  was inside the byte ceiling — three 1 MiB repeats in one function are refused by
  name at 6,293,280 bytes. Two of them now compile and run:
  `conformance/corpus/arrays/frame_over_budget.rs` was a refusal `rustc` does not make
  (rustc frames the same two arrays at 2 MiB and runs them), a deliberate surface loss
  while this build framed an array value at 4.00x its bytes *and* a temporary for the
  copy out of the repeat, and the copy is bytes now (`copies_as_bytes` in
  `busty-codegen`), so the two-array shape frames under the bound and the case is a
  `pass` row. The aggregate measure above is the one this
  written bound is still exercised against; a 1M-element shape of each refused kind
  was measured to assemble in 0.25 s on the native backend, so a wave that
  re-measures the written bound — and this paragraph with it — is planned rather
  than shipped. What a *literal* pays and the others do not is the front end's cost
  on a very long single
  line, which is this build's and not the bound's: a 4096-element literal on one line
  takes 2.8 s and laid out one element per line it takes 80 ms, so a generated table
  belongs one element per line. Within the bound codegen's cost does not grow with
  the length: the array is filled element by element into its stack slot, a repeat in
  a loop. A `&[T]` is a field the same way a `&str` is: the two words `{ptr, i64}`
  are `size_of`'s 16 for a slice already, the length is the second word a place
  reads, and the lifetime is erased with every other one (`p53_lifetimes`), so
  `struct S<'a> { r: &'a [u8] }` stores and reads its slice like any other field —
  `memchr`'s `enum Imp<'a> { Borrowed(&'a [u8]) }` is the shape, and
  `conformance/corpus/slice/field_slice.rs` pins the length surviving a store into
  a struct, an enum and an array, a write through a `&mut [u8]` field, and a
  subslice read back out. A slice as a *return* type is still refused with the
  other reference returns.
- **`for` and `[v; N]` name what they refuse.** The loop's binding is `&T` for a
  struct element, exactly as rustc's is, so `for p in &ps { p.x = 1 }` is the same
  `E0594` here. A scalar element has no `&T` type in this build, so its binding is
  a *copy* and it is immutable: `for x in &a { println!("{}", x) }` and
  `total + x` read the same value rustc reads. Everywhere else the copy is a
  silent acceptance — a shape rustc refuses that this build compiles — because
  there is no `&i32` here to be the type of the binding: `if x == 2` is rustc's
  `E0277`, `take(x)` passed to an `i32` parameter (`fn take(n: i32)`) and
  `let y: i32 = x` are rustc's `E0308`, and an assignment to the binding is
  refused by both under different codes (`E0384` here, `E0308` in rustc, because
  rustc refuses a type mismatch and this build a write to an immutable binding).
  None of them is a program whose *output* differs: they are programs one
  compiler builds and the other does not. `for x in arr` over an array by value is refused here
  (`refusals/for_over_array_value.rs`) as is a `for` over a `&mut [T]`
  (`refusals/for_over_mut_slice.rs`). `[v; N]` needs `Copy` — rustc's `E0277` —
  and no struct in this build derives it, so a struct repeat is refused with
  rustc's code; a repeat of a scalar is the supported form.
- **Indexing shapes this build does not carry.** A `for` over a `RangeFrom` or a
  `RangeTo` (`for i in n..`), a `for` over a range *value* (`let r = 0..3; for i in
  r`) and an index into a temporary
  (`[1, 2, 3][0]`) are refused by name where rustc accepts them; an assignment to
  a field of an indexed value (`ps[0].x = 5`) is refused the same way
  (`refusals/indexed_field_assign.rs`), because a place here projects through
  fields and arrays, not through both at once, and a *borrow* of an element
  (`&ps[0]`, `&mut a[0]`) is refused the same way
  (`refusals/borrow_of_indexed_place.rs`) where rustc reads the element through
  the borrow: borrow the array and index through the slice instead. An empty
  array literal (`[]`, `&[]`) takes its element from the position that names it —
  a `let` annotation, a `[T; 0]` or `&[T]` parameter, a struct field, a turbofish
  or a return type (`p70_empty_array_literal`) — and one with no type anywhere is
  refused by name, as rustc refuses it with `E0282`
  (`refusals/empty_array_without_type.rs`). A range
  *value* is carried since `core::ops` declares the six range structs, `Bound<T>`
  and the `RangeBounds<T>` trait with its `start_bound`/`end_bound` impls (a
  generic function bounded by `RangeBounds<usize>` takes every form, and the
  bound's argument settles an unsuffixed literal's element type the way rustc's
  inference does); the reading that is still refused is iterating one, because a
  `for` here is the lowering and not a call through `IntoIterator`.
  **`RangeInclusive` carries rustc's value methods too**: `start`/`end` answer
  `&T`, `is_empty` is rustc's `!(start <= end)` — not `start > end`, which differs
  for a NaN — `contains(&T)` is `!is_empty() && start <= *item && *item <= end`,
  and the type is `Clone` under `T: Clone`
  (`core_ops_range_inclusive_value`, `core_ops_range_inclusive_narrow`). The bound
  is `PartialOrd + Copy` where rustc's `contains` is generic over the item type
  as well, so a `RangeInclusive<String>` is refused at the borrow rather than
  compared, and `into_inner` is **absent**: its return is `(T, T)`, and a tuple of
  a generic parameter comes back from an inherent method here unsubstituted, so
  declaring it would be a method that type-checks and answers the wrong type; a
  call to one is refused by its own name.
  A borrow of an *unsuffixed* literal (`twice(&v)` for `let v = 7`, and
  `(1..=3).contains(&2)`) is settled by the reference's expected type, which is
  what makes those spellings compile (`borrow_settled_by_expected`); where both
  sides are still open, rustc's fallback decides, as it would at the end of the
  body. A non-`Copy`
  struct read out of an
  array (`let p = ps[0]`) is a *copy* here where rustc's `E0508` refuses to move
  one out, and an index or a range bound that is not `usize` (for one, `a[k]` or `&s[0..k]` with
  `k: i32`) reports `E0308` where rustc reports `E0277`, so a refusal row cannot
  carry rustc's code for it.
- **Optimisation and codegen shape.** Every item is one module assembled by a
  system `llc`, so `-C opt-level` reaches LLVM and nothing above it. Programs
  whose result depends on optimiser behaviour (uninitialised reads, pointer
  provenance) cannot arise: this language has no pointers beyond a `&T` to a
  declared type.
- **Moves and the borrow checker.** A whole-value use of a struct or an enum moves
  it, and a second use is rustc's `E0382` (`refusals/use_after_move.rs`): including
  a borrowed method receiver (`p.get()` after `p` moved), a write into a moved
  value, and a value moved again on the next turn of a loop, which rustc reports as
  a move "in a previous iteration". A `Box<dyn Trait>` is the same rule — it owns
  its allocation, so moving it consumes the binding and a later borrow of it,
  `b.show()` after `let c = b;`, is `E0382` too
  (`refusals/dyn_use_after_move.rs`). A reassignment puts a value back, a move in a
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
  rustc's `E0072` here too (`refusals/recursive_type.rs`). A reference field is
  accepted — with its lifetime written or without it (`p53_lifetimes`), because the
  lifetime is erased and the field is a pointer this build stores — so a list or a
  tree built from `&` is a shape this layer compiles and never checks.

- **Traits, associated types, and what a generic body promises.** A trait declares
  `type Buffer;` with bounds (`type Buffer: Show + 'static;`), an impl binds it
  (`type Buffer = Buf;`), and a use is `Self::Buffer`, `T::Buffer` or the qualified
  `<T as Sealed>::Buffer`. An impl owes a binding for each type its trait declares
  (`E0046`), may bind none it does not (`E0437`), an unknown projection is `E0220`,
  two bounds declaring one name is `E0221`, and a binding that does not satisfy the
  declaration's bound is `E0277`. A supertrait is an obligation on the impl
  (`E0277`), and `T: Sub` reaches `Super`'s associated type through it, which is
  what makes the sealed pattern — `trait Sealed: Copy { type Buffer; }` behind a
  private module, `trait Integer: private::Sealed` in front — writable. Those
  obligations are checked once the whole crate is read, so the `impl` that answers
  one may be written above or below the impl that owes it — unless the block that
  owes it binds nothing of its own and *names* a type from another impl's binding,
  which is the order refused below. Six divergences follow.
  - **A generic body is checked at each instantiation, not at its definition**, so
    `T::Buffer` there is the type the instantiation's impl binds. A body that is
    only ever instantiated with a type whose binding supports the operation
    compiles here where rustc refuses the body against the opaque projection —
    exactly the rule this build already applies to every other operation on a
    parameter (`fn plus<T>(x: T) -> i64 { x + 1 }` compiles here too, and rustc's
    `E0369` is what the corpus does not exercise). A body is compiled, and
    measured against rustc's bytes, only for the instantiations a program uses.
  - **`Copy`, `Send`, `Sync`, `Sized` and `Unpin` are accepted as bounds and not
    checked**, on a parameter, on an associated type and after a trait's colon.
    They are markers rustc's compiler decides from a type's shape and this build has
    no `Copy` trait to consult; refusing them would refuse `trait Sealed: Copy` and
    every generic item a published crate writes. What a `Copy` bound promises is
    enforced where it is testable here — a body that copies a value which owns
    something is refused by the move rules at the instantiation. A marker is read
    in two places, and nowhere else: coherence, where the name is recorded on the
    parameter and decides two impls for a subject that is the parameter itself, and
    the candidate query that a method call and an associated-type binding run
    through (`bounds_hold`). `Copy` is answered from the crate's own `impl Copy`
    blocks and `#[derive(Copy)]`, which is rustc's question, so
    `impl<T: Copy> Show for T` beside `impl Show for A` is accepted when `A`
    declares no `Copy` and is `E0119` when it does — the same verdict rustc gives
    (`conformance/corpus/items/assoc_type_marker_plain_type.rs`,
    `conformance/corpus/errors/assoc_type_marker_derived_conflict.rs`). A marker
    that meets *another* impl's parameter is a conflict rather than a distinction:
    nothing here proves the type that parameter stands for is not one the marker
    admits, so `impl<A, B: Copy> Show for Pair<A, B>` beside `impl<X> Show for
    Pair<X, X>` is `E0119` in both compilers. `Send` and `Sync` are declared as
    well as accepted: both live at `core::marker`, a crate reaches them bare, through
    `core::marker::…` or through `std::marker::…`, and `unsafe impl Send for X {}`
    binds (`p44_auto_traits`). The declaration is the whole of it — this build has
    one thread of control, so nothing can break the promise and nothing could check
    it — and both spellings of the mistake run the way rustc's do: the safe
    spelling `impl Send for X {}` is `E0200` (`refusals/safe_impl_of_auto_trait.rs`)
    and `unsafe impl Clone for X` is `E0199`
    (`refusals/unsafe_impl_of_safe_trait.rs`), because `unsafe` is a promise about
    a trait whose invariants the compiler cannot check and no other trait makes
    one.
  - **`'static` on an associated type is checked, not assumed.** The check walks the
    binding's fields for a reference, and stops only at a type that contains itself.
    A struct holding one is `E0277` on the binding; a binding that *is* a reference
    is refused by name (`conformance/corpus/items/assoc_type_static_refused.rs`),
    including `&'static i64`, which keeps the promise rustc reads but is a lifetime
    this build cannot name; and a binding that is a parameter is `E0277` here
    (rustc's `E0310`), because what the argument carries is not in the template the
    walk reads. A `struct S { r: &i64 }` is itself accepted here (rustc's
    `E0106`), which is why the bound cannot be waved through.
  - **An impl's associated types are read where the block is read.** `impl
    private::Sealed for u8 { type Buffer = Buf; }` may be written above or below the
    `impl Encode for u8` whose method signature names `Self::Buffer`, but an impl
    that *binds nothing* names a type from another impl, and that one has to be
    written first: `conformance/corpus/items/assoc_type_binding_later.rs` is the
    order this build refuses by name (`BUSTY002`), where rustc accepts either.
    `Self::Buffer` reads the trait the block implements and its supertraits first,
    so a type that implements two traits declaring one name is ambiguous only when
    the block's own chain is (`conformance/corpus/items/assoc_type_self_signature.rs`).
  - Generic associated types (`type Buffer<T>;`,
    `conformance/corpus/items/assoc_type_gat.rs`), associated-type defaults
    (`type Buffer = i64;`, which rustc refuses as unstable) and an associated type
    in an inherent `impl` are refused by name (`BUSTY002`). So is a **field whose
    type is an associated type** (`struct Holder<T: Sealed> { b: T::Buffer }`,
    `conformance/corpus/items/assoc_type_field.rs`): its layout exists only at an
    instantiation and this build reads a template's field types once.
  - **A supertrait has to be a trait.** `trait Sealed: Copy` is accepted because a
    marker is; `trait Sealed: private::Sealed` resolves; `trait Sealed: Send + Sync +
    'static` is refused by name (`BUSTY002`), because `'static` in the supertrait
    position is a lifetime bound and this build has no lifetimes, where rustc accepts
    it.
  - A bound on an associated type resolves a trait by path, so `type Buffer:
    private::Show;` works. A marker is read by name: bare (`T: Copy`) and by its
    `std::marker` or `core::marker` path, matched as written: a name a `use`
    introduces is not followed, so `use std::marker::Copy as C; T: C` and
    `use core::marker; fn f<T: marker::Copy>()` are both `E0405`, where rustc
    accepts them.
  - **`impl Trait` in parameter position is an anonymous type parameter.**
    `fn f(g: impl FnOnce(&mut Formatter) -> fmt::Result)` is lowered to
    `fn f<T: FnOnce(&mut Formatter) -> fmt::Result>(g: T)` — the bars are appended
    after the written parameters, so the caller infers each one from its argument
    and the body calls through the bound exactly as it does for a written
    parameter (`p45_impl_trait_params`, `conformance/corpus/items/impl_trait_param.rs`).
    Every limit that follows is the limit on a written parameter, not a second
    one: a bar on a trait this build does not carry is `E0405`
    (`impl Iterator<Item = i64>` and `impl From<i64>` name no trait here, as
    `T: Iterator` does not), a bar whose argument type fails its bound is `E0277`
    (`&str: Display` is not satisfied here either), and a marker bar (`impl Copy`)
    is accepted and unchecked like its written form. Three shapes are refused *by
    name* (`BUSTY002`) where rustc accepts them: a bar behind a reference
    (`x: &impl Display`, which is the reference rule and not this one), a bar on
    a method — inherent or in a trait, where rustc's `impl Trait` makes the method
    generic and this build instantiates only the impl's own parameters
    (`refusals/generic_method.rs`) — and a bar with an associated-type binding in
    its path (`impl Iterator<Item = i64>`), which is `E0405` on the trait's name
    rather than a refusal because the `Item = i64` half is never read: a bound's
    path arguments are dropped here, exactly as they are on a written parameter.
    `impl Trait` in *return* position stays refused by name
    (`refusals/impl_trait_return.rs`): the hidden type would have to be named at
    every call site. One divergence: an explicit `f::<i64>(g)` writing the
    anonymous parameter is `E0107` in rustc and is read as an ordinary argument
    here, so it reports the argument's own type mismatch (`E0308`) instead.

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
  A glob import (`use path::*`) brings a module's visible names — items, submodules
  and, for an `enum`, its variants — into the scope that writes it, and rustc's
  shadowing rules are kept: an item declared there and an explicit `use` both beat a
  glob, a glob of the same thing twice is one binding, and two globs that bring
  different targets under one name are rustc's `E0659` *where the name is used* and
  nowhere else. A `use` written inside a function body belongs to that block, which
  is where its names come into scope and where they go out of it.
  What is *not* implemented, each refused by name
  under `BUSTY002` rather than resolved wrongly: importing an enum variant by name
  (`use E::V`), `pub(in path)`, `#[path]` on a `mod`
  (which moves the file the module is read from), an item of `core`/`std` the floor
  has not built yet (`use core::mem::MaybeUninit;`, refused with the full path — and
  when the floor refuses a name whose *cause* this build can state, the sentence
  carries that clause, as `core::borrow::Borrow` does at its import and at an `impl`
  header: `NOT_BUILT_REASONS` in `busty-resolve` is a `(path, why)` table that can
  only add to a refusal the floor already makes, and each row is pinned by a case
  whose `phrase` is the clause), an
  attribute this build cannot honour (`#[no_mangle]`, `#[repr(packed)]`,
  `#[global_allocator]`, and every name nobody classified), and a macro path that
  starts with `::` (`::println!("x")`, which rustc answers with `E0433` because it
  names an external crate). Attributes are judged one at a time and the rule is what
  each decides: `#[repr(C)]`/`#[repr(transparent)]` on a struct are honoured (its
  fields are laid out in declaration order with their natural alignment, which is
  C's layout), a lint level, `#[inline]`, `#[doc]`, `#[rustfmt::skip]`,
  `#[must_use]`, `#[deprecated]` and the test metadata are accepted and reported as
  warnings naming what they decided that this build does not — once per reason per
  crate, since one namespace attribute on twenty traits is one decision and not
  twenty lines of stderr — and `#[cfg]`/
  `#[cfg_attr]` are *evaluated* against the target's cfgs (`unix`,
  `target_pointer_width = "64"`, …) plus every `--cfg` the invocation passes (so
  cargo's `feature = "…"` gates select the same items rustc selects). An attribute
  on a `mod` or on a `use` is judged the same way and says out loud that it decided
  nothing here. The one namespace attribute is `#[diagnostic::on_unimplemented(
  message = …, label = …, note = …)]`: on a trait declaration its payload is read,
  decoded and validated against that trait's own parameters — every `{…}` is `Self`
  or one of them, `{{`/`}}` are literal braces, no positional argument or format
  specifier — and it is **applied at a call**: a call whose argument breaks a bound
  on that trait prints the `message` with `{Self}` and each declared parameter
  filled, its `label` as the primary label and each `note` below, where a trait
  without one prints this build's generic sentence. The other obligation sites —
  an `impl` header that omits a bound the trait declares, and a bound whose
  associated type does not settle — still print the generic sentence. A member of the `diagnostic` namespace that is not that
  attribute, a payload outside the grammar, the attribute on an item that is not a
  trait, and the bare `#[diagnostic]` are each refused by name under `BUSTY002`
  where rustc only warns and compiles. `use core::…` and `use std::…` resolve against the modules the
  compiler ships (`core::fmt`, `core::mem`, `std::io`, … — the floor is a table in
  `busty-resolve`, composed with the `core`/`std` sources the driver splices beside
  the crate root): a module in that table resolves, and an item inside it is refused
  under `BUSTY002` until the phase that implements it registers it. An import from a
  crate this build does not ship is refused by name (`use serde::Serialize;`), and a
  global path is an unresolved import (`use ::std::fmt;` is `E0432`, because a
  global path names a crate this build does not read). A path *through* one of those
  modules in expression or type position — `std::process::exit(0)` — finds the module
  and then fails as a name it does not have (`E0425`), which is less informative than
  the `use` refusal and than rustc's own answer; that is the divergence the metadata
  reader closes. One acceptance is a divergence the other way: a crate that declares
  its own `core` or `std` module is refused (`E0428`), where rustc allows it, because
  the library is spliced beside the crate root and that name is taken. A `mod` nested
  more than 64 levels deep is
  refused under `BUSTY002` where rustc builds it: the crate root is level 0, every
  file a `mod` loads adds a level, and every inline `mod` adds one too. It is a depth
  and not a count: seventy modules beside the root build, a chain of 65 files builds
  and a 66th file in the chain is refused, and a chain wrapped in one inline `mod`
  per file builds at 33 files and is refused at 34.

  A header attribute that decides nothing is accepted, and the build says so out
  loud on stderr rather than dropping it: `#![allow(…)` and its lint-level
  siblings (this build has no lint levels), `#![doc(…)` (documentation), and
  `#![feature(…)` (no gating). `#![no_std]` is the one that diverges in the
  permissive direction: this build's prelude is present in every crate — `Vec`,
  `String` and `println!` are builtins here, not `std` items — so there is nothing
  for it to remove and a `no_std` program that reaches for one of them compiles
  here where rustc answers `E0433`. It is accepted and warned about for that
  reason, not honoured.
  `crates/busty-driver/tests/module_depth.rs` builds each of those four facts, so the
  bound cannot move silently.
- **The file surface, and where it stops.** `std` is not read from a sysroot here:
  a synthesised `pub mod std` is spliced in front of the crate root's items
  (`crates/busty-driver/src/prelude.rs`), written in the Rust this front end
  reads, so `use std::fs::File` and `std::fs::read_dir(...)` resolve as ordinary
  paths and the types are ordinary ADTs over the generic machinery `p28_generics`
  pins. The routines that need the kernel are declared with stub bodies and
  carry an intrinsic id the backend lowers to `open`/`read`/`write`/`lseek`/
  `stat`/`mkdir`/`unlink`/`opendir`/`readdir`. What that surface *is*:
  `fs::{metadata, create_dir, create_dir_all, remove_dir, remove_dir_all,
  remove_file, write, read_dir}`, `File::{open, create}`, `Read::read`,
  `Write::write`, `Seek::seek` with `SeekFrom::{Start, End, Current}`,
  `Metadata::{len, is_file, is_dir}`, `DirEntry::file_name`,
  `io::{Error, ErrorKind, Utf8Error}`, `str::from_utf8`, `Result`/`Option` as
  real enums, and `?` on a `Result<T, io::Error>`. `p48_fs_dirs` is the directory
  half of that: the three directory calls, the `errno` and `ErrorKind` each
  failure answers with, and the text `{}` prints for it.
  What it is **not**, each absent rather than approximated:
  - **`fs::read` and `read_to_string`.** Neither is declared: the file surface
    here is the four calls a program reaches for, and both routines would be new
    prelude source rather than a language gap (a `Vec<u8>` and a `String` are both
    types this build has now). A file is read into a `[u8; N]` through
    `File::read` and printed through `str::from_utf8`.
  - **`fs::*` take a `&str`, not a `Path`.** `Path`, `PathBuf`, `OsString` and
    `OsStr` exist now (`p42_path_ffi`), but the file surface predates them and
    was not widened: a path argument is still the bytes of a `&str`, `fs::*`
    still take `&str` rather than `impl AsRef<Path>`, `DirEntry::path` still does
    not exist, and `file_name` returns `&str` where rustc returns an `OsString`.
  - **`From` on the error type.** `?` requires the body's own error type to be
    the operand's, and a conversion is `E0277` rather than a call to `From`.
  - **The prelude's bare names, and what backs them.** `Option`, `Some`, `None`,
    `Result`, `Ok`, `Err` and `String` resolve without an import, as rustc's
    prelude brings them in. `Some`/`None` and `Ok`/`Err` are read at the expected
    type, which is what tells `core::fmt::Result`'s `Ok(())` from the prelude
    `Result`'s inside a `fmt` method. `use std::result::Result;` works and names
    the same enum; `use std::string::String;` does not — see the strings note.
  - **`Drop for File`.** A `File` is a descriptor and closing one is the
    process's exit; nothing closes it early. A `ReadDir`'s descriptor does go
    back: dropping the value runs one `closedir`, so a walk that ended, was
    broken out of, was left half-read, or never started costs no descriptor that
    outlives it. `fs::remove_dir_all` reads one directory at a time for the same
    reason — a walk still open while its children are removed is one descriptor
    per level of depth.
  - **The `Iterator` trait.** A `ReadDir` is walked by a `for` loop, which is
    lowered directly to one entry per turn; `.next()` on it does not exist, so
    the loop binds `Result<DirEntry, io::Error>` and `?` is how a program gets
    the entry out. `.` and `..` are skipped, which is `read_dir`'s own contract.
  - **`str::from_utf8` validates exactly what rustc validates.** A lead byte
    decides the width of the sequence and the range its second byte must fall in
    (`E0` needs `A0..=BF`, `ED` needs `80..=9F`, `F0` needs `90..=BF`, `F4` needs
    `80..=8F`, every other lead `80..=BF`), so an overlong form, a surrogate half
    and a scalar past `U+10FFFF` are refused exactly where rustc refuses them.
    `valid_up_to` is the offset of the first byte of the sequence that failed, and
    `error_len` is `Some(n)` for a sequence whose `n`th byte is the first that
    cannot belong to it — the pair rule is checked before the third byte is read,
    as rustc does — and `None` for a string cut off inside a sequence that was
    well-formed so far. `conformance/corpus/str/str_from_utf8_validation.rs` is
    the table.
  - **`Error` carries a kind and an `errno`.** `io::Error::kind` maps `errno`
    (`ENOENT`, `EACCES`, `EEXIST`, `EISDIR`, `ENOTDIR`, `EINVAL`, `ENOTEMPTY`,
    anything else is `Other`), and `raw_os_error` answers the number itself —
    `None`, as rustc's does, for an error this build synthesised rather than one
    the kernel raised (a failed `parse`, whose `errno` slot is `0`). `Display`
    prints rustc's rendering, the C library's `strerror` text and then
    ` (os error N)`, so `No such file or directory (os error 2)` is the same
    bytes under both compilers; an error with no `errno` prints the kind's own
    name (`entity not found`), which is the one rendering that is this build's
    rather than rustc's. There is still no `source` and no `Error::new`, so a
    program cannot make an `io::Error` of its own to print.
  - **`remove_dir_all` stops at the first error.** rustc keeps removing and
    reports the error it met first; here the walk returns that error and leaves
    the rest of the tree in place, which is strictly less removed and never more.
    Symlinks are followed rather than removed as links, and the `/`-rooted guard
    rustc applies to `remove_dir_all` is not one this build applies.
  - **`ErrorKind` is an ordinary enum.** rustc's is `#[non_exhaustive]`, so a
    `match` over it needs a `_` arm there and does not here. A program that
    writes the `_` arm anyway builds under both.
  - **`&str` has three methods of its own.** `len`, `split(char)` and `parse`
    are built in; `is_empty`, `starts_with`, `trim` and `to_string` are not, so
    those are `E0599` where rustc has them. A `char` pattern is the pattern its
    own encoding spells, one byte or four: `text.starts_with('é')`,
    `text.contains('€')`, `text.find('😀')` and `text.strip_prefix('é')` compare
    that byte sequence, and a lead byte never appears inside another scalar. There is still no `PartialEq` for
    `&str`, so two `&str`s cannot be compared with `==` — `Option<&str>` can,
    because the `Option` comparison is the one shape this build lowers.
  - **`fs::write` takes `&[u8]`.** rustc's parameter is `impl AsRef<[u8]>`, so a
    `&str` literal writes without a cast there and needs `as_bytes()` here.
  - **Paths are truncated at 4095 bytes, not refused.** A path argument is
    copied into a `PATH_MAX` buffer under a clamped length, so a longer one is
    cut to fit and the kernel answers `ENOENT` for the shortened name; rustc
    refuses the same call only when the path is long enough for its own
    `PATH_MAX` check to fire, and truncates nothing.
  - **`println!` of a directory entry's order and name.** The listing's *order*
    is the filesystem's, so `p32_io_fs` prints how many entries it found rather
    than their names: a comparison of two runs that print an unordered list
    would be comparing the directory's hashing, not the compiler. The name
    itself is also unprintable across the two: `file_name` returns a `&str`
    here and an `OsString` in rustc, which has no `Display`, so no single
    program both compilers build can print one. `DirEntry::file_name` is
    therefore declared and exercised by no case in this corpus — a gap held by
    review, not by the rig.
  - **One fixed scratch path.** `p32_io_fs` uses `/tmp/busty-io-fs-corpus` and
    clears it at the start, so the two binaries the rig runs must not overlap in
    time (they do not: it runs them one after the other). Two of these rigs
    running at once on one host would share that directory.

- **`!` is nameable, and a block that cannot return has it.** `process::exit`
  answers `!`, so `fn f() -> String { if c { return s } process::exit(1); }` types —
  that is how a build script ends most of its functions — and so does
  `let n: i64 = if c { 5 } else { process::exit(2) };`. A `!`-typed expression
  coerces to whatever the position expects, which is rustc's rule; `p49_build_script_glue`
  prints through both shapes and `conformance/corpus/process/env_var.rs` exits
  through one. Before this, a body ending in `process::exit` was `E0308 expected
  String, found ()` for a program rustc builds.
- **A `const` declared inside a block is a typed `let`.** rustc folds the value at
  compile time; this build reads it where it is written, which differs only in
  *when* the value is computed, and a constant expression has nothing to compute
  twice. Every other item written in a block is still refused by name. A `const`
  in a block needs its type annotation, which rustc requires too.

- **`std::process`, and the one thing it needs to say about safety.** A build
  script's characteristic program is: spawn `$RUSTC --version`, read stdout, split
  it on dots, parse a number out of it, print `cargo:rustc-cfg` lines. `p38_build_script`
  is that program and `conformance/corpus/process/` and `conformance/corpus/str/`
  are its pieces, each built twice and compared byte for byte. What the surface is:
  `Command::{new, arg, args, env, output}`, `Output::{status, stdout, stderr}`,
  `ExitStatus::{code, success}`, `str::split(char)` returning a `Split` whose
  `next()` answers `Option<&str>` and which a `for` loop walks, `str::parse` for the
  ten integer widths, `?` on an `Option`, `Option<T> == Option<T>` where `T` is a
  number, a `bool`, a `char` or a `&str`, `Option::{unwrap, unwrap_or,
  unwrap_or_else}`, `Result::ok`, and `process::exit` typed `!` — a body may end
  with it and still answer a value (`p49_build_script_glue`'s `fail`).

  `Command::args` takes `I: IntoIterator<Item = OsString>` and consumes it, where
  rustc's bound is `S: AsRef<OsStr>` and admits a borrowed slice of `&str` as well.
  This build lays a `&str` out as a 16-byte pair and an `OsString` as the 24-byte
  string inside it, and has no `AsRef` dispatch to read an item with, so the owned
  form is the one it declares and a `&[&str]` is refused rather than answered with
  the wrong stride; `p38_build_script` passes a `Vec<OsString>`, which both
  compilers accept. The argument strings are not copied: the description holds their
  addresses, so the vector is deliberately not released.

  **What a spawned process inherits, and what this build can and cannot say about
  it.** `output()` runs the child with `execvp` after a `fork`: it inherits the
  caller's environment and the caller's own rights, and its stdin is `/dev/null`
  exactly as `std`'s `output` does — the compiler neither sandboxes it nor asks
  permission, and a build script is code the user chose to run. Anything set through `Command::env` is
  applied with `setenv` in the child before the `exec`, so it replaces an inherited
  value of that name and joins the rest. This build has no unwinding, so **a spawn
  that fails is not an `Err`**: the failure happens in the forked child, the only
  report it can make is its own exit status, so a program that is not there — or a
  file that is not executable — ends the child with status 127 and empty streams,
  and `output()` answers `Ok` with that status. rustc answers `Err(ENOENT)` and the
  caller never sees a child at all, so there is no status there to read. A build
  script that tests `output().is_ok()` therefore passes here where rustc fails, and
  one that only reads the exit code sees 127 against rustc's panic on the `Err`. A
  `fork` or a `pipe` that fails in the parent *is* an `Err`, with `io::Error`'s kind
  from `errno`.

  **An argument with a NUL byte in it** behaves the same way in the other
  direction: rustc refuses the call with `InvalidInput` and no child exists, and here
  the word is cut at its NUL and the child runs, because each argument is copied to a
  C string. A program that passes a path it built itself cannot hit this; one that
  passes bytes from elsewhere can.

  The rest of the surface is bounded in the ways the corpus README names elsewhere:

  - **`spawn` is the one `Command` method refused.** rustc hands back a `Child`
    that is waited on, written to and dropped; this build has no such type, so
    `spawn` is refused under `BUSTY002` by name (`refusals/command_spawn.rs`)
    rather than reported missing. `status`, `stdin`, `stdout` and `stderr` do
    exist (`p42_path_ffi`): `status` runs the child and waits, `stdin`/`stdout`/
    `stderr` take a `Stdio` whose `null` and `inherit` behave as rustc's, and what
    `piped` under `status` does instead is named among the divergences below.
    `env` and `env_remove` decide the child's environment. There are no signals,
    no timeouts and no `kill`; a child that outlives the program is the process
    table's business, as with `std`.
  - **Both streams are drained before the child is reaped**, through `poll`, so a
    child writing more than a pipe buffer to stderr cannot block a parent reading
    stdout. The buffers grow by doubling and are the `Vec<u8>` fields `Output`
    carries.
  - **A program with more than 64 arguments, or more than 16 `env` pairs, keeps
    the ones that fitted.** The child's description is one fixed block and its
    bounds are `MAX_ARGS` and `MAX_ENV` in `crates/busty-codegen/src/os.rs`, named
    here as `MAX_ARRAY_LEN` is.
  - **`str::split` takes any `char` as its separator**, a literal or a value
    computed at run time: the walk compares the scalar's own UTF-8 bytes at each
    step, so `"aéb".split('é')` is two parts rather than three, and a lead byte can
    never match inside another scalar because a `&str` here is always well-formed.
    It is a method on `&str` *and* on a `String` that is a place (the view, which
    is what rustc's `Deref` gives it), read either with `next()` or as a `for` head
    — `for part in text.split('.')` is a loop over `Split`, bound to `&str`
    (`p49_build_script_glue`), and `p_str_split_wider_separator` is the wide and
    computed cases (`refusals/split_wide_separator.rs` retired into it).
  - **`str::parse` takes its width from the expectation**, the way an unsuffixed
    literal does, so `let n: u32 = s.parse().unwrap()` and `fn f() -> Option<u32>`
    both work and `"1".parse::<u32>()` is refused (`refusals/parse_turbofish.rs`).
    A `parse` that nothing settles is rustc's `E0284`, not a silent `i32`
    (`conformance/corpus/errors/parse_without_width.rs`), because `FromStr`'s
    parameter has no fallback: falling back to `i32` would build a program rustc
    refuses. The widths are the ten integers: a `parse` whose expectation is a
    float is refused (`f64: FromStr` exists in rustc, and the decimal walk here is
    an integer's), so the diagnostic on that program is a type mismatch rather
    than a name. A leading `+` or `-` is read, a `-` on an unsigned width is an `Err`, and the
    digits are checked against the width's own limit, so `"4294967296".parse::<u32>`
    is `Err` and `"4294967295"` is not.
  - **`env::var` answers rustc's `Result<String, VarError>`.** Both variants are
    rustc's, spelled `NotPresent` and `NotUnicode`, with `Display`
    (`environment variable not found`), `Debug` (`NotPresent`), `PartialEq` and
    `Clone`; `p49_build_script_glue` and `conformance/corpus/process/env_var.rs`
    print all of them. One divergence, and `var` cannot reach it: every
    `OsString` here is UTF-8, so `NotUnicode` is never answered, and a payload
    cannot be bound through a `&` — which is what an enum's trait impls get — so
    those four impls render that variant's payload as `..`. A program that writes
    `VarError::NotUnicode(..)` by hand sees it; one that calls `var` cannot.
    `env::var_os` is unchanged: `Option<OsString>`, "not set" told apart from "set
    to nothing", and `to_str` always `Some` (see the path divergence below).
  - **`env::args` answers a `Vec<String>`, not rustc's `Args`.** This build hands no
    iterator type of its own out, so it materialises the list the way `args_os`
    does; a `for` loop binds a `String` in both compilers, which is what
    `conformance/corpus/process/env_args_cwd.rs` relies on. Each word is copied out
    of the C runtime's argument table (an `OsString` here owns its text, and its
    release is a `free`, so `args_os` cannot hand out the table's own pointers).
    `env::current_dir` is rustc's signature and rustc's answer: `getcwd`'s bytes
    as a `PathBuf` the caller owns, and `errno`'s own `io::Error` when it fails.

  **`std::thread` is real threads, with four bounds this build does not have.**
  `spawn` copies the closure's environment onto the heap — the closure value is a
  shim and the *address* of the frame it was built in, and that frame is gone by
  the time the thread runs — then hands both to `pthread_create` with a start
  routine written per spawning function, since the shim's signature is only known
  at the instantiation. `join` waits, reads the value out of its slot and gives the
  three blocks back; `sleep` is one `nanosleep`, and `available_parallelism` is
  `sysconf(_SC_NPROCESSORS_ONLN)` as rustc's `io::Result<NonZeroUsize>`.
  `conformance/corpus/thread/spawn_join.rs` runs all four, and its `main`/`child`
  order is what a `spawn` that called the closure inline could not print.
  What is *not* rustc's:
  - **No `Send`/`Sync` bound.** `F: Fn() -> T` is the whole bound, so a program
    that hands an `Rc` to two threads — which rustc refuses as a data race — is
    accepted here and is a race at run time. Plain data behaves as rustc's does.
  - **`Fn`, not `FnOnce`.** The body is called through a shared reference to the
    copied environment, so a closure that moves a capture out is `E0525`, where
    rustc accepts it.
  - **A panicking thread ends the process**, as everywhere above; `join`'s error
    arm is unreachable and its type is `thread::JoinError`, not
    `Box<dyn Any + Send>`, because there is no `Any` here to carry a payload.
  - **A handle dropped without `join` is not waited on** (rustc detaches too), and
    its three blocks are never given back: the thread finishes, the memory stays.

- **Strings are built in, and bounded.** `String` is a type of this compiler's own,
  laid out as the three words a `Vec<u8>` is — a buffer, a length and a capacity —
  over the same allocator, and not a row of `std` read from metadata. The methods
  are the compiler's: `String::new`, `String::from(&str)`, `push_str`, `push`
  (a `char`, encoded as UTF-8), `len`, `is_empty`, `as_str`, `as_bytes`, and the
  `+` that takes `&str`. `format!` answers one too. `Display` and `Debug` on it
  write its bytes, so `println!("{}", s)` and `println!("{:?}", s)` print what
  rustc prints, and `String` is a struct field, an argument, a return and a move —
  a whole-value read of one moves it, and a second use is `E0382`, including a use
  as a `println!` argument, which borrows what it prints.
  The name is the prelude's, as rustc's is: `String` needs no import, a crate that
  declares its own `String` shadows it, and `use std::string::String;` is refused
  under `BUSTY002` by name, because this type is not an item in a module a `use`
  can reach. `String::from` takes a `&str`, and a `&String` reaches it by reading
  as the view: `String::from(1)` is `E0277`, the same code rustc answers, and
  `String::from(a)` where `a` is a `String` is `E0277` here where rustc's identity
  `impl<T> From<T> for T` accepts — the one `From` source this build lacks and
  rustc has.
  Six shapes are refused by name rather than given a type they do not have:
  `&mut String` (this build has no reference to a `String`; `as_str` reads one),
  `Vec<String>` and `Option<String>` (an element and an option payload are a
  number, a `bool`, a float, a struct or an enum), `chars()` written as a
  *value* rather than as a `for` head (the `Iterator` trait the method would return
  is not here; `for c in s.chars()` is, and `bytes()` answers `core::str::Bytes`
  as a value because a crate demanded it), `as_str()` and
  `as_bytes()` on a `String` that is not a place (the view would outlive the string
  — rustc's `E0716`), and any comparison involving a `String` (`PartialEq<str>` is
  not an impl this build has, so `s == "x"` says *not implemented* rather than
  `E0277`, which rustc — that compiles it — would never answer).
  `&s` on a `String` is read as its `&str` view: rustc's type is `&String` — one
  word — where the view this build makes is two, and every caller of a `&String`
  wants the view, so this is an acceptance wider than rustc's and not a refusal.
  The second such acceptance is `s.push_str(s.as_str())`: rustc refuses it with
  `E0502` — a live borrow of `s` beside a `&mut` one — and this build has no borrow
  checker, so it copies the bytes out of the way first and appends them, which is
  what the program meant.
  A `String`'s buffer is freed exactly where a `Vec`'s is — at the end of the frame
  that owns it and before every `return` — and it leaks exactly where a `Vec` leaks:
  one declared inside a loop body or an inner block is freed when the frame returns
  rather than per iteration, and one in a struct field is never freed, because drops
  are collected from locals whose own type is a buffer owner. Both are invisible on
  stdout and neither is ever a double free. `format!`'s sink block is freed when the
  macro takes its buffer out.
- **Vectors are built in, and bounded.** `Vec<T>` is a type of this compiler's own,
  beside the array and the slice, and not a row of `std` read from metadata: its
  three words are laid out here (`{ ptr, i64, i64 }`), its methods are the
  compiler's (`new`, `with_capacity`, `push`, `len`, `capacity`, `pop`, `clear`),
  and `Vec::pop` answers an `Option<T>` that only `is_some`/`is_none` reads. An
  element is a number, a `bool`, a `float`, a struct or an enum — the same set an
  array's is — so a vector of vectors (`refusals/vec_of_vec.rs`) and a vector of a
  slice or a reference are refused by name under `BUSTY002`. Its element type comes
  from the annotation, because neither constructor names one: `let v = Vec::new();`
  is rustc's `E0282` here as there (`refusals/vec_without_annotation.rs`), and an
  annotation that is not a vector is its `E0308`.
  The growth is `std`'s and it is observable through `capacity()`: the smallest
  non-zero capacity is eight elements when an element is one byte, four up to 1,024
  bytes and one above that, then doubling. `with_capacity(n)` allocates exactly `n`,
  and a capacity this build cannot represent is rustc's `capacity overflow` panic
  (exit 101) rather than a wrapped byte count.
  What a vector does *not* get is a drop flag. A vector held by a **local** the body
  never moves has its buffer freed on the way out of the frame, at the end of the
  body and before every `return`; `for x in v` frees its buffer when the loop ends,
  including a `return` out of the loop body; and a **move** — `let w = v;`, a
  by-value argument, a `return` — empties the binding it came from, so the frame
  cannot free a buffer another binding owns, whether the move is on one path or on
  an arm of a branch. One thing stays unfreed, a leak and never a double free: a
  vector declared inside a loop body or an inner block is freed when the frame
  returns rather than per iteration. That is not observable on stdout, so the corpus
  pins the lengths and capacities and the compiler's own tests pin the `free`. A
  vector in a **struct field** is freed with the struct, through the field's own
  release.
  The release runs the live elements' glue before the buffer goes, from the first
  element the vector still owns: `clear` releases the live length and keeps the
  buffer, and a by-value `for` releases each turn's element where its binding is
  released and then the tail a `break` or an early `return` never reached. An
  element that holds a buffer of its own — `struct Inner { v: Vec<i64> }`, or a
  `HashMap` — is released through the element's own glue
  (`p_vec_element_owns_a_buffer`, `p_vec_of_hashtables`). A `String` field is the one
  buffer that walk does not descend into, so an element holding one leaks it, the
  same hole a struct holding a `String` has anywhere.
  A **reference to a vector** is not a type here: `fn add(v: &mut Vec<i64>)` is
  refused under `BUSTY002` even though `&v`, `&mut v` and `for x in &v` are
  expressions. `&v` makes a slice, and a slice does not know it points into a
  vector's buffer, so a write to the vector after the borrow has moved that buffer:
  inside a `for` over `&v` the compiler refuses it under rustc's `E0502`
  (`refusals/vec_write_in_borrowed_loop.rs`), including through a field
  (`for x in &t.items { t.items.push(..) }`) and through a `&mut self` method called
  on the owner (`for x in &h.items { h.add(x) }`, `conformance/corpus/vec/borrowed_loop_method.rs`),
  and across a `let` binding it does not — this build has no borrow checker to say
  how long the slice lives, which is the same silent acceptance the array corpus
  already has one level down.
  A `Vec` reached through a closure capture is read through the environment, so
  `|| v.len()` answers the vector's own length (`conformance/corpus/vec/capture_read.rs`);
  a method that would *write* it is refused by name
  (`refusals/vec_capture_write.rs`), because the environment holds the vector's
  three words and this build cannot write an enclosing binding back through it.
  A **zero-sized element** is refused by name too (`refusals/vec_zero_sized_element.rs`):
  `std`'s vector of one never allocates and reports a capacity of `usize::MAX`, and
  this build has no second layout rule for that. Sized as this backend lays a struct
  out:
  `with_capacity` multiplies by the element's size the way the LLVM struct layout
  computes it, so padding is counted — the same bytes `llc` reserves for one
  element. An allocation the allocator refuses aborts (`handle_alloc_error`'s
  behaviour); at a capacity so large that the kernel's overcommit decides, the two
  binaries can still disagree about whether it was refused at all, and no case in
  either corpus goes near that line.
- **The standard library is a prelude this build compiles in, not a sysroot.**
  `core`, `alloc` and `std` are rustc's, and using them means reading rustc's
  `.rmeta`, which this build does not decode. So the standard items a measured
  crate needs are *written*, in the subset this compiler accepts, in
  `crates/busty-driver/src/prelude.rs`, and parsed as a root module named `std`
  beside the crate's own items: `use std::sync::atomic::{AtomicUsize, Ordering};`
  resolves like any other path, and every later phase sees ordinary declarations.
  Two consequences the corpus works with. A name this build's `std` does not carry is
  refused by name under `BUSTY002` — `use std::fmt;` is the shape, and it says what
  the compiler's `std` holds rather than pretending the sysroot is missing — while a
  global path (`use ::std::fmt;`) stays `E0432`, because it names a crate. And a prelude item
  is compiled only when the crate reaches it: the parser reads the whole prelude,
  the item pass runs a body only once a call or a function address names it, so a
  crate that never mentions `std` emits no standard library objects at all.
  `Option`, `Result` and the two item `std::mem::drop` live here as well, each
  inside the module a program writes them through.
  A name rustc declares at one path and re-exports at another is declared once
  here and re-exported, never copied: `core::result::Result` is a `pub use` of
  `std::result::Result`, `core::sync::atomic` re-exports the five atomics and
  `Ordering` from `std::sync::atomic`, `std::num` re-exports `core::num`'s
  `Wrapping` and `NonZero` types, `core::alloc::Layout` and `std::alloc::Layout`
  are the `alloc::alloc` one, and `std::string::ToString` is the one under the
  alloc crate. A re-export names the same `DefId`; that is what makes
  `use core::result::Result;` bind the prelude's own `Result` rather than a second
  type spelled the same, and `conformance/corpus/crate/core_result_same_type.rs`
  crosses the spellings in one program to hold it.
  Two names a crate re-exports are **refused on purpose**, each with a case:
  `core::num::Saturating` (its whole usable surface is operator impls on its
  instantiations, and neither shape std uses is expressible here: a concrete
  `impl Add for W<u8>` is `E0369` under bustc, a bound `T: Add<Output = T>` is
  `E0405`, and the one unbound impl that does dispatch prints `4` where rustc
  prints `255` — a saturating add that wraps) and `std::ffi::CString`
  (an allocation wrapper whose buffer, address and destructor this build has none of:
  `Vec::as_ptr` and `ptr::null_mut` are both absent). `std::sync::RwLock` was the
  third — a read/write lock with no locking to do — and it is built now; see the
  `std::sync` section below. `std::hash::BuildHasher` is *modelled*, and to make that honest `Hasher`'s
  member set was aligned to rustc's: `write_bool` and `write_str` are `Fnv`'s own
  methods now, because a hasher implementing them failed rustc's `E0407` and no crate
  could write a hasher that compiled under both.
  `core::option::Option` was the last name to join them and joined by the same
  `pub use`: until `Option` was one type (#336) the builtin tag-and-payload and the
  declared enum sat side by side, so importing the name bound a type a `Some(..)`
  value did not answer (TBE-414). `conformance/corpus/crate/option_same_type.rs`
  now crosses that identity in both directions, and `crate/option_glob.rs` holds
  the glob.
- **`std::sync` excludes nothing and runs no destructors.** Every program in this
  corpus is single-threaded, so what the sync types buy here is ordering, not
  concurrency, and the build says so rather than pretending:
  - `AtomicUsize`, `AtomicU64` and `AtomicBool` are inline cells. `load`, `store`
    and `compare_exchange` are emitted as `load atomic`, `store atomic` and
    `cmpxchg`, `fetch_add` as `atomicrmw add` on the two integer widths
    (`AtomicBool` has no `fetch_add`, as in rustc), and `bool` operations work on
    the byte the flag occupies. Every `Ordering` is accepted and every operation is
    emitted `seq_cst`: the strongest ordering is a legal implementation of each of
    the five, and this build does not claim a weaker one it has not measured.
  - **The widths below eight bytes** — `AtomicU8`, `AtomicI8`, `AtomicU16`,
    `AtomicI16`, `AtomicU32`, `AtomicI32` — are the same five operations at the
    width's own LLVM type and alignment: `load atomic i8|i16|i32` at `align 1|2|4`,
    `store atomic` at the same, `atomicrmw add|sub` and `cmpxchg` at the width's
    integer type. The alignment is not decoration — an `i32` atomic written at
    `align 8` is text LLVM's verifier refuses — and the width is the type's, not a
    machine word's, so a load of an `AtomicU16` moves two bytes and a `fetch_add`
    on an `AtomicU8` wraps at 256 the way rustc's does. `sync_atomic_widths` pins
    the layout and all five operations for the six, and
    `conformance/corpus/items/atomic_widths_shape.rs` is the same claim at the
    conformance floor. `swap` is absent at every integer width: rustc's is
    `atomicrmw xchg`, and this build has no arm for it there.
  - **`AtomicPtr<T>` is one raw pointer** — width 8, alignment 8, one address and
    never a number the program could mistake for a value — and its operations are
    the eight-byte family's on `ptr`: `load atomic ptr` for `load`, `atomicrmw xchg`
    for `store` and `swap`, and `cmpxchg` over `ptr` for `compare_exchange` and
    `compare_exchange_weak`. `store` is an exchange rather than a `store atomic`
    on purpose: the native backend lowers `store atomic` as a plain `mov`, which
    is atomic and a release store but not the `seq_cst` store the ordering
    argument asks for, while a locked `xchg` is one. `swap` exists here and at no
    integer width. `get_mut` and `into_inner` are absent, as they are for every
    row in the module. A `static` slot is **not** available: this build has no
    pointer constant in a static initialiser, so `static P: AtomicPtr<u8> =
    AtomicPtr::new(ptr::null_mut())` is refused as a constant expression
    (`a cast to *mut T`), and that is a unit about pointer constants rather than
    about this row.
    `conformance/corpus/expr/atomic_ptr_ops.rs` pins all five operations, the
    slot a lost `compare_exchange` must leave alone, and a thousand stores
    through one alias read back through another.
  - **An atomic's width is its pointee's, at every operation, and that is a rule rather
    than three matches.** The native backend lowers `load atomic`, `store atomic`,
    `cmpxchg`, `xadd` and `xchg` through one `atomic_width` enum, because the three
    operation arms used to dispatch on `Ty` by hand and `Ty::I16` was missing from two:
    a 16-bit `compare_exchange` ran as the 64-bit form, compared bytes the program never
    wrote, failed, and still answered `Ok` with the old value, and a 16-bit
    `fetch_add(1)` on 0xFFFF carried into the cell beside it.
    `atomic_cas_{u16,i16,u8}_alone` instantiate one width each and
    `atomic_u16_neighbour_untouched` holds 65535 and 7 in adjacent cells, so no row here
    can pass on a neighbour's zeros.
  - **Every operation is `seq_cst`, whatever `Ordering` the program passes.** The
    `Ordering` argument is accepted and ignored **on purpose**: `seq_cst` is a legal
    implementation of every request, so ignoring the argument can only ever strengthen, and
    a strengthening is unobservable on the single thread these programs run. That is the
    direction the omission is allowed to err in; a weaker ordering this build has not
    measured is not claimed.
  - **A `static` atomic is written at rest**, `static K: AtomicU8 = AtomicU8::new(3)`,
    because a cell of one inline word is a constant this build folds. A `static` **lock**
    is not: `Mutex::new` is a call, so `static L: Mutex<i64> = Mutex::new(0)` is refused
    as a non-constant initialiser (`refusals/static_lock_refused.rs`), and that is the
    wall in front of every lock a crate keeps at rest rather than in a local.
  - `Arc<T>` is one pointer to a heap block laid out `{ value: T, strong: i64 }`,
    so `*arc` is one load. `Arc::new` allocates, `Arc::clone` adds to a real atomic
    count, and `std::mem::drop` subtracts and frees at zero; `strong_count` and
    `ptr_eq` read the block back.
  - `Mutex<T>` is one block holding the value beside a word the handle itself
    carries, and `lock` is a compare-and-exchange taken until it wins — a spin,
    because nothing here parks a thread. A second `lock` of a held `Mutex<T>` spins
    forever, which is where rustc blocks, and `try_lock` reports `WouldBlock`
    instead. The guard borrows the handle's word rather than a copy of it, so two
    guards of one handle agree about the lock, and the guard's end of scope is the
    store that puts the word back.
  - `RwLock<T>` is the same block and one word for both sides: the top bit is a
    writer's and the bits below it count readers, so readers hold together, a writer
    holds alone, and neither side can be taken while the other is held. `read`,
    `write`, `try_read` and `try_write` are built; a reader's end of scope gives one
    count back and a writer's clears the word. The poison word rustc's `RwLock`
    carries third is **not** there — nothing in this build unwinds, so nothing
    poisons — which makes `size_of::<RwLock<i64>>()` 16 here against rustc's 24, and
    no case pins a `RwLock`'s width.
  - `Condvar` is **not built**: `std::sync` ships as a module without it, and an
    import of the name is refused with the module named
    (`refusals/sync_condvar_refused.rs`), because a condition variable's substance is
    the `wait` that parks a thread.
  - `OnceLock<T>` is the address of a value beside a flag. `set` writes it once and
    refuses the second write with the value it was handed back, `get` answers with
    the address, and `get_or_init` runs its closure only when the cell is empty.
    `get` returns `Option<__ptr<T>>` where rustc returns `Option<&T>`: this build
    has no reference to a scalar, so the payload is the address that reference
    would have been, and `*cell.get().unwrap()` reads the value.
  - `__ptr<T>` is a storage type the prelude uses and no program writes: it is how
    a smart pointer names "the address of a `T`", which is what lets `Arc<u64>` and
    `OnceLock<Config>` be one word each. Nothing enforces the convention — the type
    is nameable from any crate — so it is a rule for programs, not a check.
  - Three shapes the sync surface refuses, because there are no traits to reach
    them: `arc.clone()` is `E0599` (a method call needs a trait in scope, so a
    program writes `Arc::clone(&arc)`), a capturing closure passed to `get_or_init`
    is `E0308` (the parameter is `fn() -> T`, where rustc takes any `FnOnce`), and
    an `Ordering` value is not `Copy`, so it cannot be reused across calls — write
    `Ordering::SeqCst` at each site instead.
  - `std` is a root module the prelude owns, so a crate cannot declare a `mod std`
    of its own: rustc accepts that and this build refuses it with `E0428`, which is
    the same refusal a second `mod std` gets anywhere.
- **A value is released when a program drops it, never at the end of a scope.**
  This build runs no destructors. `drop(x)` releases an `Arc` and nothing else — with
  one exception the sync and cell types own: a guard's binding (a lock's or a
  `RefCell`'s) is released where it ends, because the borrow it took is the promise
  its end of scope keeps and a lock nobody gave back is a hang rather than a leak. So
  an `Arc` that leaves its scope without being dropped leaks. Every case that counts
  references drops them explicitly; a program that expects a scope's end to release
  a handle prints a count one too high, and that is the divergence, named here
  rather than left to be discovered.
- **`unwrap` on an `Err`/`None` unwinds with no message.** `Result::unwrap` and
  `Option::unwrap` are the two places a program can reach the prelude's panic, and
  they run the same walker a `panic!` does and end the process with rustc's exit
  status — but they write nothing to stderr, where rustc prints the `called
  Result::unwrap() on an Err value` frame. No case unwraps a failure: the refusal
  above is what stops one being written.

- **An iterator chain is loops, and its item is a copy.** There is no `Iterator`
  trait in this build (`type Item` is an associated type, which resolve refuses by
  name), so `iter`/`into_iter` over a slice, an array or a vector, the adapters
  `map`, `filter`, `take`, `skip` and `rev`, and the consumers `collect`, `count`,
  `sum`, `for_each`, `last` and `next` are the checker's own surface
  (`crates/busty-typeck/src/iter.rs`): a chain written at one expression is lowered
  to one loop with the adapters inlined — three loops and an intermediate vector
  when `rev` appears, since a reversal cannot be walked forwards — and a chain
  bound to a name is a `Vec` the binding holds. Three consequences are real
  divergences, named here rather than left to be found:
  - **An item is a value, not a `&T`.** `v.iter()` over a `Vec<u8>` hands a closure
    `u8` where rustc hands `&u8`, so a closure written for rustc as `|c| *c == b' '`
    is `|c| c == b' '` here and `*x` on an item is `E0614`. The corpus writes only
    closures valid in both — `x * 2` over an item is an operator both define.
    The exception is an element that owns a buffer: `v.iter()` over a
    `Vec<OsString>` (or a `Vec<String>`) cannot hand on a copy without making a
    second owner of the vector's allocation, so the item there is rustc's `&T` —
    the address of the slot, `ElemTy::Ref` — and `|s| s.as_os_str()` collects into
    a `Vec<&OsStr>` as it does in rustc. `iter_mut` and an element read that
    *moves* are still refused by name.
  - **Three things are materialised: a binding, a `rev`, and anything after one.**
    `let it = v.iter().map(f);` runs `f` over the whole sequence there, so a later
    `take` (or a `break` out of a `for` over it) has already run the closures on
    elements it will not yield. `v.iter().map(f).rev().take(2)` is the same inside
    one expression: `rev` reverses a vector it built, so `f` has run for every
    element and prints what rustc would not have evaluated. Written at one
    expression *without* a `rev` the chain is one loop and `take` cuts it exactly
    where rustc's does; `p39_iter_lazy` is the case that holds that.
  - **A `Vec` is this build's iterator value**, so the adapters and consumers are
    also methods of `Vec` and consume it where rustc borrows: `v.next()` takes the
    first element out of `v` and shifts the rest down, `v.next_back()` takes the
    last one out — `alloc::vec::IntoIter<T>` is an alias to that vector here, not a
    cursor, so the name resolves and the take from the end is the vector's `pop`,
    where rustc's answer to `v.next_back()` on a `Vec` is `E0599` — `v.iter()`
    copies the elements into a new vector, and `vec.map(f)` compiles here where
    rustc has no such method. `into_iter` moves a vector that is a *name* and is refused by name
    for a vector held in a field (`self.items.into_iter()`): moving one out of a
    field needs the field emptied, which this build has no place to do. `iter_mut`
    is refused by name instead of answered wrongly (`refusals/iter_mut_item.rs`)
    because an item is a copy a write would not reach the sequence through.
    `enumerate` is answered: its item is the pair `(usize, T)`, interned like any
    other tuple, and read by `.0` and `.1` or collected into a `Vec<(usize, T)>`.
    What is still refused is *binding* the pair — a `for` pattern that destructures
    it (`refusals/enumerate_item.rs`) — because a pair is what a `HashMap` iterates
    and the loop's destructuring is its own surface. `zip`, `flat_map`,
    `fold`, `any`, `all`, `find` and `position` are not implemented.
- **`Option`'s adapters, and `iter::once`, answer with vectors.** `o.filter(f)`
  answers an `Option`, `o.into_iter()` the vector of nought or one, `iter::once(x)`
  the vector of one, and `v.chain(w)` a third vector holding `v`'s elements and
  then `w`'s — `w` is a vector, an array, a slice or an `Option`, since that is
  what `IntoIterator` would have taken. The values and their order are rustc's;
  the allocations are not. rustc's `option::IntoIter`, `Chain` and `Once` are
  adapters that allocate nothing, and each of these is a buffer: `once` allocates
  for its one element, `chain` moves both sides into a new buffer and releases
  both, `into_iter` allocates only when the option has a payload. A program that
  observes what it allocated would see the difference; `p50_iter_adapters` prints
  only values and order, which are the same. `next` on such a vector *is* the
  cursor step — the head comes out and every element after it moves down one, so
  what is left is what rustc's adapter would still have to yield — and the move is
  a backend step rather than a loop of index writes, because a write releases what
  the slot held and for an element that owns a buffer that buffer belongs to its
  neighbour once it has moved. The rest of the family is refused by name with
  `BUSTY002` (`map`, `and_then`, `or_else`, `filter_map`, `take`, `zip` and the
  rest of `UNIMPLEMENTED_OPTION_METHODS`), and `iter::empty`/`iter::repeat` are
  not declared at all: the module carries `once`, which is what the commands this
  build runs are built out of. An `iter::once` whose element only integer fallback
  would settle — `iter::once(7)` — is refused by name with the spelling that works,
  because a `Vec` of an open integer is not a type this backend can lay out and the
  failure would otherwise name the backend rather than the program.
- **`cfg!` is decided from this compiler's own table, not from rustc's release.**
  It is folded against the same `CfgSet` a `#[cfg]` attribute is judged by, so an
  item and an expression cannot disagree about one build, and the set is
  `--print cfg`'s list rather than `--cfg` alone — a crate gated on `proc_macro`
  sees what a build script was told. A key the table does not carry folds to
  `false`, which is what rustc answers for a cfg that is not set. Three predicates
  are *refused* rather than folded (`BUSTY002`, `refusals/cfg_unreadable_predicate.rs`):
  one whose value is not a string or a name (`cfg!(foo = 1)`, where rustc says
  `E0539`), one whose shape is not `all`/`any`/`not`, and `version = "…"`, which
  asks which reference compiler is compiling this — a question a build cannot
  answer about itself and one rustc gates behind a nightly feature (`E0658`).
  Folding a wrong `false` there would compile the other arm of a program rustc
  never builds, which is the one failure a compile-time predicate must not have.
- **A struct's size is this build's field order, not rustc's.** `size_of` agrees with
  rustc for every scalar, array, `Vec`, `String`, reference, `Option` and enum the
  corpus names — an enum is an `i32` tag beside every variant's payload on both
  sides of this build now that the tag is counted once — but `repr(Rust)` lets rustc
  **reorder** a struct's fields, and this build lays them out in the order they are
  written: `struct Tight { a: u8, b: u64, c: u8 }` is 16 bytes under rustc and 24
  here. Fields still read correctly through their own offsets; the number is what
  differs, so no case asks for a size whose order the two compilers disagree about.
  `size_of_val` takes `&T` for a *sized* `T` only: a `&str` or a `&[u8]` argument
  is `E0308`, because an unsized pointee has no type in this build and a slice's
  length lives in its fat pointer rather than in `T`.
- **`drop` runs a value's destructor; nothing else is released implicitly.** A
  `Drop` impl, a `Box`, an array and an `Arc`'s count are released by the glue a
  scope's end runs, and `core::mem::drop(value)` runs that same glue where the call
  is. A `Vec`'s buffer and a `String`'s are the allocator's and are not tracked.
- **`take` writes zeros where rustc writes `T::default()`.** This build has no
  `Default` to call, so `take` fills the destination with zeros — the same value for
  a number, a `bool`, a `char` and an array of them, and not the same for a struct or
  an enum whose own `Default` is something else. Those are refused by name
  (`BUSTY002`, `refusals/mem_take_of_struct.rs`) rather than filled with a value
  their type does not call default; `replace` is the call that writes what you
  choose. `MaybeUninit` follows the same rule: `uninit()` writes zeros, and it does
  not suppress a drop the way rustc's `ManuallyDrop` inside it does — a
  `MaybeUninit<Box<T>>` that is dropped releases its payload here and does not under
  rustc. `assume_init` is a safe call in this build, because `unsafe` is a scope
  this compiler does not police; the `unsafe { … }` that rustc requires compiles
  unchanged.
- **A call's type arguments are read on the function, not on a type in the path.**
  `mem::size_of::<[u8; 24]>()` and `f::<u64>(x)` are how a program names an
  instantiation it cannot infer, and both work. `MaybeUninit::<[u8; 4]>::uninit()`
  is refused by name (`BUSTY002`) with the spelling that works — the type on the
  binding — because the argument list sits on a *type* in the middle of the path,
  and this build settles type arguments for the function at its end. The one list
  rustc binds to the *last* segment that this build can tell apart by arity is a
  list written on a type with no parameters of its own: `TypeId::of::<E>()` is
  `TypeId::of::<E>` and not `TypeId::<E>::of`, so the list settles `of`'s parameter
  (`crate/type_id.rs`); a zero-parameter type had nothing a list could apply to.
- **`TypeId` is this build's own identity, not rustc's number.**
  `core::any::TypeId` and `std::any::TypeId` are one type, `TypeId::of::<T>()`
  folds to a value and `==` compares it, but the *number* is a 64-bit hash of the
  type's mangled identity here — `busty_<crate>_<def>` for a declared type,
  `BuiltinKind` beside substituted arguments for a prelude one — and rustc's is its
  own 128-bit hash. So the equality a program reads is the same and the bytes it
  would print are not: no case prints an id. A `T: 'static` bound is written and
  nothing checks it, the lifetime divergence every reference here carries. A
  *public* signature may name `TypeId`: the image spells a shipped type by the path
  a program writes and carries the type's own symbol, so a `TypeId` crosses a crate
  boundary as a value and `dep::e_id() == TypeId::of::<dep::E>()` is one number
  computed in two crates (`crate/type_id_across_crate`).
- **Trait objects are a fat pointer this backend defines, not rustc's.** A `dyn`
  value is two words — the value's address and its table's — which is the same
  shape rustc gives one, but the *table* is this compiler's own and is not rustc's
  ABI, so the two compilers' objects are not interchangeable and nothing outside
  this backend reads one. Its layout, in vtable order:

  | slot | holds |
  | --- | --- |
  | 0 | the concrete type's drop glue, then `free` of the allocation — one function per (concrete type, trait) pair |
  | 1..=n | one entry per flattened method: the trait's own in declaration order, then each supertrait's depth first, in the order the declaration wrote the bounds |

  Slot 0 is what makes a `Box<dyn Trait>` droppable where the concrete type is not
  known: the value carries its table, so the drop site loads slot 0 and calls it.
  An object a call returns and a dispatch consumes with no binding in between
  (`make(2).show()`, `println!("{}", make(2))`) is released through that slot right
  after the call; a `&dyn` or `&mut dyn` receiver is a borrow and is never
  released.
  A table is a private constant in the module that builds the object, and the
  dropper it names is `internal` to that module, so two modules building the same
  object each emit a copy and the linker sees no conflict. `Ty::Dyn` carries
  `(trait, mutable, owned, markers)`: `&dyn`, `&mut dyn` and `Box<dyn>` are one shape
  that differs in who releases it, exactly as `&T` and `Box<T>` do, and the markers
  are the auto-trait bounds written beside the trait.

  What is narrower than rustc, and why:
  - **A `dyn` object is one trait, with the auto-trait bounds an error payload
    writes.** `dyn Trait + Send + Sync + 'a` is accepted (`src/bin/p_dyn_two_bounds.rs`):
    an auto trait names no method, every type this build names holds it, and the
    markers are carried in the type's identity so `Box<dyn Error + Send>` and
    `Box<dyn Error + Send + Sync>` stay distinct for coherence and a `TypeId`. A
    *trait* in that position is `E0225`, rustc's own code, because it asks for a
    second table's methods. A `&`/`&mut`/`Box` of an object is a field type like any
    other, `Option<&dyn Trait>` and `Option<Box<dyn Trait>>` included; what this
    build still refuses is an *alias* to the bare object type
    (`type Target = dyn Trait;`), because `Ty::Dyn` is always a pointer beside an
    object and no row here names the object alone.
  - **Only a struct or an enum this crate declares has a table.** The coercion
    refuses any other concrete type by name — "a `&i64` as a trait object (only a
    struct or an enum this crate declares has a vtable here)" — because
    `emit_drop` and the table's entries are keyed by an ADT def. A program rarely
    reaches that message for a primitive, and the refusal it meets instead is
    earlier: the `impl` that would have to exist stops at the method's `&self`
    receiver, which this build has only for a struct or an enum
    (`impl Show for i64 { fn show(&self) -> i64 { *self } }` is refused as "a
    `&self`/`&mut self` receiver on `i64`"). rustc accepts the shape.
  - **`Box<dyn Trait>` of a generic parameter is writable, and `Box<T>` of one is
    not.** `fn f<T: Show>(x: T) -> Box<dyn Show> { Box::new(x) }` compiles, runs and
    dispatches per instantiation: the object's pair is built at each instantiation
    of `f`, and no pointee row has to be substituted. Plain `Box<T>` is the shape
    that is refused (`BUSTY002`, above), because monomorphisation would have to
    substitute inside a pointee row. rustc also requires `T: 'static` for the
    `dyn` return (E0310, the object's implicit lifetime bound); this build has no
    lifetimes and refuses a `'static` bound by name, so the same function is
    written without it here.
  - **A by-value `self` receiver in an object is legal here and not callable.**
    rustc admits the object and refuses the call with E0161; so does this build,
    at the same code (`refusals/dyn_self_by_value_call.rs`). The trait's other
    methods dispatch normally — the entry the call would have used stays in the
    table, naming an impl whose ABI this build cannot reach.
  - **Object safety is enforced with rustc's rules and reported under E0038**:
    an associated function in the trait
    (`refusals/dyn_not_object_safe.rs`), a method naming `Self` anywhere outside
    its receiver — in the return type (`refusals/dyn_self_return.rs`) or in a
    parameter, `fn same(&self, other: &Self)`
    (`refusals/dyn_self_param.rs`) — an associated constant. It is checked where an
    object is *built*, not only where its type is written: a `trait`'s rows are
    registered after the signatures that name it, so a signature alone can be read
    while the trait is still empty, and the check that matters is the coercion's.
    `&dyn` and `Box<dyn>` go through that one check, so a trait that names `Self`
    in a parameter is refused at either spelling.
  - **A value that is not an object at all is rustc's E0308.** Only a `&T`, a
    `&mut T` or a `Box<T>` of a type with an `impl` in scope unsizes to an object;
    any other value in a `dyn` position — `let bad: &dyn Shape = 5;` — is a type
    error, reported as `mismatched types` (`refusals/dyn_wrong_type.rs`) rather
    than handed to the backend, which has no table to build for it.
  - **A trait object is not an array element, a slice element, a `Vec` element or
    an `Option` payload**: `ElemTy` has no `dyn`, so each is refused by name. rustc
    accepts `Vec<Box<dyn Trait>>`, which would need the element to own a release.
  - **A `dyn` type cannot cross a crate boundary in metadata.** `ty_to_meta` has
    no spelling for one, so a library's public function taking or returning a
    trait object is left out of its metadata image with a warning rather than
    published as a type the dependent would guess at.
  - **Only `&dyn Trait` and `Box<dyn Trait>` are nameable.** `dyn Trait` by value
    has no size and is refused with rustc's E0277 (`refusals/dyn_by_value.rs`).

- **`core::arch::x86_64`'s vector types are their layout, and its *integer*
  operations are the lane arithmetic they are defined as.**
  `__m128i`, `__m256i`, `__m128` and `__m128d` exist so a crate's import of one
  resolves and a field, an element or an associated type may name one, and each is
  what rustc's `#[repr(simd)]` version is: the same fields, so `size_of` and
  `align_of` answer 16/32/16/16 here and there and a struct holding one is padded
  and aligned identically (`core_arch_vector_widths`, `core_arch_vector_alignment`).
  Eighteen sse2 and pre-sse4.1 integer intrinsic names are lowered — the two
  `set`/`setzero`/`cvtsi128_si64`/`load_si128` moves, `add_epi64`, `sub_epi16`,
  `mullo_epi16`, `mulhi_epu16`, `mul_epu32`, `or_si128`, the four
  `slli`/`srli` shifts, `shuffle_epi32`, `cmpgt_epi8` and `movemask_epi8` — each
  as the per-lane arithmetic the instruction performs, over the value's two
  64-bit halves (`core_arch_x86_64_integer_ops`). Integer lanes have no rounding
  mode and no undefined lane, so that spelling is not an approximation: a lane
  add here and a `paddq` there answer the same 16 bytes for every input, and the
  case's BCD round trip is the self-checking form of the claim. Each is declared
  `unsafe fn` as rustc's is, though this build checks `unsafe` at the operation
  rather than at the call, so a call written outside an `unsafe` block is
  accepted here where rustc answers `E0133`; the case wraps every call.
  **Every other name stays absent and is refused at the import with its own name
  in the message** — a float op (`_mm_add_ps`, `core_arch_float_intrinsic_absent`)
  because its result at a rounding boundary is the instruction's decision and
  this backend decides nothing there, and the sse4.1 integer ops
  (`_mm_shuffle_epi8`, `core_arch_sse41_intrinsic_absent`) because the subset is
  closed over what an sse2 kernel calls and nothing more.
  `#[target_feature(enable = "sse2")]`, which many vector kernels are gated on,
  is still refused by name: the attribute promises the *code generator* will use
  the feature and this one does not. A crate behind that attribute therefore
  stops where it asks for the feature; a crate gated on `cfg(target_feature =
  "sse2")` — `zmij` is — takes its sse2 branch and is compiled by the lowered
  operations.
- **`core::ffi::CStr` has no size**, reached as `std::ffi::CStr` too, and the two
  are one type (`core_arch_ffi_std_paths`). The *widths* below are the model's —
  `&CStr` and `*const CStr` are 16 bytes in `size_of`/`align_of` as rustc's are —
  and no such value exists here to measure. rustc's is an unsized slice of bytes
  behind a reference and this build has no unsized type beyond `str`, so a `CStr`
  is a name and not a value: a `CStr` field is refused by name, no operation on one
  is declared, and a call whose *written* type argument is `core::ffi::CStr` or
  `std::ffi::CStr` — bare or inside an array or an applied type — is rustc's
  `E0277` ("the size for values of type `CStr` cannot be known at compilation
  time") rather than the 0 this build's sized stand-in would report
  (`errors/cstr_has_no_size`). The refusal is keyed on the *def* and not on the
  written path, so every route to the type reaches it: a `use`-imported bare `CStr`
  (`errors/cstr_size_through_a_use`) and an alias of it
  (`errors/cstr_size_through_a_type_alias`) answer `E0277` as the qualified path does
  — before the def keying, both reached `size_of` as an ordinary zero-layout ADT and
  **answered 0**, a wrong number from a route nothing pinned. A crate's own `CStr` is
  a different def and is a sized struct, so it answers its own width. A *reference* to it is
  the wide pointer rustc's is — `&CStr` is 16 bytes at alignment 8, `Option<&CStr>`
  16, `*const CStr` and `*mut CStr` 16, and a struct holding one is 16
  (`core_ffi_cstr_reference_width`) — a bare slice `[CStr]` and `&[CStr]` are
  `E0277` as rustc has them, `Box<CStr>` is refused by name as "a `Box` of a type
  with no size (`Box<core::ffi::CStr>`): rustc's is a two-word pointer and this
  build's `Box<T>` is one word" — the same sentence for a field, a parameter, a
  local annotation and a call's type argument, so the 8 this build would otherwise
  answer for it never appears (`errors/box_of_unsized_cstr`). The rule reads the
  type's identity rather than its spelling: a crate's own **sized** `CStr` in a
  `Box` prints rustc's `7 8` (`own_cstr_in_a_box`) — and a `CStr` by value is
  refused as "a parameter of the zero-sized type `CStr`" where rustc is `E0277`.
  **An ADT with an alignment larger than its members' cannot cross a crate
  boundary**: the metadata image carries the field types and not the alignment, so
  the writer drops such a public type from the image with a coded `BUSTY002` warning
  and a dependent that names it meets `cannot find type` rather than a layout that
  quietly lost the alignment. Carrying the alignment in `busty_meta::MetaStruct` is
  the fix that would let these cross.
- **`core::cell::Cell` is written through a shared reference, and that store is the
  backend's.** `Cell::new`/`get`/`set`/`replace` work on any `Copy` type — a byte into
  a byte, a word into a word — and in a struct field as well as a local
  (`items/cell_read_write`), which no source body could express: a `&self` method
  reads its fields and nothing else. Two things are walls rather than gaps:
  **`Cell::take` is refused by name** ("the operation it names is not implemented in
  this build", `errors/cell_take_refused`) because rustc's needs `T: Default`, and
  **`RefCell` is not declared at all**, because a guard is `borrow(&self) -> &T` and a
  function returning a reference to a *type parameter* is refused by this front end
  ("a function that returns a reference (`&mut {type parameter}`) is not
  implemented"). A crate that imports `RefCell` still meets the import wall, named.
- **`#[repr(transparent)]` gives the type the layout of its one non-trivial field,
  and the rule is rustc's.** `size_of`, `align_of`, the field read at the field's
  offset and a container of the type all answer as that field does —
  `struct Holder { a: u8, w: Wrapped(u32, ()) }` is 8 bytes at alignment 4 in both
  compilers, because `()` is a **1-ZST** and changes nothing, and a fieldless
  `#[repr(transparent)] struct Empty;` is 0 bytes at alignment 1 rather than an error
  (`items/transparent_layout`). A 1-ZST before the value stays in the layout's field
  list so the field is still readable at its declared position
  (`items/transparent_field_read`); it costs no byte and moves no size. Two
  divergences of this build's own model are still visible *through* a transparent
  wrapper exactly as through any other type, and neither is transparency's doing:
  `Option<T>` is un-niched (`Option<A(bool)>` is 2 here, 1 in rustc) and fields are
  laid out in declaration order rather than reordered (`{ u8, W(u32), u8 }` is 12
  here, 8 in rustc). Two shapes are refused in
  rustc's own codes rather than approximated: two non-trivial fields is `E0690` —
  and "non-trivial" means *not a 1-ZST*, so `[u64; 0]` counts even though it
  occupies no byte (`errors/transparent_aligned_zst_field`) — and transparency
  beside any other hint (`#[repr(transparent, align(16))]`, which is how libc-minted
  code sometimes writes it) is `E0692` (`errors/transparent_other_repr`). **No
  C-ABI promise is made here**: an `extern` function and an `extern` block are both
  refused by name in this build, so nothing can pass one of these across an ABI
  boundary; whoever implements `extern` inherits the rule that the struct passes as
  its field.
- **`#[repr(align(N))]` is honoured in the layout model, and the emitted code does
  not honour it yet — which a program *can* see.** The value travels onto the ADT
  and both `align_of` and `size_of` read it, so it reaches containers, and every
  `repr` attribute on the item is read, so `#[repr(C)]` beside `#[repr(align(N))]`
  on separate lines (libc's spelling) keeps both (`align_in_a_second_repr`); a
  repeated `align` takes the last, as rustc does. What it does **not** do is place
  the value on an N-byte boundary: an object of a 16-aligned type sits at an address
  8 (mod 16) on the native encoder and on the LLVM path, and
  `(&arr[0..2]).as_ptr() as usize % 16` prints **8** where rustc prints **0**. A
  pointer-to-integer cast does exist in this build (through a slice's `as_ptr`), so
  the divergence is observable and is stated rather than denied: `align_of` and
  `size_of` are facts about the model, and the machine does not follow them yet.
  Whoever teaches the encoders to pad and align has to remove this paragraph. Two
  walls remain, both by name:
  `align` on an *enum* is refused (this build's enum layout is a tag and a payload
  it chooses), and an ADT from a metadata image, which is dropped from the image
  rather than written down without its alignment.
  The scalar aliases rustc's `core::ffi` carries (`c_int`, `c_long`, `c_char`, …)
  are absent because the shipped `core::ffi` does not declare them yet — a `pub type`
  alias now parses and expands (`type Name<T> = …;`), so a `pub type c_int = i32;`
  would be accepted; the shim simply does not carry them. They are the C ABI's sizes
  on this target and cannot be spelled another way.

## The builtin derives, and what they do not say

`#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Hash)]` is
expanded by the compiler itself (`crates/busty-driver/src/derive.rs`): each name
writes an ordinary `impl` from the type's own fields and variants, which is then
parsed, registered, checked and lowered like an item the crate wrote. That is what
`p40_derives` compares against rustc field by field, and `tests/derive_hash.rs`
holds the one property a number cannot: two values `Eq` calls equal hash equal.

A **container** field — `Vec<T>`, `Option<T>`, `Box<T>`, `[T; N]` — is walked
element by element, which is what rustc's expansions do: `Clone` gives the copy a
buffer of its own, `Debug` prints rustc's brackets (`[1, 2]`, `Some(1)`, `None`),
`==` feels a vector's length and then its elements, `Hash` mixes a slice's length
prefix and then its elements, and `Ord`/`PartialOrd` compare a vector
lexicographically and put `None` before every `Some`. `p43_derives_containers`
compares every one of those against rustc, and `p40_derives` clones a `String`, a
`Vec` and an `Option` field through the same walk.

The obligation a derivation carries moves with the walk: a derived `impl Clone for
S` where `S` holds a `Vec<NotClone>` is rustc's `E0277` — "the trait bound `NotClone:
Clone` is not satisfied" — and not a silent claim that the vector was cloned. The
bound is checked against the *checked element type* after every impl in the crate
exists (`derived_containers_are_plain` in `crates/busty-resolve`), not against the
field's spelling, because a derive runs before any impl is registered.

Shapes rustc derives and this build refuses **by name** (`BUSTY002`), because the
impl it would have to write does not compile here — a refusal, not a wrong answer.
The rule is the field's *leaf*, reached through at most one container:

- **A generic parameter** was refused here: `impl<T: Clone> Clone for W<T>`
  needs a method call through a bound on a *builtin* trait, and this build
  resolved methods through impls it could see rather than through bounds on
  undeclared traits. Builtin bounds now dispatch through a generic receiver
  like user traits do — the trait row materialises at the bound with its real
  signatures, the derive writes the trait as each parameter's bound, and the
  call settles at the instantiation (`src/bin/derive_generic_parameter.rs`).
- **A container inside a container**, `Vec<Vec<i64>>` or `Option<Box<T>>`: one
  container at a time is the walk this build writes, because a vector's element
  here is a number, a `bool`, a `char`, a struct or an enum
  (`refusals/derive_clone_nested_container.rs`).
- **`PartialEq`/`PartialOrd`/`Ord` over a `String` field.** A `String`
  comparison is not an operator this build lowers — `==` on two vectors is
  handled by the container walk now, but a `String`'s own bytes are not.
- **`Debug` over a `Box` of a struct**, a raw pointer, a function pointer or a
  trait object field. `{:?}` writes an integer, a `bool`, a `char`, a `&str`,
  a `String` and a type with its own `Debug` impl; a `Box`'s pointee is read by
  *copying* it here, which a struct behind the allocation is not
  (`refusals/derive_debug_box_of_struct.rs`). `Clone`, `PartialEq`, `Ord` and
  `Hash` do walk a `Box` of a struct, through its pointee.
- **`Hash` over a reference that is not `&str`.** The hasher this build carries
  mixes integers, `char`, `bool`, `&str`, `String` and a type with its own `Hash`
  impl.
- **`Default` over a reference other than `&str`, a pointer, a function pointer or
  an array field**, and over an enum: the first three have no zero value here (a
  `&str`'s is `""`), and an enum's empty variant is what `#[default]` says, which
  this build does not read (rustc refuses that one too, with `E0665`).
- **`PartialOrd` over a float.** rustc's `partial_cmp` answers nothing for a `NaN`
  pair, and this build's `PartialOrd` — `lt`/`le`/`gt`/`ge`, with no
  `Option<Ordering>` to answer in — would answer `Equal`.
- **A non-scalar payload in an enum.** A payload read through `&self` is bound by
  copying it, which is right for a number, a `bool`, a `char`, a reference and a
  raw pointer, and wrong for a `String`, a `Vec` or a struct — whatever the payload
  type's own `Copy` impl says, because the binding is the limit and not the type.
- **A `where` clause on anything but a type parameter of the item.** A `where`
  clause is read here: `impl<T> Show for Holder<T> where T: Show` and
  `fn pick<I>(&self, other: I) where I: Show` fold into the same bound set the
  parameter list writes, on a method's own parameter and on the impl's alike
  (`p50_where_bounds`, `conformance/corpus/items/where_bounds.rs`). Refused by
  name: `where Self: …` (`refusals/where_self_sized.rs`), a higher-ranked
  predicate (`where for<'a> F: Fn(&'a i64)`), a clause on a name that is not a
  parameter of the item, and a clause on a struct or an enum.
- **An associated-type binding in a bound is carried, and checked where a call
  settles it.** `F: Feed<Item = i64>` says both that the instantiation implements
  `Feed` and what its `Item` is; the binding is carried through the bound (in a
  `where` clause or a parameter list) and a call is judged against what the impl
  binds `Item` to, with rustc's `E0271` and the two types in the message
  (`p51_assoc_bound`, `items/assoc_bound.rs`, and
  `errors/assoc_binding_mismatch.rs` for the mismatch). An argument still open at
  the call is not judged. Refused by name: a binding inside a supertrait
  (`trait A: B<Item = u8>`) and one inside a bound on an associated type
  (`type Buffer: Encode<Item = u8>`), which are one level further than a call
  settles.
- **`IntoIterator` is a bound, not a lowering.** The trait is declared in the floor
  (`core::iter::IntoIterator`, with `Item` and `IntoIter`), so
  `I: IntoIterator<Item = T>` resolves and its item is checked — against a `Vec<T>`
  or a `[T; N]`, which is what the trait is implemented for here
  (`p52_into_iterator`, `items/into_iterator_bound.rs`, and
  `errors/into_iterator_item_mismatch.rs` for the wrong item). Those two shapes are
  the impls because the `for` lowering is what iterates them: routing `for` through
  the trait would need a generic `next` this build has no dispatch for, and costs
  more than the walk it already does. A `&[T]`'s item is a `&T`, which is not what
  this build's slice iteration binds, so that impl is not claimed. A crate's own
  `impl IntoIterator for X` registers and does satisfy a bound, but a `for` loop over
  `X` is still refused by name — the loop is a lowering here, not a call through the
  trait.

Two of those the crate author can hit with a type this build *does* handle, and the
refusal says so rather than blaming the type: `Copy` over a field whose type is
this crate's own `Copy` struct is **not** refused — the `impl Copy` is written and
the registration pass checks every field, so `Outer { inner: Inner }` with
`Inner: Copy` derives `Copy` like rustc's does. That pass holds rustc's own
obligations for a hand-written impl too: a field that is not `Copy` is `E0204`
naming the field, a `&mut` field and an unbounded parameter are `E0204` as well, a
`Copy` impl beside no `Clone` impl is `E0277`, and an impl whose field is a
parameter is accepted only where the impl's own bound says the parameter is `Copy`
(`p41_copy_generic`). One shape is refused by name instead: `impl Copy for
Wrapper<u64>`, an *instantiation* the registration pass does not carry the
arguments of (`BUSTY002`), where refusing to guess beats an `E0204` rustc does
not give.

Three more differences are semantic rather than a refusal:

- **A hash's value is not rustc's.** `core::hash::Hasher` is a trait and
  `Hash::hash` is generic over it, as in rustc: a crate writes
  `fn hash<H: Hasher>(&self, state: &mut H)`, a generic function passes the sink
  through, and `#[derive(Hash)]` mixes through the same bound (`p45_hash_hasher`).
  What differs is the sink the floor ships — 64-bit FNV-1a, reachable where rustc
  puts its own at `std::collections::hash_map::DefaultHasher` — against rustc's
  SipHash-1-3 with a per-process seed, so no program in either compiler can name a
  hash value and none does: `tests/derive_hash.rs` and `p45_hash_hasher` print the
  property instead (equal values hash equal, every field is mixed, the order is the
  declaration order). Two floor shapes are narrower than rustc's: every method of
  `Hasher` is *required* (a trait method with a default body is not implemented
  here, so a crate writing its own sink writes all fourteen), and `Hash` has no
  impl for `str`/`&str` because an `impl` whose `Self` is unsized is refused — that
  gap is what stops `semver`'s `self.as_str().hash(state)` and is its own ticket.
- **`PartialOrd`'s operators are `lt`/`le`/`gt`/`ge`, not `partial_cmp`.** The
  trait's method set is one of two alternatives and an impl complete in either is
  not `E0046`: a derived impl writes the four comparisons, and rustc's shape —
  `fn partial_cmp(&self, other: &Self) -> Option<Ordering>` and nothing else — is
  accepted too, which is what a hand-written impl in a real crate looks like. What
  an `Option<Ordering>` supports is `Some(..)`/`None` construction,
  `is_some`/`is_none`, and a pattern that destructures its payload —
  `Some(Ordering::Less)` matches, and so does `Some(Some(x))` one level in. `<`,
  `<=`, `>`, `>=` lower to the four, so an impl that writes
  only `partial_cmp` compiles and an operator on that type is refused with
  `E0277` until that lowering goes through `partial_cmp` — its own ticket. A
  `#[derive(PartialOrd)]` with a field this build has no order for (an `f64`,
  which rustc orders as `None` for `NaN`) is refused by name rather than answered
  `Equal`, and `<`, `<=`, `>` and `>=` on the derived type call those four, which
  is what `p40_derives` reads.
- **A `Copy` value whose type argument is not settled is moved.** `let w =
  Wrapper { inner: 41 };` leaves the argument a checker variable, and copying a
  value whose bound is not yet known is how two `&mut`s or two `String`s come to
  share one buffer: the read is a move (`E0382` on the second use) until the
  instantiation is written out or inferred before it (`p41_copy_generic` annotates
  it). rustc copies here.
- **A zero-sized struct cannot be formatted.** `#[derive(Debug)] struct Empty;`
  writes the impl, and the `{:?}` of a value of it fails at code generation because
  a reference to a zero-sized type has no storage in this build — the same
  limitation a hand-written `impl Debug for Empty` meets (`p40_derives` carries no
  unit *struct* for that reason; its unit-shaped shape is `Token::End`, a variant
  of an enum that prints by name rather than as a struct).

The inter-derive obligations keep rustc's codes: `Copy` without `Clone` and `Eq`
without `PartialEq` are `E0277`, a `Copy` over a field that is not `Copy` is
`E0204`, and a float field under `Eq` is `E0277` naming the float — each one a row
in `refusals.tsv` that a real rustc build re-checks.

- **`Path` and `OsStr` are the borrowed unsized views rustc's are; `PathBuf` and
  `OsString` own their text.**
  rustc's `Path` and `OsStr` are unsized, so `Path::new(&s)` hands back a `&Path`
  into `s`, `file_name` a `&OsStr` into the path, and `OsString: Deref<Target=OsStr>`
  a view of one value as the other. This build has one string representation — a
  `String` of UTF-8 bytes — and both borrowed forms are that pair of words too:
  `Path::new(..)` answers a `&Path` over the bytes it was handed (`&str`,
  `&String`, `&OsStr`, `&OsString`, `&Path` or `&PathBuf`), and `parent`,
  `file_name` and `extension` answer borrows into the path itself. What still
  changes is ownership where no borrow can be spelled: `display()` answers a
  `PathBuf` holding the same bytes rather than a `Display` adapter, because an
  unsized value cannot be a return value, and a `PathBuf`'s `parent` answers the
  owned `PathBuf`. What a program *reads* is the same — `p42_path_ffi` compares
  327 lines of it against rustc's own — a program cannot put a non-UTF-8 byte into
  an `OsString` at all, and `OsString::to_str` is always `Some`. A `&OsString`
  passed where a `&OsStr` is wanted, and a `&PathBuf` where a `&Path` is — rustc's
  `Deref` impls — are accepted, because both spellings are the same pair of words
  over the same bytes. An `OsString`, `OsStr`, `Path` or `PathBuf`, by value or
  behind a reference, is also accepted wherever a `&str` parameter is declared:
  those are the `impl AsRef<OsStr>` bounds rustc writes on the same calls. One
  case is *not* a divergence: `env::var_os` answers an `Option<OsString>` whose
  bytes are the process's own environment, which outlives the program that asked.
- **A `Path`/`OsStr` method this build does not have is refused by name.** `push`,
  `components`, `canonicalize`, `set_extension`, `to_string_lossy`, `to_path_buf`
  and the thirteen other names in `UNIMPLEMENTED_TEXT_METHODS`
  (`crates/busty-typeck/src/lib.rs`) are `BUSTY002`
  (`refusals/path_unimplemented_method.rs`) rather than `E0599`, which would tell
  the reader no such method exists on a type rustc's library has it on.
  `with_extension` was on that list and is implemented now, on `Path` and on
  `PathBuf`: the last component's extension is replaced, an empty one takes the
  dot with it (`foo.rs` → `foo`), and a last component that is not a file name
  (`/`, `.`, `..`, the empty path) is answered as written. `p42_path_ffi` prints
  the whole 26-path table through it twice, once with an extension and once with
  an empty one, beside rustc's own answers.
- **`Command::status` gives a `piped()` stream no reader.** rustc keeps the pipe
  open for the lifetime of the `Child` it hands back and drops it when that is
  dropped; this build has no `Child`, so a `piped()` stream under `status` goes to
  `/dev/null` and a child that writes more than a pipe's buffer finishes here where
  rustc's waits forever. `inherit` (the default) and `null` are the same on both
  sides, and `output()` still captures both streams. `process::exit` ends the
  process with the caller's status without unwinding, which is rustc's contract,
  and there is nothing buffered to lose because every print writes its sink out
  when the statement ends.
- **`if let` is the `match` it means.** `if let PAT = EXPR { A } else { B }` is
  lowered to `match EXPR { PAT => A, _ => B }` (and `while let` to a `loop` whose
  clause `break`s), so everything a `match` does is what an `if let` does: the
  scrutinee is read once, a payload a pattern binds moves out of it, the bindings
  are dropped where the arm ends, and a scrutinee type the pattern cannot fit is
  the pattern's own `E0308`. A let-chain carries the `else` to every clause, which
  is rustc's lowering too, so only the copy that the failing clause reaches runs.
  What follows from the `match` is this build's type inference and not rustc's: an
  `Option` written as a bare `Some(1)` takes its payload's type from the place it
  is used, and an `if let`/`match` scrutinee is no such place, so
  `if let Some(x) = Some(1) { … }` is `E0282` here where rustc infers `i64` from
  the pattern — give the scrutinee a binding or an annotation. An irrefutable
  pattern compiles, which is what rustc does after its `irrefutable_let_patterns`
  warning. A `||` in a chain (`if let A = x || y`) is refused by name, as rustc
  refuses the shape itself.

## Adding a case

Add a `pNN_name.rs` with a `fn main` and its row in `programs.tsv`, and — if it
prints — nothing else: the test finds it by name. There is no `[[bin]]` entry to add.
`Cargo.toml` used to carry one per program, and that table was the one seam in the
corpus a merge could break without a conflict: it merged by `union`, both branches
wrote the same `[[bin]]` header, the identical header merged once and both
`name =` keys landed under it — two programs in one block, one binary silently gone,
and a manifest that still parsed. Two pull requests lost their green to it. Cargo
discovers `src/bin/<name>.rs` as `<name>` (and `src/bin/<name>/main.rs` as `<name>`)
on its own, so the table was deleted rather than merged, and
`scripts/compiler_corpus.py --check` fails if one comes back. No count
moves (`compiler/corpus/floor.tsv` states minima and the writer raises them) and the
table above is not yours to edit: the writer re-renders it from `programs.tsv` on
master, and for up to an hour it is one row behind its file. A crate with modules adds a
directory `pNN_name/` whose root is `main.rs` and
whose other `.rs` files are the modules it declares; a module file beside
`src/bin/pNN_name/main.rs` is `src/bin/pNN_name/<module>.rs`, and one declared by
that module is `src/bin/pNN_name/<module>/<child>.rs`. A refusal case needs a file
in `refusals/` **and** a row in `refusals.tsv`, because a refusal nothing asserts is
a claim nothing holds.