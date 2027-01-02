//! The phase order, the seams, and the link.
//!
//! Everything here is a boundary: each phase is called in order with the types the
//! next phase needs, each refuses with a coded diagnostic when it is not built,
//! and the session records the order it actually ran so a test can compare it
//! against the documented one.
//!
//! The one path that runs end to end today is the vertical slice of
//! `docs/busty-compiler-architecture.md` §12: a crate whose `main` prints one
//! string literal. Everything else stops at a coded refusal — `BUSTY002` for a
//! construct this build does not implement, `E0428`/`E0580`/`E0601` where rustc
//! has a code for the error itself — and the refusal names what it met.
//!
//! ## The stamps
//!
//! A run can be asked to record `VmHWM` (the kernel's peak resident set) at every
//! phase boundary, through `BUSTY_PHASE_STAMPS=<path>`. The point is not the
//! numbers at this size — they are a debug build of a compiler compiling five
//! lines — but that the instrument exists before the compiler is big enough to
//! need it: a phase that retains more than its budget shows up on the same commit
//! that adds the retention, in the run's own artifact, rather than a year later in
//! a profile.
//!
//! Each boundary also carries a clock: `us`, microseconds since the run started,
//! and `dur_us`, the microseconds since the boundary before it. The memory columns
//! answer what a phase holds; without these two, no artifact in the repo answered
//! what a phase *cost*, and a wall regression had to be bisected from outside the
//! compiler.
//!
//! What the stamps are *not* is a monotone series. `VmHWM` reads as a high-water
//! mark, but the kernel lowers it when reclaim runs (`reset_mm_hiwater_rss`), so a
//! reading can come in under the one before it — this test caught exactly that on
//! a busy host, 5432 kB then 5344 kB on the same process. So the artifact prints
//! every reading beside the run's maximum, and the test checks the property that
//! survives: every phase stamped once, in the documented order, each one a real
//! reading rather than a zero.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use busty_codegen::{Backend, CodegenItem, LlvmBackend, NativeBackend, Object};
use busty_diag::{Code, Diags, ErrorFormat};
use busty_mono::InstanceIndex;
use busty_span::{FileId, Footprint, SourceMap, Span};
use busty_store::{def_kind, def_sig, hir_kind, BodyData, Counts, DefId, DefRow, ElemTy, HirNode, Store, Ty};
use busty_syntax::{
    BodyInner, BodyTree, Derive, Expand, ExprKind, FmtExpr, Frontend, ItemData, ItemTree, LetPatStmt, LetStmt, StmtForm,
};
use busty_typeck::{build_coherence, check_body, check_item_const, ParamName};

use crate::cli::{CrateType, Invocation, Print};
pub use crate::embedded::*;
use crate::Status;

/// The formatting floor this compiler ships, written in the language it compiles.
///
/// `core::fmt` is the widest surface in the tree it targets — 221 references across
/// 42 crates — and it is what `println!`, `format!`, `assert_eq!` and every error
/// type are built on. This build reads no dependency's metadata, so the traits and
/// the `Formatter` have to exist somewhere: they are parsed here, beside the crate
/// root, and registered through the same path every other item takes.
///
/// What is here is the *surface*. The leaves that touch memory — the sink, the
/// integer and bool conversions, the byte append — are intrinsics the compiler
/// lowers (`Method` bodies that are empty `loop {}` below are markers, replaced at
/// type checking by the intrinsic the method's own name selects).
///
/// `fmt::Result` is a nominal enum of its own: `Ok(())` or `Err(Error)`, declared
/// under `core::fmt`, so a `std::io::Result` — a differently-declared type with a
/// different `DefId` — can never satisfy it and the reverse holds too. The two
/// share a shape and not an identity, which is exactly the rule the acceptance has
/// to keep.

/// `core::any::Any`: the trait whose one question is "which type is this really",
/// and the blanket row that answers it for every type.
///
/// The row is rustc's: one `impl<T: ?Sized + 'static> Any for T` reaching every
/// `T`, with `type_id`'s body the *instantiated* type's identity. So `x.type_id()`
/// on a `Val` is `TypeId::of::<Val>()`, and `(&x).type_id()` is the same number —
/// rustc's probe list asks the receiver's own type for a `self` receiver and a
/// borrow of it in the same rank, so the `&self` row for `Val` is what a `&Val`
/// receiver finds, not the `&self` row for `&Val`.
///
/// Spliced only for a crate that writes `Any`: a program naming none of it parses
/// none of it, and the row costs nothing in every compile that does not.

/// `core::arch`: the target's intrinsics, one module per architecture — 266 lines of
/// vector types and exact lane arithmetic that only a crate writing `use
/// core::arch::x86_64::__m128i;` (or a `__m*`/`_mm_*` name) can reach, and that the
/// standard surface re-exports as `std::arch`. Spliced, like `core::sync::atomic`, by
/// the scan that decides whether the crate names it: the re-export and the module are
/// one decision, or resolution walks an import no program wrote.

/// The floor, from the item after the demand-only `arch` module.

/// Every scalar's full case mapping (`CaseMap` and the four tables it searches —
/// a pair table and a sequence table per direction, 3,037 scalars in 25.5 kB of
/// text): nothing else in `core::char` reads it. Spliced only for a crate that
/// names `to_uppercase`, `to_lowercase` or `CaseMap` — #669 put it in every
/// crate's parse, where `hello` paid ~350 kB of page peak for a table it never
/// touches, and #722 took it out; the size of the table is then a cost only the
/// crates that map text pay.

/// The rest of the floor, after the demand-only case-mapping block.

/// `core::fmt`'s `Debug` builders and `Formatter::pad`, spliced only for a crate
/// that reaches them.
///
/// `Formatter::pad` is the leaf a `Display`/`Debug` body calls to write a value's
/// text, and `debug_struct`/`debug_tuple`/`debug_list` are the builders a `Debug`
/// body fills. None of the four is reached by a name the *program* spells when the
/// body is a derive's: `#[derive(Debug)]` expands to
/// `f.debug_struct(..).field(..).finish(..)` written by the compiler, so the demand
/// key is the crate's own mention of the trait or of the attribute that makes a
/// body — see [`crate::prelude::names_debug`] — and never a builder's method name
/// alone.
///
/// Cut where the arch and `CaseMap` fragments are cut, with one wrinkle: the block
/// starts inside `impl Formatter`, so the head closes that impl after `write_char`
/// and this opens it again. Without the pair the assembled floor in the dropped
/// state is an unclosed impl, and every crate that drops the block refuses with
/// `cannot parse token stream` at `<core>`.

/// The rest of what the `Debug` builders were cut out of: the scalar `Debug`
/// impls, the `fmt` surface that follows them, and the `Hasher` trait this text
/// used to end on. Spliced whether or not the builders were, so a crate that names
/// `Debug` sees the floor it always saw and one that names neither loses only the
/// builders.
/// The scalar `Debug` impls and the two macros that write the integer ones.
///
/// Reached from a *format string* rather than a name: `println!("{:?}", x)` needs the
/// impl for `x`'s type while the crate spells nothing a name scan can read. The gate is
/// the builders' decision — a `#[derive(Debug)]` formats its fields through them — plus
/// a scan of the crate's literals for a `?` placeholder and of its text for the macros
/// that format their arguments with one.

/// `impl Display for` the scalars, which rustc's core writes one width at a time and
/// this build had only for the text types.
///
/// A `Display` body in the ecosystem forwards to its field's own: clap_builder's
/// `impl std::fmt::Display for ValueRange` is `self.start_inclusive.fmt(f)` and
/// `"..".fmt(f)` (`src/builder/range.rs:194`), and with no row for the integer the
/// call was `E0599 no method named fmt found for usize` — the trait is in scope
/// there through the impl header the body is written in, so the row was the only
/// thing missing. `str`, `String` and the error types already carry theirs.
///
/// Each body is the leaf `{}` of that scalar already prints through
/// (`write_int`/`write_uint`/`write_float`/`write_bool`), which is what makes the
/// bytes an impl writes the bytes a format string writes. The widths are the eleven
/// `debug_int!`/`debug_uint!` cover: `Display for i128`/`u128` needs a leaf that
/// prints a value wider than the one `write_int` takes, and `Debug` has the same gap.
///
/// Spliced only for a crate that names `Display`: a body reaches these rows by
/// writing `impl … Display for …`, and no crate writes that header without the word.

/// `core::fmt`'s four radix traits — `Octal`, `LowerHex`, `UpperHex`, `Binary` —
/// and rustc's rows for the twelve integer widths.
///
/// A placeholder's type character does not reach these rows: `{:x}` of an integer
/// is a leaf of its own, and `busty_spec_integer` prints the digits, the `0x` a
/// `#` asks for and a negative's two's complement at the type's own width. What
/// needs them is the **named** use — a crate's own `impl LowerHex for ItsType`
/// forwarding to an integer, a bound `T: Octal` in a signature, and
/// `LowerHex::fmt(&x, f)` in a body. That is how `quote`'s
/// `IdentFragmentAdapter<T: IdentFragment>` is written, and the eight errors that
/// shape cost it were these four names not existing at all.
///

/// [`CORE_PRELUDE_AFTER_FMT`] after the scalar `Debug` impls: the close of `core::fmt`.

/// `alloc`'s rows for the box: one `PartialEq` and one `Clone` that forward to
/// the pointee, and the text box's own `Clone`.
///
/// These are the three rows rustc writes, and they are *one per trait* rather
/// than one per trait and pointee shape because a box's self type matches
/// generically: `impl<T: PartialEq> PartialEq for Box<T>` answers
/// `Box<str>: PartialEq`, `Box<i32>: PartialEq` and `Box<Box<str>>: PartialEq`
/// through the pointee the subject carries. What made that impossible until now
/// was the bound solver — `implementers_of` filed a box impl under the one
/// pointee it was written with and `match_template_in` had no arm to read a
/// pointee at all — not a missing row, so spelling `impl PartialEq for
/// Box<str>` here would have papered over the arm and still refused `Box<i32>`.
///
/// `impl Clone for Box<str>` is a row of its own for rustc's own reason: `str`
/// is not `Clone` (this build answers the same, see `marker_on_text`), so the
/// generic row cannot reach the text box. Its body takes the `&str` view the box
/// owns rather than reading the block out of `*self`, which this build refuses as
/// a value read through a reference.
///
/// Spliced only for a crate that names `Box`: a bound on a boxed type is a
/// question only a crate that writes one can ask, and `hello` names none.

/// `core::str`'s module: the `FromStr` impls, the scalar iterators and `ParseError`.
///
/// Split out of [`CORE_PRELUDE_AFTER_FMT`] the way [`CORE_ARCH`] and the case map were,
/// so the text stays where it was inside `pub mod core`. Twelve of its bodies exist so a
/// crate can `parse`; a crate that spells none of them pays for none of it.

/// [`CORE_PRELUDE_AFTER_FMT`] after the `core::str` module.
/// `core::num`: the integer wrappers, the float kinds and the conversion error.
///
/// Split out of the part that carried it and spliced between that part's halves. The
/// part also carries `core`'s closing braces: pushed after the whole of it, `pub mod
/// num` sits at the crate root and every `core::num` name refuses while the floor's
/// bytes look right.

/// [`CORE_PRELUDE_AFTER_FMT`] after the `core::str` module.
/// `core::ptr`: the non-null wrapper and the module's free functions, spliced for a
/// crate that names `ptr` or `NonNull` (see `names_ptr`).
///

/// The floor, from `core::usize` on.
/// `core::usize` and `core::isize`: the modules rustc re-exports the
/// primitives' constants under, so `use core::usize;` names one.
///
/// These two are spliced with the floor rather than on demand because they were
/// already here: a crate that reached either by a glob (`use core::{usize, isize};`)
/// resolved nothing in them before and resolves nothing in them now, so filling
/// them costs a name scan nothing and takes no path away from a crate that has one.
/// The other twelve primitives' modules are [`CORE_PRIM_MODULES`].

/// `core::u8` … `core::f64`: the primitive modules rustc's `int_module!` and
/// `float_module!` generate, each holding the type's own `MIN` and `MAX` and
/// nothing else.
///
/// `core::u32::MAX` is the deprecated spelling of `u32::MAX` and a crate writes it
/// where the type is not the subject: memchr 2.8.3 answers a `usize` that will not
/// fit a `u32` with `core::u32::MAX`, and refused here with "`core` ships as a
/// module and `u32` is not built in it yet". Each constant is the type's own
/// associated constant rather than a literal, so its value is the one the length
/// and initialiser folders already answer for `u32::MAX` — and the type of each
/// module's constant is the module's own primitive, as rustc declares it.
///
/// Spliced only for a crate that writes one of the paths
/// ([`crate::prelude::names_primitive_modules`]): the block is 24 constants, and a
/// crate that names none of the modules resolves nothing in them. `usize` and
/// `isize` are not here — they are in [`CORE_PRELUDE_AFTER_PTR`], which the floor
/// always carries.

/// `core::hint`: the two functions whose bodies are promises rather than work.

/// `core::marker`: the two auto traits and `PhantomData`.
///
/// Spliced for a crate that names one of them, or whose demand keeps `thread`/`sync` —
/// those fragments bound a parameter with `Send`/`Sync` in their own text.

/// `core::slice`, in one block with the two items a crate can ask for by name.
///
/// One block and one module, because a crate has one `core::slice`: two of them in
/// one splice are `E0428` on a program rustc accepts, and the two items are asked
/// for independently — `proc-macro2` and syn write `Iter`, `anyhow` and ryu write
/// `from_raw_parts`. The price of the arrangement is that a crate naming one parses
/// the other's text: four lines for `Iter`'s crates and twenty for
/// `from_raw_parts`'s, which is under the page-peak spread this floor is measured in.
/// The alternative — two blocks and one opening brace — puts a stub in a block whose
/// owner no `pub mod` names, and `scripts/stub_body_audit.py` reads ownership from
/// the block's text.
///
/// `from_raw_parts` is refused by no crate that writes it any more: the answer is the
/// pointer and the length as the pair a slice already is, lowered by the backend
/// ([`busty_store::Intrinsic::SliceFromRawParts`]) rather than called, which is why
/// its body is a stub. rustc's signature carries a named lifetime; this build's
/// references carry the place they borrow rather than a region, so `'static` is what
/// a caller can hold.
///
/// `Iter<'a, T>` is the borrowed walk of a slice, as a value a program can name,
/// hold in a field and step.
///
/// `Iter` is the cursor `str::Chars` already is for text — a view and an offset —
/// and its `next` is source rather than a lowering, so a `for` loop over one is the
/// same call a hand-written `loop { match it.next() }` makes. The item is `&'a T`,
/// which what rustc answers: a slice's iterator copies nothing.
///
/// The checker builds this value where a sequence's own `.iter()` is written in a
/// position that names the type (`iter.rs`'s `slice_iter_value`), so `.iter()` on a
/// place names this instead of materialising a copy of the sequence; every other
/// `.iter()` keeps the lowering it had. `proc-macro2`'s `RcVec::iter` and syn's
/// `Punctuated` both write the type in a signature, which is the wall this clears.
///
/// Spliced only for a crate that writes one of the two names, like every other core
/// module whose items a crate has to spell.

/// [`CORE_PRELUDE_AFTER_PTR`] after the `core::marker` module: `core::iter`.

/// `core::iter::{Map, Cloned, Copied, Flatten, Peekable}`: the adaptors a crate
/// may name as a *type*, spliced only for a crate that writes one of them.
///
/// `clap_builder` holds `Map<Flatten<vec::IntoIter<Vec<AnyValue>>>, fn(AnyValue) ->
/// T>` in a struct field and steps it with `next()`/`next_back()`, so the names have
/// to resolve and the values have to be storable, movable and steppable. This
/// build's iterator is the sequence a chain materialised — a chain bound to a name
/// is already a `Vec` of its items, `next` takes from the front of it and
/// `next_back` from the end — so each name *is* that vector, and the declarations
/// below are only what makes the name resolve in an import and a type path. The
/// item is read from the written arguments by `busty-resolve`'s `adaptor_ty`, which
/// a declaration's field type and a body's annotation both ask.
///
/// A `Struct`'s definition cannot be a `type` item, and a field of `Vec<I::Item>`
/// is a projection this build refuses, so the declarations carry no fields: the
/// layout every use of them has is the materialised sequence's own.

/// `core::iter::ExactSizeIterator`, spliced only for a crate that names it.
///
/// It sits between `DoubleEndedIterator` and `FusedIterator` in `core::iter`, so
/// the two halves of that module are one const on either side of this one: the
/// splice point is a place the text may be cut, never a change of what a crate
/// that names the trait sees. `hello` names neither this trait nor the iterator
/// type below, and always-spliced the pair cost it **+38 kB** of page peak over 40
/// paired reps (8/40 negative) plus two rows in `prelude_rows` — which is most of
/// the margin this row has.

/// The concrete hashers `core::hash` carries — `SipHasher13` (rustc's
/// `DefaultHasher`), `Fnv`, their `BuildHasher`s and the `DefaultHasher` alias —
/// spliced only for a crate that names one, or that keeps the `collections`
/// surface, whose `HashMap`/`HashSet` default `S = RandomState`.

/// The floor after the hashers: the `Hash` trait and the impls a derive reaches.
/// `char`'s own width and digit answers: `len_utf8`, `len_utf16` and `to_digit`.
///
/// The predicates rustc gives `char` are range tests and are lowered by the
/// checker (`typeck`'s `char_in_ranges`); these three need arithmetic, so they
/// are floor functions the checker calls by name, exactly as `is_lowercase_char`
/// is. All three are rustc's own definition rather than an approximation: the
/// UTF-8 length is the lead byte's class, the UTF-16 length is one word below
/// U+10000 and two above it, and `to_digit` is rustc's radix table with its
/// `None` for a scalar no radix admits.
///
/// Spliced only for a crate that writes one of the three names.


/// The scalar leaves' own `Clone`, `Default` and `Hash` rows, spliced only for a crate
/// that names one of them.
///
/// They are the impls rustc's core writes one by one, and what a generic body
/// dispatches to when its parameter settles on a number — a derived `Clone` over
/// `T` clones through `T`'s impl at the instantiation. A crate that writes none of
/// `Clone`, `Default`, `Hash`, `clone`, `default` or `hash` has no call a row here
/// could answer, and paid for 70 lines of them on every compile: `hello` is that
/// crate. The keys are the names this text declares
/// ([`crate::prelude::declared_row_names`]), read out of it rather than written
/// down, so a row added here cannot go unlisted.


/// The rest of `core`, from the item after the demand-only `sync` re-export.
///
/// Split here rather than at the end of the module so the re-export stays the item
/// it always was, in the place `core::sync` has always been declared: the block is
/// spliced back between these two texts when a crate names an atomic, and left out
/// of the floor when it does not.

/// The two `core` modules that are re-exports of the `alloc` crate: `Layout` and
/// `Borrow`. Spliced only for a crate that reaches the alloc crate's surface, and
/// inside `core`'s braces because that is where the modules are.
///
/// rustc declares `Layout` in `core::alloc` and `Borrow` in `core::borrow`, and
/// this build declares both once beside the allocator — so each re-export has to be
/// spliced with the alloc crate's text or not at all.

/// What a crate that does not reach the `alloc` crate's surface gets in its place:
/// a module with the name and nothing in it, so `extern crate alloc;` still binds
/// something and a name inside it is refused by the shipped-module sentence rather
/// than reported unresolved.

/// The `alloc` crate's surface, opened. Its members are [`ALLOC_CRATE_MEMBERS`] and
/// its closing brace is [`ALLOC_CRATE_CLOSE`], because the demand-only `rc`, `sync`,
/// `collections` and `ffi` modules are spliced between them.

/// The empty `alloc::vec` module: what a crate that names only `Vec` reaches, and
/// the module `use alloc::vec::Vec;` needs to exist. The type the walk is declared
/// in is [`ALLOC_VEC_INTO_ITER`], spliced instead when a crate names it — `hello`
/// names no iterator type and must not parse either.

/// `alloc::vec::IntoIter` is a type a program can bind, hold in a field and step,
/// so it is a declaration rather than the alias to `Vec` it used to be: the
/// checker builds this value where a position names it (`typeck`'s
/// `vec_into_iter_value`), and a `Struct`'s definition cannot be a `type` item.
/// One name in one module — an alias beside the struct would be a second spelling
/// of the same type, and `locate` would resolve whichever it found first.


/// `core::string_bytes`: the failure `String::from_utf8` reports, as a type.
///
/// Spliced into every crate: `use alloc::string::FromUtf8Error;` is a name a real
/// crate writes and the import has to answer, whatever the crate names. rustc
/// carries a `Utf8Error` in this struct; that type is demand-gated (#703), so this
/// build carries the offset instead and rebuilds the value in
/// `core::string_bytes_ctors`, which is spliced with the text surface.

/// The `alloc::string` constructors that take a byte buffer, and the one method on
/// the failure that names a gated type. Spliced only when the crate reaches the text
/// surface: they name `std::str::Utf8Error`, which is demand-gated (#703), so this
/// block and `wants.text` are one decision — a crate that calls `String::from_utf8`
/// writes `from_utf8`, which is in `TEXT_NAMES`.

/// The `alloc` crate's `rc` module, spliced only when `std::rc` is.

/// The `alloc` crate's `sync`, `collections` and `ffi` modules: each re-exports the
/// `std` module's own items and declares nothing, so a crate that writes
/// `use alloc::sync::Arc;` binds the one `Arc` this build has. rustc declares these
/// types in `alloc` and re-exports them from `std`; this build declares them in
/// `std`, so the direction is the reverse and the identity is a `pub use` either way.
///
/// Spliced only when the crate names something in them, and only together with the
/// `std` fragment they name — see `crate::prelude::alloc_modules`.



/// `core::sync::atomic`: rustc's defining module for the atomics, which this build
/// models at every width it has — declared under `std` for the same reason `Result`
/// is. The re-export names each item rather than globbing, so a width added under
/// `std` is invisible here until it is written out: the six sub-word widths landed
/// without this line and `core::sync::atomic::AtomicU32` stayed refused while
/// `std::sync::atomic::AtomicU32` compiled.
///
/// Spliced by the same scan that decides the `"sync"` fragment (see
/// [`crate::prelude::names_atomic`]), because this re-export names
/// `crate::std::sync::atomic`: an always-spliced floor that carried it kept 963 lines
/// of atomics, `Mutex`, `RwLock` and their kernel stubs in every crate's parse,
/// which a `fn main()` that names none of them paid for on every compile.

/// What a crate reaches that the floor has to carry for it.
///
/// Every field is a demand-only part of the floor whose import somebody has to
/// decide for: the floor may not name a module the demand rule can elide, so each
/// of these is spliced exactly when the crate's own words say it is wanted.
///
/// `core::mem`, spliced only when the crate reaches it: 5597 bytes of floor that a
/// program naming none of it should not parse. Cut out of the floor by the demand
/// split; the text is unchanged.
///
/// `size_of_val` and `align_of_val` carry rustc's `T: ?Sized`, and nothing else
/// here does: the width of a value reached through a slice or a `str` is read off
/// the fat pointer's length word, so the type argument never has to be a sized
/// one — and without the relaxation `size_of_val("abc")`, a program rustc runs,
/// is `E0277` in this build.

/// `core::cmp`, spliced only when the crate reaches it: 3351 bytes of floor that a
/// program naming none of it should not parse. Cut out of the floor by the demand
/// split; the text is unchanged.

/// `core::ops`, spliced only when the crate reaches it: 4288 bytes of floor that a
/// program naming none of it should not parse. Cut out of the floor by the demand
/// split; the text is unchanged.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Floor {
    /// The `alloc` crate's whole surface: `Layout`, `alloc::alloc`, `ToOwned`,
    /// `Borrow`, `ToString`, the impls that answer them and the `core`/`std`
    /// re-exports that name them. One flag, because a crate that reaches any part
    /// of it reaches the module the others are re-exported from.
    pub alloc_crate: bool,
    pub alloc_rc: bool,
    /// `core::{mem, cmp, ops}`: the three small modules a crate that names none of
    /// their items does not parse (see `prelude::SmallModules`).
    pub mem: bool,
    pub cmp: bool,
    pub ops: bool,
    pub atomic: bool,
    pub arch: bool,
    pub casemap: bool,
    /// The concrete hashers `core::hash` carries.
    pub hash: bool,
    /// `core::str` and the surface's `std::str` copy of it: one decision, because that
    /// fragment re-exports this module.
    pub text: bool,
    /// `core::ptr`'s `NonNull` and free functions, and `std::ptr`'s re-export.
    pub ptr: bool,
    /// `core::fmt`'s `Debug` builders and `Formatter::pad`, which a derive's body
    /// reaches without the crate naming the method it calls.
    pub builders: bool,
    /// `core::num`, `core::hint` and `core::marker`: modules a crate that names none of
    /// their items resolves nothing in.
    pub num: bool,
    pub hint: bool,
    pub marker: bool,
    /// The scalar `Debug` impls, which are reached from a format string and not a name.
    pub debug_format: bool,
    /// The scalar `Display` impls, which a `Display` body reaches by forwarding
    /// (`self.0.fmt(f)`) and no format string does: `{}` of a number is a leaf.
    pub display_rows: bool,
    /// `core::fmt`'s four radix traits and the integer rows for them, which a
    /// crate reaches only by naming one: a `{:x}` of an integer is a leaf, so
    /// nothing but `impl LowerHex for …`, a `T: Octal` bound or
    /// `Binary::fmt(&x, f)` needs the surface at all.
    pub radix: bool,
    /// `alloc`'s rows for the box — `PartialEq` and `Clone` forwarding to the
    /// pointee, and the text box's own `Clone`. Only a crate that names `Box` can
    /// ask a bound on one, and `hello` names none.
    pub box_rows: bool,
    /// The scalar `Clone`/`Default`/`Hash` rows, which a call reaches by name:
    /// `x.clone()`, `u8::default()`, a `#[derive(Hash)]`.
    pub scalar_rows: bool,
    pub proc_macro: bool,
    /// `core::iter::ExactSizeIterator`: a trait a crate names, not one every compile
    /// should parse. Always spliced, the pair cost `hello` +38 kB of page peak over
    /// 40 paired reps (8/40 negative) and two floor rows in the phase stamps; the
    /// splice takes both back.
    pub exact_size: bool,
    /// `core::iter::{Map, Cloned, Copied, Flatten}`, the four adaptors a crate may
    /// name as a type: a crate holds one in a struct field, and no crate that does
    /// not write one of the names parses them.
    pub iter_adaptors: bool,
    /// `alloc::vec::IntoIter`, the owned walk of a vector: only a crate that writes
    /// the type parses it.
    pub vec_into_iter: bool,
    /// `char`'s width and digit answers (`core::char_pred`): only a crate that
    /// writes `len_utf8`, `len_utf16` or `to_digit` parses them.
    pub char_predicates: bool,
    /// `core::slice::Iter`, the borrowed walk of a slice: named in a signature by
    /// `proc-macro2`'s `RcVec::iter` and syn's `Punctuated`, and parsed by no crate
    /// that does not write it.
    pub slice_iter: bool,
    /// `core::slice::from_raw_parts`, the pointer-and-length constructor: written
    /// by `anyhow`'s `Buf::as_str` and by every crate that hands a buffer back as
    /// a slice, and parsed by no crate that does not write it. Its item lives in
    /// the module [`Self::slice_iter`] may also open, so the two flags decide one
    /// module between them.
    pub slice_parts: bool,
    pub alloc: crate::prelude::AllocModules,
    /// Whether this crate is a `--crate-type proc-macro` build. It is the one
    /// thing that decides *which* `proc_macro` surface is spliced: outside a
    /// proc-macro build every bridge member is a panic (rustc's own answer, and
    /// what a program that touches the API gets there), and inside one the crate
    /// *is* the macro, so the surface has to hold and walk real token trees.
    pub proc_macro_build: bool,
    /// `core::any::Any`: the trait and its blanket row. Named by a crate that
    /// imports it and by no crate that does not, so it costs a compile nothing
    /// until a program writes the name.
    pub any: bool,
    /// The primitive modules [`CORE_PRIM_MODULES`] declares — `core::u32` and its
    /// eleven siblings, each with the type's `MIN` and `MAX`. Named by a crate that
    /// writes one of those paths and by no crate that does not: a program that
    /// writes `u32` in a type resolves nothing in the module, so the twenty-four
    /// constants are parsed only by the crate that asked for the module.
    pub prim_mods: bool,
}

impl Floor {
    /// The blocks this floor is built from, in splice order.
    ///
    /// One list, used by both the splice and the demand closure: a block that is
    /// spliced is a block whose bodies can be reached, and the two questions have
    /// to be asked of the same set or the closure protects a text nobody parsed.
    /// Every part, for a crate whose text can no longer be scanned: the superset is
    /// what such a crate is given rather than a surface an unread file halves.
    fn every() -> Floor {
        Floor {
            alloc_crate: true,
            alloc_rc: true,
            mem: true,
            cmp: true,
            ops: true,
            atomic: true,
            arch: true,
            casemap: true,
            hash: true,
            ptr: true,
            builders: true,
            scalar_rows: true,
            text: true,
            num: true,
            hint: true,
            marker: true,
            debug_format: true,
            display_rows: true,
            radix: true,
            box_rows: true,
            proc_macro: true,
            exact_size: true,
            iter_adaptors: true,
            slice_iter: true,
            slice_parts: true,
            vec_into_iter: true,
            char_predicates: true,
            alloc: crate::prelude::AllocModules { sync: true, collections: true, ffi: true },
            proc_macro_build: false,
            any: true,
            prim_mods: true,
        }
    }
}

/// The floor text this crate is built with: the `alloc` crate's `rc` module is
/// spliced only when the crate reaches `std::rc`.
///
/// An always-spliced floor may not name a demand-only module: `alloc::rc` is
/// `pub use crate::std::rc::{Rc, Weak}` and `core::sync::atomic` is a re-export of
/// `crate::std::sync::atomic`, and resolution walks those imports whether or not a
/// program wrote them — so each re-export and the module it reaches have to be
/// decided together, by the same word scan that decides the fragment. A crate that
/// never names `Rc`, `Weak` or an atomic pays for none of them.
/// Each part of the floor with its text and whether `wants` splices it, in the order
/// [`core_prelude`] writes them: the report a floor landing reads its own cost from.
fn floor_parts(wants: Floor) -> Vec<(&'static str, &'static str, bool)> {
    // The `alloc` crate's surface is one decision, and the parts inside it are only
    // spliced when it is: `alloc_rc`, `alloc_sync`, `alloc_collections` and
    // `alloc_ffi` all name `crate::__busty_alloc_crate`, which the elided arm
    // replaces with an empty module. Reporting one of them as spliced for a crate
    // that got `ALLOC_CRATE_EMPTY` would price text no crate parses.
    let with_alloc = wants.alloc_crate;
    vec![
        ("core", CORE_PRELUDE(), true),
        ("any", CORE_ANY(), wants.any),
        ("arch", CORE_ARCH(), wants.arch),
        ("casemap", CORE_CASEMAP(), wants.casemap),
        ("builders", CORE_FMT_BUILDERS(), wants.builders),
        ("str", CORE_STR(), wants.text),
        ("num", CORE_NUM(), wants.num),
        ("hint", CORE_HINT(), wants.hint),
        ("marker", CORE_MARKER(), wants.marker),
        ("debug", CORE_DEBUG_IMPLS(), wants.builders || wants.debug_format),
        ("display", CORE_DISPLAY_IMPLS(), wants.display_rows),
        ("radix_impls", CORE_RADIX_IMPLS(), wants.radix),
        ("box_rows", CORE_BOX_ROWS(), wants.box_rows),
        ("iter_adaptors", CORE_ITER_ADAPTORS(), wants.iter_adaptors),
        ("prim_modules", CORE_PRIM_MODULES(), wants.prim_mods),
        ("exact_size", CORE_EXACT_SIZE_ITER(), wants.exact_size),
        ("slice", CORE_SLICE(), wants.slice_iter || wants.slice_parts),
        ("hashers", CORE_HASHERS(), wants.hash),
        ("char_predicates", CORE_CHAR_PREDICATES(), wants.char_predicates),
        ("scalars", CORE_SCALAR_ROWS(), wants.scalar_rows),
        ("atomic", CORE_ATOMIC(), wants.atomic),
        ("alloc_reexports", CORE_ALLOC_REEXPORTS(), with_alloc),
        ("alloc_base", ALLOC_CRATE_BASE(), with_alloc),
        ("alloc_vec_into_iter", ALLOC_VEC_INTO_ITER(), with_alloc && wants.vec_into_iter),
        ("alloc_vec_module", ALLOC_VEC_MODULE(), with_alloc && !wants.vec_into_iter),
        ("alloc_empty", ALLOC_CRATE_EMPTY(), !with_alloc),
        ("alloc_rc", ALLOC_CRATE_RC(), with_alloc && wants.alloc_rc),
        ("alloc_sync", ALLOC_CRATE_SYNC(), with_alloc && wants.alloc.sync),
        ("alloc_collections", ALLOC_CRATE_COLLECTIONS(), with_alloc && wants.alloc.collections),
        ("alloc_ffi", ALLOC_CRATE_FFI(), with_alloc && wants.alloc.ffi),
        ("alloc_members", ALLOC_CRATE_MEMBERS(), with_alloc),
        ("alloc_close", ALLOC_CRATE_CLOSE(), with_alloc),
        ("proc_macro", crate::prelude::proc_macro_surface(), wants.proc_macro),
    ]
}

/// The floor text a crate is built with, with the demand set closed over it.
///
/// A spliced body imposes what its text calls: `Cell::take` is
/// `self.replace(T::default())`, so a crate that writes `Cell` and `take` and never
/// writes `Default` still needs the scalar `Default` rows. The closure reads the
/// text that was actually built rather than a second list of blocks — the same pass
/// that assembles the floor answers the question, so a block added to the splice is
/// read by the closure the same day, with nothing to keep in step.
pub(crate) fn core_prelude(wants: Floor) -> String {
    if wants.scalar_rows {
        return splice_floor(wants);
    }
    let text = splice_floor(wants);
    if !crate::prelude::floor_text_reaches_scalar_rows(&text) {
        return text;
    }
    splice_floor(Floor { scalar_rows: true, ..wants })
}

/// One pass of the splice, with the scalar rows exactly as `wants` says.
fn splice_floor(wants: Floor) -> String {
    let stripped = |body: &str| crate::prelude::without_comment_lines_len(body);
    let mut text = String::with_capacity(
        stripped(CORE_PRELUDE())
            + stripped(CORE_ANY())
            + stripped(CORE_STRING_ERROR())
            + if wants.mem { stripped(CORE_MEM()) } else { 0 }
            + if wants.cmp { stripped(CORE_CMP()) } else { 0 }
            + if wants.ops { stripped(CORE_OPS()) } else { 0 }
            + stripped(CORE_PRELUDE_AFTER_ARCH())
            + stripped(CORE_PRELUDE_AFTER_CASEMAP())
            + if wants.builders { stripped(CORE_FMT_BUILDERS()) } else { 0 }
            + if wants.builders || wants.debug_format { stripped(CORE_DEBUG_IMPLS()) } else { 0 }
            + if wants.display_rows { stripped(CORE_DISPLAY_IMPLS()) } else { 0 }
            + if wants.radix { stripped(CORE_RADIX_IMPLS()) } else { 0 }
            + stripped(CORE_PRELUDE_AFTER_FMT())
            + if wants.box_rows { stripped(CORE_BOX_ROWS()) } else { 0 }
            + if wants.num { stripped(CORE_NUM()) } else { 0 }
            + if wants.text { stripped(CORE_STR()) } else { 0 }
            + if wants.ptr { stripped(CORE_PTR()) } else { 0 }
            + stripped(CORE_PRELUDE_AFTER_PTR())
            + if wants.prim_mods { stripped(CORE_PRIM_MODULES()) } else { 0 }
            + if wants.hint { stripped(CORE_HINT()) } else { 0 }
            + if wants.marker { stripped(CORE_MARKER()) } else { 0 }
            + stripped(CORE_PRELUDE_AFTER_MARKER())
            + if wants.iter_adaptors { stripped(CORE_ITER_ADAPTORS()) } else { 0 }
            + if wants.exact_size { stripped(CORE_EXACT_SIZE_ITER()) } else { 0 }
            + stripped(CORE_PRELUDE_AFTER_EXACT_SIZE_ITER())
            + if wants.text { stripped(CORE_STR()) } else { 0 }
            + if wants.text { stripped(ALLOC_STRING_BYTES()) } else { 0 }
            + if wants.scalar_rows { stripped(CORE_SCALAR_ROWS()) } else { 0 }
            + stripped(CORE_PRELUDE_AFTER_SCALARS())
            + if wants.casemap { stripped(CORE_CASEMAP()) } else { 0 }
            + if wants.hash { stripped(CORE_HASHERS()) } else { 0 }
            + if wants.slice_iter || wants.slice_parts { stripped(CORE_SLICE()) } else { 0 }
            + if wants.char_predicates { stripped(CORE_CHAR_PREDICATES()) } else { 0 }
            + stripped(CORE_PRELUDE_AFTER_SYNC())
            + if wants.arch { stripped(CORE_ARCH()) } else { 0 }
            + if wants.alloc_crate {
                stripped(CORE_ALLOC_REEXPORTS())
                    + stripped(ALLOC_CRATE_BASE())
                    + if wants.vec_into_iter { stripped(ALLOC_VEC_INTO_ITER()) } else { stripped(ALLOC_VEC_MODULE()) }
                    + stripped(CORE_PRELUDE_AFTER_ALLOC_VEC())
                    + stripped(ALLOC_CRATE_MEMBERS())
                    + stripped(ALLOC_CRATE_CLOSE())
            } else {
                stripped(ALLOC_CRATE_EMPTY())
            }
            + if wants.alloc_crate && wants.alloc_rc { stripped(ALLOC_CRATE_RC()) } else { 0 }
            + if wants.atomic { stripped(CORE_ATOMIC()) } else { 0 }
            + if wants.alloc_crate && wants.alloc.sync { stripped(ALLOC_CRATE_SYNC()) } else { 0 }
            + if wants.alloc_crate && wants.alloc.collections { stripped(ALLOC_CRATE_COLLECTIONS()) } else { 0 }
            + if wants.alloc_crate && wants.alloc.ffi { stripped(ALLOC_CRATE_FFI()) } else { 0 }
            + if wants.proc_macro { stripped(crate::prelude::proc_macro_surface()) } else { 0 },
    );
    crate::prelude::push_without_comment_lines(&mut text, CORE_PRELUDE());
    // `core::any`'s trait is inside the module `CORE_PRELUDE` opens, so the
    // fragment that closes it is this one — and a crate that does not name `Any`
    // gets the closing brace alone.
    if wants.any {
        crate::prelude::push_without_comment_lines(&mut text, CORE_ANY());
    } else {
        text.push('}');
    }
    crate::prelude::push_without_comment_lines(&mut text, CORE_STRING_ERROR());
    // `core::{mem, cmp, ops}`: modules a `fn main()` that names none of their items
    // should not parse. Their text is inside `pub mod core`, so it goes before the
    // const that closes that module.
    if wants.mem {
        crate::prelude::push_without_comment_lines(&mut text, CORE_MEM());
    }
    if wants.cmp {
        crate::prelude::push_without_comment_lines(&mut text, CORE_CMP());
    }
    if wants.ops {
        crate::prelude::push_without_comment_lines(&mut text, CORE_OPS());
    }
    if wants.arch {
        crate::prelude::push_without_comment_lines(&mut text, CORE_ARCH());
    }
    crate::prelude::push_without_comment_lines(&mut text, CORE_PRELUDE_AFTER_ARCH());
    if wants.casemap {
        crate::prelude::push_without_comment_lines(&mut text, CORE_CASEMAP());
    }
    crate::prelude::push_without_comment_lines(&mut text, CORE_PRELUDE_AFTER_CASEMAP());
    if wants.builders {
        crate::prelude::push_without_comment_lines(&mut text, CORE_FMT_BUILDERS());
    }
    // The scalar `Debug` impls are reached from a format string, so they follow the
    // builders' decision and the placeholder scan together.
    if wants.builders || wants.debug_format {
        crate::prelude::push_without_comment_lines(&mut text, CORE_DEBUG_IMPLS());
    }
    // The scalar `Display` impls are named and never reached from a format string:
    // `{}` of a number is a leaf, so only a body that forwards to them parses them.
    if wants.display_rows {
        crate::prelude::push_without_comment_lines(&mut text, CORE_DISPLAY_IMPLS());
    }
    // The radix rows are named and never reached from a format string, so they
    // follow the crate's own words alone.
    if wants.radix {
        crate::prelude::push_without_comment_lines(&mut text, CORE_RADIX_IMPLS());
    }
    crate::prelude::push_without_comment_lines(&mut text, CORE_PRELUDE_AFTER_FMT());
    // `alloc`'s box rows sit at `core`'s top level, beside the scalar rows: they
    // are impls over a builtin type, not members of any of the modules above.
    if wants.box_rows {
        crate::prelude::push_without_comment_lines(&mut text, CORE_BOX_ROWS());
    }
    // `core::num` is a member of `pub mod core`, and the part that carried it carries
    // that module's closing braces: it is spliced between the halves, never after them.
    if wants.num {
        crate::prelude::push_without_comment_lines(&mut text, CORE_NUM());
    }
    if wants.text {
        crate::prelude::push_without_comment_lines(&mut text, CORE_STR());
        crate::prelude::push_without_comment_lines(&mut text, ALLOC_STRING_BYTES());
    }
    if wants.ptr {
        crate::prelude::push_without_comment_lines(&mut text, CORE_PTR());
    }
    crate::prelude::push_without_comment_lines(&mut text, CORE_PRELUDE_AFTER_PTR());
    if wants.prim_mods {
        crate::prelude::push_without_comment_lines(&mut text, CORE_PRIM_MODULES());
    }
    if wants.hint {
        crate::prelude::push_without_comment_lines(&mut text, CORE_HINT());
    }
    if wants.marker {
        crate::prelude::push_without_comment_lines(&mut text, CORE_MARKER());
    }
    crate::prelude::push_without_comment_lines(&mut text, CORE_PRELUDE_AFTER_MARKER());
    if wants.iter_adaptors {
        crate::prelude::push_without_comment_lines(&mut text, CORE_ITER_ADAPTORS());
    }
    if wants.exact_size {
        crate::prelude::push_without_comment_lines(&mut text, CORE_EXACT_SIZE_ITER());
    }
    crate::prelude::push_without_comment_lines(&mut text, CORE_PRELUDE_AFTER_EXACT_SIZE_ITER());
    if wants.hash {
        crate::prelude::push_without_comment_lines(&mut text, CORE_HASHERS());
    }
    crate::prelude::push_without_comment_lines(&mut text, CORE_PRELUDE_AFTER_HASHES());
    // One block for the one `core::slice`, spliced for a crate that writes either
    // of the two names it carries.
    if wants.slice_iter || wants.slice_parts {
        crate::prelude::push_without_comment_lines(&mut text, CORE_SLICE());
    }
    if wants.char_predicates {
        crate::prelude::push_without_comment_lines(&mut text, CORE_CHAR_PREDICATES());
    }
    // The scalar rows sit where the one floor text had them, between the trait and
    // `str` impl above and the rest of the floor below, so the splice order is the
    // text order a crate saw before the split. They go through the same
    // comment-stripping push every other block does: a block spliced with its
    // comments costs the pages the strip was landed to save.
    if wants.scalar_rows {
        crate::prelude::push_without_comment_lines(&mut text, CORE_SCALAR_ROWS());
    }
    crate::prelude::push_without_comment_lines(&mut text, CORE_PRELUDE_AFTER_SCALARS());
    if wants.atomic {
        crate::prelude::push_without_comment_lines(&mut text, CORE_ATOMIC());
    }
    // `core::alloc` and `core::borrow` are the alloc crate's own declarations
    // re-exported, so they go with the alloc crate's text — before `core`'s
    // closing brace, which is where the modules sit.
    if wants.alloc_crate {
        crate::prelude::push_without_comment_lines(&mut text, CORE_ALLOC_REEXPORTS());
    }
    crate::prelude::push_without_comment_lines(&mut text, CORE_PRELUDE_AFTER_SYNC());
    if !wants.alloc_crate {
        crate::prelude::push_without_comment_lines(&mut text, ALLOC_CRATE_EMPTY());
    } else {
        crate::prelude::push_without_comment_lines(&mut text, ALLOC_CRATE_BASE());
        if wants.vec_into_iter {
            crate::prelude::push_without_comment_lines(&mut text, ALLOC_VEC_INTO_ITER());
        } else {
            crate::prelude::push_without_comment_lines(&mut text, ALLOC_VEC_MODULE());
        }
        crate::prelude::push_without_comment_lines(&mut text, CORE_PRELUDE_AFTER_ALLOC_VEC());
        if wants.alloc_rc {
            crate::prelude::push_without_comment_lines(&mut text, ALLOC_CRATE_RC());
        }
        if wants.alloc.sync {
            crate::prelude::push_without_comment_lines(&mut text, ALLOC_CRATE_SYNC());
        }
        if wants.alloc.collections {
            crate::prelude::push_without_comment_lines(&mut text, ALLOC_CRATE_COLLECTIONS());
        }
        if wants.alloc.ffi {
            crate::prelude::push_without_comment_lines(&mut text, ALLOC_CRATE_FFI());
        }
        crate::prelude::push_without_comment_lines(&mut text, ALLOC_CRATE_MEMBERS());
        crate::prelude::push_without_comment_lines(&mut text, ALLOC_CRATE_CLOSE());
    }
    // After the tail, because the tail's last line closes `__busty_alloc_crate`:
    // this module is a root of the crate, not a member of the `alloc` surface.
    if wants.proc_macro {
        crate::prelude::push_without_comment_lines(&mut text, crate::prelude::proc_macro_surface());
    }
    text
}

/// The `alloc` crate's own modules: `fmt`, `borrow` (`ToOwned` and `Borrow` with
/// their impls) and `alloc` itself (`Layout`, `alloc`, `dealloc`,
/// `handle_alloc_error`, and the three raw leaves the emitter calls).

/// The two braces that close `alloc::alloc` and the alloc crate's module.

/// The phases, in the order they run. A test asserts the session's trace is this
/// sequence, so the order is a checked claim rather than a comment.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Parse,
    Expand,
    Lower,
    Resolve,
    Coherence,
    Typeck,
    Mir,
    BorrowCheck,
    Mono,
    Codegen,
    Link,
}

pub const PHASE_ORDER: [Phase; 11] = [
    Phase::Parse,
    Phase::Expand,
    Phase::Lower,
    Phase::Resolve,
    Phase::Coherence,
    Phase::Typeck,
    Phase::Mir,
    Phase::BorrowCheck,
    Phase::Mono,
    Phase::Codegen,
    Phase::Link,
];

impl Phase {
    pub fn name(self) -> &'static str {
        match self {
            Phase::Parse => "parse",
            Phase::Expand => "expand",
            Phase::Lower => "lower",
            Phase::Resolve => "resolve",
            Phase::Coherence => "coherence",
            Phase::Typeck => "typeck",
            Phase::Mir => "mir",
            Phase::BorrowCheck => "borrowck",
            Phase::Mono => "mono",
            Phase::Codegen => "codegen",
            Phase::Link => "link",
        }
    }
}

/// One phase boundary's reading.
#[derive(Clone, Debug)]
pub struct Stamp {
    pub phase: Phase,
    /// Microseconds from the run's start to this boundary, taken before the
    /// boundary's own readings. A phase's own time is this row minus the one
    /// above it.
    pub us: u64,
    /// Microseconds since the previous boundary, measured so that no phase is
    /// charged for a boundary's instrument: returning the burst's freed pages and
    /// reading `/proc/self/status` sit between this boundary and the next one's
    /// start, not inside either phase.
    pub dur_us: u64,
    /// `VmHWM` in kB: the kernel's peak resident set for this process.
    pub vm_hwm_kb: u64,
    /// `VmRSS` in kB: what happened to be resident when the phase ended.
    pub vm_rss_kb: u64,
    /// What the store held at the boundary, so a phase that grows an arena shows
    /// it on its own row rather than only in a total.
    pub counts: Counts,
}

/// The defs, HIR rows and bodies a given file owns. A body belongs to the file its
/// owning def sits in, and its HIR rows are its own extent — so the standard
/// library's share is exact rather than estimated.
fn prelude_rows(store: &Store, file: busty_span::FileId) -> Counts {
    let mut counts = Counts::default();
    for def in &store.defs {
        if def.file == file {
            counts.defs += 1;
        }
    }
    for body in &store.bodies {
        if store.defs.get(body.owner as usize).map(|def| def.file == file).unwrap_or(false) {
            counts.bodies += 1;
        }
    }
    // A HIR row knows the file it came from, an item's row as much as a statement's
    // — a body's extent accounts for the statements and misses the item that owns
    // them.
    counts.hir = store.hir.iter().filter(|node| node.span.file == file).count() as u32;
    counts
}

/// The per-phase readings of one invocation, and where to write them.
#[derive(Default)]
pub struct PhaseStamps {
    pub stamps: Vec<Stamp>,
    pub path: Option<PathBuf>,
    /// The `BUSTY_STOP_AFTER` boundary this run was asked for and whether it was
    /// reached, written beside the readings so a stopped run can never be read as
    /// a finished one.
    pub stop: Option<(String, bool)>,
    /// The synthesised preludes' own `(defs, hir, bodies)`, read with the first
    /// stamp: the library's share of a store whose rows are otherwise the
    /// program's. There are two preludes — `core`'s formatting floor and this
    /// build's `std` — and they count as one library here.
    pub prelude_rows: Option<(u32, u32, u32)>,
    /// What the allocator was holding at each boundary, taken only for a run that
    /// asked to be measured. The capacity rows say what a structure costs; this
    /// says what the process was carrying when the boundary was crossed, which is
    /// the number a peak is made of.
    pub heap: Vec<crate::accounting::Reading>,
    /// When the run began, for the stamps' time column. Set when the run asks for
    /// stamps at all, so a run that asked for none pays no clock read.
    started: Option<std::time::Instant>,
    /// When the last boundary's readings finished, which is where the next one's
    /// `dur_us` starts from.
    marked: Option<std::time::Instant>,
}

impl PhaseStamps {
    /// The stamps a run was asked for, if it was asked at all.
    pub fn from_env() -> PhaseStamps {
        let path = std::env::var_os("BUSTY_PHASE_STAMPS").map(PathBuf::from);
        // The clock starts when the run does, so the first phase's row is its own
        // extent rather than a zero, and a run that asked for no stamps reads no
        // clock at all.
        let at = path.as_ref().map(|_| std::time::Instant::now());
        PhaseStamps {
            stamps: Vec::new(),
            path,
            stop: None,
            prelude_rows: None,
            heap: Vec::new(),
            started: at,
            marked: at,
        }
    }

    pub fn wanted(&self) -> bool {
        self.path.is_some()
    }

    /// Read the kernel's counters and record one boundary.
    ///
    /// The rows are the *program's*: the standard library's declarations are
    /// spliced into the crate root before lowering and sit in the same store, so a
    /// raw `Store::counts` says how big the library is on every row and hides what
    /// the phase did to the code being compiled. The prelude's own rows are
    /// carried beside the reading and printed once, so nothing is merely dropped.
    pub fn stamp(&mut self, phase: Phase, store: &Store, preludes: &[busty_span::FileId]) {
        let at = std::time::Instant::now();
        let started = *self.started.get_or_insert(at);
        let dur_us = self.marked.map(|mark| at.duration_since(mark).as_micros() as u64).unwrap_or(0);
        // Return the burst's freed pages before reading: a stamp taken over
        // glibc's retained arenas prices the largest transient tree, not the
        // structure this boundary holds (see `crate::trim_heap`).
        crate::trim_heap();
        let (vm_hwm_kb, vm_rss_kb) = read_vm_kb();
        let (program, prelude) = program_split(store, preludes);
        // Recorded at the same boundary as the reading it explains: the preludes
        // are spliced at `lower`, so an earlier boundary has nothing to set aside.
        if prelude != (0, 0, 0) {
            self.prelude_rows = Some(prelude);
        }
        self.stamps.push(Stamp {
            phase,
            us: at.duration_since(started).as_micros() as u64,
            dur_us,
            vm_hwm_kb,
            vm_rss_kb,
            counts: program,
        });
        if crate::accounting::enabled() {
            self.heap.push(crate::accounting::boundary(phase.name()));
        }
        self.marked = Some(std::time::Instant::now());
    }

    /// Write the run's readings as one JSON object. Called on every path out of
    /// the pipeline, a refusal included: a run that stopped early still has the
    /// boundaries it reached, and a stamp file that only existing runs produce is
    /// a measurement with a survivorship bias.
    pub fn write(&self, inv: &Invocation, input: Option<&Path>) -> io::Result<()> {
        let Some(path) = &self.path else { return Ok(()) };
        let mut json = String::new();
        json.push_str("{\n");
        json.push_str("  \"tool\": \"bustc\",\n");
        json.push_str(&format!("  \"version\": \"{}\",\n", env!("CARGO_PKG_VERSION")));
        json.push_str(&format!("  \"crate\": {},\n", json_string(&inv.crate_name)));
        json.push_str(&format!("  \"crate_type\": {},\n", json_string(&crate_types(inv))));
        json.push_str(&format!("  \"target\": {},\n", json_string(&inv.target)));
        json.push_str(&format!("  \"opt_level\": {},\n", inv.codegen.opt_level));
        json.push_str(&format!(
            "  \"input\": {},\n",
            json_string(&input.map(|p| p.display().to_string()).unwrap_or_default())
        ));
        json.push_str("  \"units\": \"kB; VmHWM and VmRSS from /proc/self/status\",\n");
    json.push_str(
        "  \"time\": \"us; `us` is microseconds from the run's start to the boundary, `dur_us` the microseconds since the previous boundary, both taken around a boundary's own readings so no phase is charged for one\",\n",
    );
        json.push_str(
            "  \"counts\": \"the program's own store rows; the synthesised prelude's are excluded and reported as prelude_rows\",\n",
        );
        if let Some((defs, hir, bodies)) = self.prelude_rows {
            json.push_str(&format!(
                "  \"prelude_rows\": {{\"defs\": {defs}, \"hir\": {hir}, \"bodies\": {bodies}}},\n"
            ));
        }
        if let Some((boundary, reached)) = &self.stop {
        json.push_str(&format!(
            "  \"stop_after\": {}, \"stop_reached\": {},\n",
            json_string(boundary),
            reached
        ));
    }
    json.push_str("  \"stamps\": [\n");
        for (i, stamp) in self.stamps.iter().enumerate() {
            json.push_str(&format!(
                "    {{\"phase\": \"{}\", \"us\": {}, \"dur_us\": {}, \"vm_hwm_kb\": {}, \"vm_rss_kb\": {}, \"defs\": {}, \"hir\": {}, \"bodies\": {}}}",
                stamp.phase.name(),
                stamp.us,
                stamp.dur_us,
                stamp.vm_hwm_kb,
                stamp.vm_rss_kb,
                stamp.counts.defs,
                stamp.counts.hir,
                stamp.counts.bodies
            ));
            json.push_str(if i + 1 == self.stamps.len() { "\n" } else { ",\n" });
        }
        json.push_str("  ],\n");
        // The heap rows, at the same boundaries and in the same order as the
        // stamps above. `live` is allocated-and-not-returned, `peak` is its
        // high-water mark since the previous boundary, and `ast`/`resolution` are
        // the capacity rows the pipeline set for that instant. Empty for a run
        // that did not ask to be measured: a boundary with no reading says so by
        // the row's absence rather than by a zero.
        json.push_str("  \"heap\": [\n");
        for (i, reading) in self.heap.iter().enumerate() {
            json.push_str(&format!(
                "    {{\"phase\": \"{}\", \"live\": {}, \"peak\": {}, \"ast\": {}, \"tokens\": {}, \"resolution\": {}}}",
                reading.phase, reading.live, reading.peak, reading.ast, reading.tokens,
                reading.resolution
            ));
            json.push_str(if i + 1 == self.heap.len() { "\n" } else { ",\n" });
        }
        json.push_str("  ]\n}\n");
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(path, json)
    }
}

/// The store's rows split into `(the program's, the prelude's)`.
///
/// A def, an HIR node and a body belong to the prelude when the file their span
/// names is the prelude's; which file that is is the session's own answer, never
/// a guess about a file name. A run with no prelude spliced yet reads as all
/// program.
fn program_split(store: &Store, preludes: &[busty_span::FileId]) -> (Counts, (u32, u32, u32)) {
    let totals = store.counts();
    if preludes.is_empty() {
        return (totals, (0, 0, 0));
    }
    let owner_of = |def: DefId| store.defs.get(def as usize).map(|row| row.file);
    let of_prelude = |file: busty_span::FileId| preludes.contains(&file);
    let prelude_defs = store.defs.iter().filter(|row| of_prelude(row.file)).count() as u32;
    let prelude_hir = store.hir.iter().filter(|row| of_prelude(row.span.file)).count() as u32;
    let prelude_bodies = store.bodies.iter().filter(|body| owner_of(body.owner).is_some_and(of_prelude)).count() as u32;
    let program = Counts {
        defs: totals.defs - prelude_defs,
        hir: totals.hir - prelude_hir,
        bodies: totals.bodies - prelude_bodies,
        ..totals
    };
    (program, (prelude_defs, prelude_hir, prelude_bodies))
}

/// `VmHWM` and `VmRSS` in kB, or zeros where `/proc` does not exist (this is a
/// Linux host compiler; a platform without `/proc` reports zero rather than
/// inventing a number).
pub fn read_vm_kb() -> (u64, u64) {
    let Ok(status) = std::fs::read_to_string("/proc/self/status") else { return (0, 0) };
    let mut hwm = 0;
    let mut rss = 0;
    for line in status.lines() {
        let mut fields = line.split_whitespace();
        match (fields.next(), fields.next()) {
            (Some("VmHWM:"), Some(value)) => hwm = value.parse().unwrap_or(0),
            (Some("VmRSS:"), Some(value)) => rss = value.parse().unwrap_or(0),
            _ => {}
        }
    }
    (hwm, rss)
}

/// What one invocation writes, which is decided by the crate types it was given.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Artifact {
    /// An executable, linked.
    Binary,
    /// A `dylib`, a `cdylib` or a `proc-macro` crate: one shared object, linked.
    Shared,
    /// A plain library or an `rlib`: one archive of the objects, under the name
    /// cargo reads.
    Archive,
    /// A `staticlib`: the same archive under the name rustc gives it.
    StaticArchive,
}

impl Artifact {
    fn of(inv: &Invocation) -> Artifact {
        let has = |kind: CrateType| inv.crate_types.contains(&kind);
        match has(CrateType::Bin) {
            true => Artifact::Binary,
            false => match has(CrateType::Dylib) || has(CrateType::CDylib) || has(CrateType::ProcMacro) {
                true => Artifact::Shared,
                false => match has(CrateType::StaticLib) {
                    true => Artifact::StaticArchive,
                    false => Artifact::Archive,
                },
            },
        }
    }

    /// The name `--print file-names` printed for this invocation.
    fn path(self, out_dir: &Path, stem: &str) -> PathBuf {
        match self {
            Artifact::Binary => out_dir.join(stem),
            Artifact::Shared => out_dir.join(format!("lib{stem}.so")),
            Artifact::Archive => out_dir.join(format!("lib{stem}.rlib")),
            Artifact::StaticArchive => out_dir.join(format!("lib{stem}.a")),
        }
    }
}

fn crate_types(inv: &Invocation) -> String {
    inv.crate_types
        .iter()
        .map(|kind| match kind {
            CrateType::Bin => "bin",
            CrateType::Lib => "lib",
            CrateType::Rlib => "rlib",
            CrateType::Dylib => "dylib",
            CrateType::CDylib => "cdylib",
            CrateType::StaticLib => "staticlib",
            CrateType::ProcMacro => "proc-macro",
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The link step. It is a seam rather than a call to `cc` inline so the contract
/// is visible: the compiler produces **objects** and hands them to the system
/// linker driver, exactly as rustc does when it is not given `-C linker-flavor`.
pub trait Linker {
    fn link(&mut self, objects: &[Object], out: &Path, inv: &Invocation) -> Result<(), String>;
    /// Link the objects into a shared object: what a `dylib`, a `cdylib` and a
    /// `proc-macro` crate are, and the only shape a `dlopen` reads.
    fn link_shared(&mut self, objects: &[Object], out: &Path, inv: &Invocation) -> Result<(), String>;
    /// Put a library's objects into one archive: an `.rlib` is an `ar` archive of
    /// the objects a crate emitted, beside the metadata `cargo` reads.
    fn archive(&mut self, objects: &[Object], out: &Path) -> Result<(), String>;
    /// Finish an archive whose member payloads were streamed into one pack
    /// file as each item was emitted (see `Session::stream_archive`): the
    /// in-process writer both linkers share. A linker that records rather
    /// than writes overrides this to count the pack's members instead.
    fn archive_packed(&mut self, pack: busty_codegen::native::ar::PackWriter, out: &Path) -> Result<(), String> {
        pack.finish_into(out).map_err(|e| format!("could not write {}: {e}", out.display()))
    }
    /// Merge objects into one relocatable object: what `--emit=obj -o <path>`
    /// asks for, since one path holds one object and the objects that go in it
    /// are this crate's own items. A relocatable link, not a concatenation —
    /// two items each name their literals `.str.0`, so the symbols have to keep
    /// their identity rather than their spelling.
    fn merge_relocatable(&mut self, objects: &[Object], out: &Path, inv: &Invocation) -> Result<(), String> {
        let _ = (objects, out, inv);
        Err("this linker cannot merge objects into one relocatable object".to_owned())
    }
}

/// The system C compiler, which is what rustc uses on this host too.
pub struct CcLinker;

impl Linker for CcLinker {
    fn archive(&mut self, objects: &[Object], out: &Path) -> Result<(), String> {
        let ar = std::env::var("AR").unwrap_or_else(|_| "ar".to_owned());
        // `ar crs` updates an archive that already exists, so a rebuild into the
        // same `--out-dir` would keep the members of an item that is gone and link
        // them again. rustc writes the archive it names, so this removes it first.
        match std::fs::remove_file(out) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("could not replace {}: {e}", out.display())),
        }
        let mut cmd = std::process::Command::new(&ar);
        cmd.arg("crs").arg(out);
        for object in objects {
            cmd.arg(&object.name);
        }
        match cmd.output() {
            Ok(output) if output.status.success() => Ok(()),
            Ok(output) => Err(format!("{} failed: {}", ar, String::from_utf8_lossy(&output.stderr))),
            Err(e) => Err(format!("could not run {ar}: {e}")),
        }
    }

    fn link(&mut self, objects: &[Object], out: &Path, inv: &Invocation) -> Result<(), String> {
        self.drive(objects, out, inv, None)
    }

    fn link_shared(&mut self, objects: &[Object], out: &Path, inv: &Invocation) -> Result<(), String> {
        self.drive(objects, out, inv, Some("-shared"))
    }
}

impl CcLinker {
    /// One link line, for an executable (`shared` is `None`) or for a shared
    /// object (`Some("-shared")`). A shared object still names the archives it
    /// was built from: rustc's own dylib links its dependencies' objects in, and a
    /// proc-macro crate that used one would otherwise be a dylib whose symbols
    /// nothing resolves.
    fn drive(
        &mut self,
        objects: &[Object],
        out: &Path,
        inv: &Invocation,
        shared: Option<&str>,
    ) -> Result<(), String> {
        let cc = inv.codegen.linker.clone().unwrap_or_else(|| "cc".to_owned());
        let mut cmd = std::process::Command::new(&cc);
        for object in objects {
            cmd.arg(&object.name);
        }
        // A dependency is a crate this compiler archived, and the linker resolves
        // its symbols out of that archive. A proc-macro dylib is not linked in:
        // the compiler loads it to expand, and the program does not call it.
        for archive in link_inputs(inv) {
            cmd.arg(archive);
        }
        for path in &inv.codegen.link_search {
            cmd.arg("-L").arg(path);
        }
        for lib in &inv.codegen.libs {
            match lib.split_once('=') {
                Some((_kind, name)) => {
                    cmd.arg(format!("-l{name}"));
                }
                None => {
                    cmd.arg(format!("-l{lib}"));
                }
            }
        }
        for arg in &inv.codegen.link_args {
            cmd.arg(arg);
        }
        // `libm`: a float remainder (`%`) lowers to LLVM's `frem`, which the
        // backend turns into a call to `fmod`/`fmodf`. rustc links libm for the
        // same reason.
        cmd.arg("-lm");
        if let Some(kind) = shared {
            cmd.arg(kind);
            // A shared object binds its own definitions to itself. Without this,
            // every symbol this crate defines is preemptible, so the object's own
            // PC-relative reference to a string constant or the unwinder's flag is
            // a relocation `ld` refuses in a shared object (`bad value`): the
            // proc-macro dylib could hold no literal at all. A proc-macro dylib is
            // loaded by the compiler and never interposed by another library, which
            // is what makes binding it locally the right rule rather than a
            // workaround — rustc's own dylibs are hidden-visibility for the same
            // reason.
            cmd.arg("-Wl,-Bsymbolic");
        }
        cmd.arg("-o").arg(out);
        match cmd.output() {
            Ok(output) if output.status.success() => Ok(()),
            Ok(output) => {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
                match stderr.is_empty() {
                    true => Err(format!("`{cc}` exited with {} and said nothing", output.status)),
                    false => Err(stderr),
                }
            }
            Err(e) => Err(format!("could not run `{cc}`: {e}")),
        }
    }

    /// `cc -r`: the driver's relocatable link, the operation that puts several
    /// objects in one file without resolving anything across crates. `-C linker`
    /// names the driver, as it does for the final link, so a project that pins
    /// one keeps it here too.
    fn merge_relocatable(&mut self, objects: &[Object], out: &Path, inv: &Invocation) -> Result<(), String> {
        let cc = inv.codegen.linker.clone().unwrap_or_else(|| "cc".to_owned());
        let mut cmd = std::process::Command::new(&cc);
        cmd.arg("-r");
        for object in objects {
            cmd.arg(&object.name);
        }
        cmd.arg("-o").arg(out);
        match cmd.output() {
            Ok(output) if output.status.success() => Ok(()),
            Ok(output) => {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
                let why = match stderr.is_empty() {
                    true => format!("`{cc} -r` exited with {} and said nothing", output.status),
                    false => stderr,
                };
                Err(format!(
                    "`--emit=obj -o {}` needs the crate's objects merged into one file, and `{cc} -r` \
could not do it: {why}. `--emit=obj --out-dir <dir>` writes one object per item and needs no linker.",
                    out.display()
                ))
            }
            Err(e) => Err(format!(
                "`--emit=obj -o {}` needs the crate's objects merged into one file, and `{cc} -r` could \
not run: {e}. `--emit=obj --out-dir <dir>` writes one object per item and needs no linker.",
                out.display()
            )),
        }
    }
}

/// Every archive the link line needs: the direct `--extern` artifacts, and the
/// ones their images name, transitively.
///
/// Cargo passes only the *direct* dependencies as `--extern`; a three-crate graph
/// (`app` → `mid` → `leaf`) gives `app` one `--extern mid=…` and expects the linker
/// to find `leaf` because rustc recorded it in `mid`'s metadata. Our image records
/// the same fact as file names, and this walk resolves each name in the `-L`
/// search paths and the archive's own directory, so a transitively linked crate
/// links. A name that resolves nowhere is left out: the linker's undefined symbol
/// says which one was missing, rather than this guessing a path.
fn link_inputs(inv: &Invocation) -> Vec<PathBuf> {
    let mut inputs: Vec<PathBuf> = inv
        .externs
        .iter()
        .filter(|extern_crate| !extern_crate.is_proc_macro())
        .filter(|extern_crate| {
            matches!(
                extern_crate.path.extension().and_then(|extension| extension.to_str()),
                Some("rlib" | "a" | "so")
            )
        })
        .map(|extern_crate| extern_crate.path.clone())
        .collect();
    let mut seen: Vec<PathBuf> = inputs.clone();
    let mut at = 0usize;
    while at < inputs.len() {
        let artifact = inputs[at].clone();
        at += 1;
        let Ok(bytes) = std::fs::read(meta_path(&artifact)) else { continue };
        let Ok(index) = busty_meta::read_meta(&bytes) else { continue };
        for name in &index.deps {
            let candidates = inv
                .codegen
                .link_search
                .iter()
                .map(|dir| Path::new(dir).join(name))
                .chain(artifact.parent().map(|dir| dir.join(name)));
            for candidate in candidates {
                let linkable = matches!(
                    candidate.extension().and_then(|extension| extension.to_str()),
                    Some("rlib" | "a" | "so")
                );
                if linkable && candidate.is_file() && !seen.contains(&candidate) {
                    seen.push(candidate.clone());
                    inputs.push(candidate);
                    break;
                }
            }
        }
    }
    // Dependents before their dependencies: an archive is scanned once, in
    // order, so `lib_math` ahead of the `lib_mid` that introduced its
    // undefined references resolves nothing. The order is a depth-first walk
    // of each input's own `deps` (by base name, as the image spells them);
    // a cycle keeps the order it was found in.
    let by_name: std::collections::HashMap<String, usize> = inputs
        .iter()
        .enumerate()
        .filter_map(|(at, path)| path.file_name().map(|name| (name.to_string_lossy().into_owned(), at)))
        .collect();
    let deps_of = |at: usize| -> Vec<usize> {
        let Ok(bytes) = std::fs::read(meta_path(&inputs[at])) else { return Vec::new() };
        let Ok(index) = busty_meta::read_meta(&bytes) else { return Vec::new() };
        index.deps.iter().filter_map(|name| by_name.get(name).copied()).collect()
    };
    fn walk(at: usize, inputs: &[PathBuf], deps_of: &dyn Fn(usize) -> Vec<usize>, seen: &mut Vec<bool>, out: &mut Vec<PathBuf>) {
        if seen[at] {
            return;
        }
        seen[at] = true;
        for dep in deps_of(at) {
            walk(dep, inputs, deps_of, seen, out);
        }
        out.push(inputs[at].clone());
    }
    let mut ordered: Vec<PathBuf> = Vec::with_capacity(inputs.len());
    let mut visited = vec![false; inputs.len()];
    for at in 0..inputs.len() {
        walk(at, &inputs, &deps_of, &mut visited, &mut ordered);
    }
    // Post-order is dependencies first; the link wants the reverse.
    ordered.reverse();
    ordered
}

/// A boundary a `BUSTY_STOP_AFTER` run can stop at.
///
/// The pipeline fuses the per-item phases: typeck, MIR, borrowck, mono and codegen
/// run per item inside one pass, and its stamps record the first item's boundaries
/// rather than five separable regions. So the stop points are the boundaries
/// between regions — and nothing else: a request to stop at `mir` is refused by
/// name, because the run cannot be stopped between two phases that never separate.
/// A stopped run writes no artifact; what it is and what it is not.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StopBoundary {
    Parse,
    Expand,
    Lower,
    Resolve,
    Coherence,
    /// The end of the fused per-item pass (typeck through codegen, per item).
    Items,
    Link,
}

impl StopBoundary {
    pub fn name(self) -> &'static str {
        match self {
            StopBoundary::Parse => "parse",
            StopBoundary::Expand => "expand",
            StopBoundary::Lower => "lower",
            StopBoundary::Resolve => "resolve",
            StopBoundary::Coherence => "coherence",
            StopBoundary::Items => "items",
            StopBoundary::Link => "link",
        }
    }

    pub fn from_name(name: &str) -> Option<StopBoundary> {
        match name {
            "parse" => Some(StopBoundary::Parse),
            "expand" => Some(StopBoundary::Expand),
            "lower" => Some(StopBoundary::Lower),
            "resolve" => Some(StopBoundary::Resolve),
            "coherence" => Some(StopBoundary::Coherence),
            "items" => Some(StopBoundary::Items),
            "link" => Some(StopBoundary::Link),
            _ => None,
        }
    }

    pub fn names() -> &'static str {
        "parse, expand, lower, resolve, coherence, items, link"
    }

    /// Whether this boundary is a phase the pipeline runs as its own region.
    /// The fused phases are named as such rather than mapped onto a neighbour.
    pub fn fused_phase(name: &str) -> bool {
        matches!(name, "typeck" | "mir" | "borrowck" | "mono" | "codegen")
    }
}

/// The one state object the whole compilation shares, plus the two seams.
pub struct Session {
    pub diags: Diags,
    /// The phases the pipeline **entered**, in order — the design's sequence, never a
    /// measurement. A phase that found nothing to do (the link of a crate with no
    /// objects) is still entered, so this list is not the same claim as `stamps`,
    /// which records a reading at each boundary and has no row for a phase that did
    /// not run. Read the stamps to learn what happened; read this to learn the order.
    pub trace: Vec<Phase>,
    pub store: Store,
    pub sources: SourceMap,
    pub backend: Box<dyn Backend>,
    pub linker: Box<dyn Linker>,
    pub frontend: Box<dyn Frontend>,
    pub expansion: Box<dyn Expand>,
    /// The cfg set this crate is built with, `--print cfg`'s list: the one a
    /// per-body re-parse decides a `#[cfg]` on a call argument against, so an
    /// argument and the item it sits in answer to the same build.
    pub cfgs: busty_syntax::CfgSet,
    pub error_format_hint: ErrorFormat,
    /// The per-phase readings, written only when a run asked for it.
    pub stamps: PhaseStamps,
    /// The synthesised prelude's file, once it is spliced in. Its items are
    /// declarations this layer registers and resolves — they are not the program's
    /// items, so no body of theirs goes through the item pass and none is an
    /// object. A crate with no items emits no object at all.
    pub prelude_file: Option<busty_span::FileId>,
    /// The `<core>` floor's file: the second synthesised source, spliced beside
    /// the crate root before the std prelude. Its rows are the compiler's, not the
    /// program's, for the same reason the std prelude's are.
    pub core_file: Option<busty_span::FileId>,
    /// What the splice would cost this crate, taken out of the compile.
    ///
    /// `BUSTY_ABLATE_PRELUDE=1` splices neither synthesised source, so a crate
    /// compiled twice in one interleaved session — once with this set and once
    /// without — prices the prelude's own per-compile wall and pages as a paired
    /// delta instead of an attribution model. A crate that names what the prelude
    /// holds then refuses where it named it, which is the measurement's bound rather
    /// than a defect: `hello` refuses at its formatting macro. Nothing in a build
    /// sets it; it is the instrument `scripts/` reads, beside `BUSTY_PHASE_STAMPS`
    /// and `BUSTY_STOP_AFTER`.
    pub ablate_prelude: bool,
    /// The files the crate is made of — its root and every file a `mod name;`
    /// named — in the order they were read. A synthesised source is not one of
    /// them: this is the text `names_the_prelude` reads to decide whether the
    /// preludes have to be parsed at all.
    pub crate_files: Vec<busty_span::FileId>,
    /// Bodies that went through the item pass.
    pub items_checked: u32,
    /// The generic items whose bodies this crate carries for dependents, encoded
    /// during the item pass — where the bodies, the source text and the expansion
    /// are still alive — so that the metadata step writes them beside the image
    /// instead of the image itself. Empty for a crate with no generic public
    /// functions, and for one whose generic bodies did not fit this format's
    /// vocabulary: those are named in the file's `withheld` rows.
    pub carried: busty_meta::BodyFile,
    /// The private types the carried bodies dispatch on, by def and by the braced
    /// path the image publishes them under. Collected during the carry walk, where
    /// the body that named each one is the evidence it is needed, and published
    /// with the image: a record naming a path the image does not carry fails the
    /// whole side file at the dependent.
    pub carried_private_types: Vec<(DefId, String)>,
    /// The private free functions carried bodies call, by def and braced path.
    pub carried_private_fns: Vec<(DefId, String)>,
    /// Crate-private associated functions carried bodies call, published as
    /// method rows so a dependent's instantiation resolves them.
    pub carried_private_methods: Vec<DefId>,
    /// Objects the backend produced.
    pub objects: u32,
    /// Every object file this run wrote, so a failed build can take them back:
    /// a refusal that leaves an object behind hands a later link an artifact for
    /// a crate that did not compile.
    pub written: Vec<PathBuf>,
    /// The sequential pack file archive members stream into as items are
    /// emitted, in place of one `.o` file per item on disk. `Some` only for
    /// an archive/static-archive build that did not ask for `--emit=obj`;
    /// binaries, shared objects and obj-emitting builds keep per-item files
    /// in `written`, because a link line names them. Created lazily on the
    /// first streamed object and discarded by `finish` when not consumed.
    pub pack: Option<busty_codegen::native::ar::PackWriter>,
    /// Whether this build streams objects into `pack` instead of writing
    /// them as files: decided at session creation from the crate types and
    /// the emit set, never mid-pass.
    pub stream_archive: bool,
    /// The private directory this build's per-item objects are written into,
    /// created on the first object and removed whole when the build ends.
    /// `None` until an object is written.
    pub object_scratch: Option<ObjectScratch>,
    /// One lowered body per body row, in `bodies` order. A body is *taken* by the
    /// item pass and dropped with its object, which is the residency rule the
    /// measured per-body cost is a statement about; `None` is a body already
    /// emitted.
    ///
    /// Boxed, because the slot table is one row per *body* and the pass empties it
    /// as it goes: an inline `LoweredBody` is 88 bytes a slot, so `tier:100k` paid
    /// 1,234 kB for 14,027 slots that are `None` for almost the whole pass. A slot
    /// is 8 bytes when it holds a pointer, and the 88-byte payload exists only
    /// while the body does — the same lifetime the take-and-drop rule gives it.
    pub bodies: Vec<Option<Box<LoweredBody>>>,
    /// Every item a function body declared — its span, and the span the def of the
    /// item that declared it was written with. rustc gives a block's items the
    /// block's scope, and resolution keeps that scope from this list: two functions
    /// may each write `fn helper`, and neither name is the crate's. The declared
    /// item's whole span is carried, not just its start, because a derive writes
    /// the impl it generates inside the span of the item it derives for. The
    /// third field is the block an expansion declared the item in, when one did:
    /// that block's span, which is the only place the item's name means anything.
    pub hoisted: Vec<busty_resolve::HoistedItem>,
    /// The `use` declarations a body wrote or an arm expanded to, with the item and
    /// the block each belongs to: a block's imports are names the block's items see,
    /// and they are statements rather than items, so this is how they reach
    /// registration.
    pub block_uses: Vec<(busty_syntax::UseLeaf, busty_resolve::ItemKey, Option<(FileId, u32)>)>,
    /// The boundary `BUSTY_STOP_AFTER` asked this run to stop at, as written.
    /// Resolved against [`StopBoundary`] before any phase runs, so an unknown
    /// name is refused rather than silently ignored.
    pub stop_request: Option<String>,
    /// The boundary this run stops at, once the request is known to name one.
    pub stop_after: Option<StopBoundary>,
    /// Whether the stop boundary was actually reached. A run asked to stop at a
    /// boundary its build never got to reports no reading for it: the number
    /// would describe a phase the run did not enter.
    pub stopped: bool,
    /// Whether this run was asked to be measured (`--print=busty-memory` or
    /// `BUSTY_PHASE_STAMPS`). The rows that describe the tree and the resolver are
    /// only recorded for such a run: an unmeasured run says nothing about what it
    /// held rather than saying zero.
    pub accounting: bool,
    /// What the parse calls retained, measured by the allocator: the live total
    /// after each `parse_file` minus the live total before it, summed. This is the
    /// parsed tree at its real size — boxed children, `Vec` payloads and every
    /// `String` inside it — where [`busty_syntax::body_bytes`] prices inline
    /// storage only. The two rows are printed side by side because neither is the
    /// other: the capacity row is a lower bound on the statement trees, and this one
    /// is exact but is the whole item list.
    pub tree_live: u64,
}

/// One lowered body: where its bytes live, and the names its parameters were
/// declared with.
///
/// A body the front end stripped arrives as a twelve-byte span into a source
/// the session keeps for the whole compile; the item pass re-reads it — one
/// body at a time — and drops the tree before the next item, so no body's AST
/// is resident while another's is checked, templates included. A body with no
/// source behind it (a macro's or a derive's output, or a `const fn` the
/// evaluator needs before the item pass) keeps its tree here, and only those.
#[derive(Clone)]
pub struct LoweredBody {
    pub span: Option<busty_syntax::BodySpan>,
    pub ast: BodyTree,
    pub params: Vec<ParamName>,
    /// The macro scope of the item this body belongs to, recorded at lowering:
    /// the scope the expander must be pointed at before this body's macros are
    /// expanded in the item pass, which is where a deferred body's expansion
    /// now happens. `None` for an eagerly expanded body.
    pub scope: Option<busty_syntax::MacroScope>,
}

impl LoweredBody {
    /// What this body holds, as capacity bytes — a **lower bound**, and labelled
    /// as one. A deferred body's tree is empty and its cost is its span and its
    /// parameter names; an eager body's share is [`BodyTree::capacity_bytes`],
    /// the same formula the parsed tree's own row is counted with, so the copy
    /// a lowering that cloned would leave behind and the body table it writes
    /// are one basis.
    pub fn resident_bytes(&self) -> u64 {
        self.ast.capacity_bytes()
            + busty_span::vec_capacity_bytes(&self.params)
            + self.span.map(|_| std::mem::size_of::<busty_syntax::BodySpan>() as u64).unwrap_or(0)
    }
}

/// Which backend `BUSTY_BACKEND` selects. One reader for the variable, so
/// `--print=busty-backend` cannot name a backend a build would not use.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SelectedBackend {
    Native,
    Llvm,
}

/// The backend this process will use. Anything but `llvm` is the native encoder,
/// which is why the answer is a thing to print rather than to infer.
pub fn selected_backend() -> SelectedBackend {
    match std::env::var("BUSTY_BACKEND").as_deref() {
        Ok("llvm") => SelectedBackend::Llvm,
        _ => SelectedBackend::Native,
    }
}

impl SelectedBackend {
    /// What `Backend::name` answers for the backend this selects, and — for the
    /// LLVM one — which assembler this build carries, in-process or a child. The
    /// second word is the difference a feature build makes, so a job that installs
    /// LLVM can tell "it was selected" from "it was built".
    pub fn describe(self) -> &'static str {
        match self {
            SelectedBackend::Native => "native",
            SelectedBackend::Llvm if cfg!(feature = "llvm") => "llvm-text assembler=in-process",
            SelectedBackend::Llvm => "llvm-text assembler=child",
        }
    }
}

pub fn select_backend(inv: &Invocation) -> Box<dyn Backend> {
    match selected_backend() {
        SelectedBackend::Llvm => Box::new(LlvmBackend::new(inv.target.clone(), inv.codegen.opt_level, symbol_prefix(inv))),
        SelectedBackend::Native => {
            // Every native object is position-independent. An `rlib` this build
            // emits may be linked later into a proc-macro or another shared
            // object, where a PC-relative reference to an imported global
            // (`stderr`) is refused; reading every external global through the
            // global offset table is valid in an executable as well.
            Box::new(NativeBackend::new(inv.target.clone(), inv.codegen.opt_level, symbol_prefix(inv)).shared())
        }
    }
}
pub fn select_linker() -> Box<dyn Linker> {
    match std::env::var("BUSTY_BACKEND").as_deref() {
        Ok("llvm") => Box::new(CcLinker),
        _ => Box::new(NativeLinker),
    }
}
pub struct NativeLinker;
impl Linker for NativeLinker {
    fn link(&mut self, objects: &[Object], out: &Path, inv: &Invocation) -> Result<(), String> { CcLinker.link(objects, out, inv) }
    fn link_shared(&mut self, objects: &[Object], out: &Path, inv: &Invocation) -> Result<(), String> { CcLinker.link_shared(objects, out, inv) }
    fn merge_relocatable(&mut self, objects: &[Object], out: &Path, inv: &Invocation) -> Result<(), String> { CcLinker.merge_relocatable(objects, out, inv) }
    fn archive(&mut self, objects: &[Object], out: &Path) -> Result<(), String> {
        // write_object empties Object.bytes and leaves the bytes in the .o file
        // named by Object.name. The archive streams those files straight to
        // the output -- one object resident at a time -- so a crate's .rlib
        // costs its objects' bytes on disk, never two copies in RAM. Objects
        // with no file (unit tests) fall back to their in-memory bytes.
        let members: Vec<busty_codegen::native::ar::MemberRef<'_>> = objects.iter().map(|o| busty_codegen::native::ar::MemberRef {
            // Borrowed basename: an owned `String` per member was a second
            // copy of every object path held through the archive.
            name: std::path::Path::new(&o.name).file_name().and_then(|n| n.to_str()).unwrap_or(&o.name),
            path: if std::path::Path::new(&o.name).is_file() { Some(o.name.as_str()) } else { None },
            bytes: &o.bytes,
            mtime: 0,
        }).collect();
        busty_codegen::native::ar::archive_files_to(out, &members).map_err(|e| format!("could not write {}: {e}", out.display()))
    }
}

impl Session {
    /// Charge one parse call's retention to the tree row.
    ///
    /// `before` is [`crate::accounting::live`] taken immediately before the call;
    /// nothing else allocates in between, so the difference is what the call kept
    /// rather than what it touched. A parse that refused keeps nothing and adds
    /// nothing.
    fn account_parse(&mut self, before: u64) {
        if self.accounting {
            self.tree_live += crate::accounting::live().saturating_sub(before);
        }
    }

    /// The synthesised sources this crate carries, beside its own: the `core`
    /// floor and the std prelude. Their rows are the compiler's, not the program's.
    fn preludes(&self) -> Vec<busty_span::FileId> {
        [self.core_file, self.prelude_file].into_iter().flatten().collect()
    }

    pub fn new(inv: &Invocation) -> Session {
        Session {
            diags: Diags::new(),
            trace: Vec::new(),
            store: Store::new(),
            sources: SourceMap::new(),
            backend: select_backend(inv),
            linker: select_linker(),
            // The cfgs are `--print cfg`'s list rather than `--cfg` alone: the
            // build a program's `#[cfg]` and `cfg!` are decided against has to be
            // the build a build script was told about, or a crate gated on
            // `proc_macro` sees the item in one and not the other.
            frontend: Box::new(busty_syntax::SynFrontend::from_lines(&inv.cfg_lines())),
            // The crate root is named so a relative `include!` written in it resolves
            // beside it, exactly as one in a module file or an included file does:
            // `[lib] path = "other/lib.rs"` is a root outside `src/`, and rustc reads
            // its includes there.
            expansion: {
                let mut expansion = busty_syntax::BuiltinExpansion::from_lines(&inv.cfg_lines());
                expansion.set_crate_root(inv.input.as_deref());
                Box::new(expansion)
            },
            cfgs: busty_syntax::CfgSet::new(&inv.cfg_lines()),
            error_format_hint: ErrorFormat::Human,
            stamps: PhaseStamps::from_env(),
            prelude_file: None,
            core_file: None,
            ablate_prelude: std::env::var_os("BUSTY_ABLATE_PRELUDE").is_some(),
            carried: busty_meta::BodyFile::default(),
            carried_private_types: Vec::new(),
            carried_private_fns: Vec::new(),
            carried_private_methods: Vec::new(),
            crate_files: Vec::new(),
            items_checked: 0,
            objects: 0,
            written: Vec::new(),
            pack: None,
            stream_archive: matches!(Artifact::of(inv), Artifact::Archive | Artifact::StaticArchive) && !inv.emit.obj,
            object_scratch: None,
            bodies: Vec::new(),
            hoisted: Vec::new(),
            block_uses: Vec::new(),
            stop_request: std::env::var("BUSTY_STOP_AFTER").ok(),
            stop_after: None,
            stopped: false,
            accounting: false,
            tree_live: 0,
        }
    }

    /// Whether this run was asked to stop at a boundary it never reached: the
    /// counter print and the stamps are refused for such a run, because both would
    /// describe a moment the build never had.
    pub fn refused_stop(&self) -> bool {
        self.stop_after.is_some() && !self.stopped
    }

    /// Whether the caller asked this run to stop at `boundary`, marking it reached.
    ///
    /// Called at each boundary the pipeline has; a run that is asked to stop at a
    /// boundary it never reaches leaves `stopped` false, and `finish` refuses the
    /// reading rather than reporting the boundary that was reached in its place.
    pub fn stop_at(&mut self, boundary: StopBoundary) -> bool {
        if self.stop_after == Some(boundary) {
            self.stopped = true;
            true
        } else {
            false
        }
    }

    /// The budget rows, as the compiler itself reads them: capacity bytes of
    /// every crate-wide structure the budget table names.
    pub fn memory_rows(&self) -> Vec<(&'static str, u64)> {
        vec![
            ("store", self.store.resident_bytes()),
            ("sources", self.sources.resident_bytes()),
            ("diags", self.diags.resident_bytes()),
            // The lowered bodies are not in the store: they are one tree per body,
            // held from lowering until the item pass takes the body and drops it.
            // A statement is a row in here long before it is a MIR instruction, and
            // no store arena counts it.
            ("bodies", self.bodies_bytes()),
        ]
    }

    /// Every lowered body this run still holds, plus the vector that holds them.
    /// A lower bound on the tree's weight: see [`LoweredBody::resident_bytes`].
    fn bodies_bytes(&self) -> u64 {
        busty_span::vec_capacity_bytes(&self.bodies)
            + self
                .bodies
                .iter()
                .flatten()
                .map(|body| body.resident_bytes())
                .sum::<u64>()
    }

    /// Fill in the place every run-time check reports. MIR records where a check
    /// sits, and this phase holds the file names and the line map: a panic's frame
    /// names `<file>:<line>:<col>`, which is a thing only the driver can spell.
    pub fn resolve_panic_sites(&self, mir: &mut busty_mir::MirBody) {
        for index in 0..mir.panics.len() {
            let at = self.locate(mir.panics[index].at);
            let text = format!("{}:{}:{}", at.file_name, at.line_start, at.column_start);
            let place = mir.literals.len() as u32;
            mir.literals.push(busty_mir::Literal::text(&text));
            mir.panics[index].place = Some(place);
        }
    }

    /// A span as a file name and a 1-based line and column pair.
    pub fn locate(&self, span: Span) -> busty_diag::Located {
        let Some(file) = self.sources.get(span.file) else {
            // A refusal that is about the invocation, not a place in the file: an
            // empty name and no position, which is what rustc emits for one.
            return busty_diag::Located::default();
        };
        let (line, column) = file.line_column(span.lo as usize);
        let (line_end, column_end) = file.line_column(span.hi() as usize);
        busty_diag::Located {
            file_name: file.name.clone(),
            line_start: line,
            column_start: column,
            line_end,
            column_end,
        }
    }

    /// The location of the diagnostic's primary label, or no location at all.
    fn located(&self, d: &busty_diag::Diagnostic) -> busty_diag::Located {
        d.labels.first().map(|label| self.locate(label.span)).unwrap_or_default()
    }

    pub fn emit(&self, mut out: impl Write) -> io::Result<()> {
        let items = self.diags.items();
        match self.error_format_hint {
            ErrorFormat::Json => {
                for d in items {
                    // Cargo prints `rendered` when it is there, so `rendered` is the
                    // whole of what a failed `cargo build` shows: it carries the
                    // location, not just the spans array. A diagnostic with no place
                    // in a file gets no arrow, which is what rustc does for one.
                    let rendered = busty_diag::render_located(d, &self.located(d));
                    busty_diag::write_json_located(&mut out, d, Some(&rendered), &|span| self.locate(span))?;
                }
                if self.diags.has_errors() {
                    // rustc sends the summary on the JSON stream as one more
                    // diagnostic object. It used to go out as a bare line of text,
                    // which is what a caller parsing this stream chokes on.
                    let summary = format!("aborting due to {} previous error(s)", self.diags.errors());
                    let d = busty_diag::Diagnostic { level: busty_diag::Level::Error, code: None, labels: Vec::new(), message: summary.clone(), notes: Vec::new() };
                    let rendered = format!("error: {summary}\n");
                    busty_diag::write_json_located(&mut out, &d, Some(&rendered), &|span| self.locate(span))?;
                }
            }
            _ => {
                for d in items {
                    out.write_all(busty_diag::render_located(d, &self.located(d)).as_bytes())?;
                }
                if self.diags.has_errors() {
                    writeln!(out, "error: aborting due to {} previous error(s)", self.diags.errors())?;
                }
            }
        }
        Ok(())
    }
}

/// Compile one invocation. Returns rustc's status for it.
/// Every struct, enum, union and trait def's crate-qualified path, as rustc's
/// `type_name` spells one: `core::option::Option`, `alloc::rc::Rc`,
/// `clap_builder::builder::value_parser::PossibleValue`, `probe::inner::Deep`.
///
/// Three facts go into a path and resolution holds all three: the chain of module
/// names above the def, the crate that chain starts in, and the def's own name. A
/// chain starts in the crate being compiled, in one of the spliced floor roots
/// (`core`, `std`, `alloc`, `proc_macro`) or in a dependency's image, and in the
/// two later cases the module's own name is not always the crate's: an
/// `--extern other=libdep.rlib` names a crate `other` in this one's scope while
/// rustc's `type_name` writes the crate's own name. So the head of a path is the
/// *crate*, and the module chain below the head is the rest.
fn type_name_paths(
    store: &busty_store::Store,
    res: &busty_resolve::Resolution,
    inv: &Invocation,
) -> busty_codegen::ByDef<String> {
    use busty_resolve::{ModuleId, CRATE_ROOT};
    let modules = &res.modules.modules;
    // Each module's chain of names below its crate's head: empty for the crate
    // root, `["inner"]` for `mod inner` beside it.
    let mut names: Vec<Option<Vec<String>>> = vec![None; modules.len()];
    names[0] = Some(Vec::new());
    // The module a chain hangs under that names its crate: the crate root's child
    // for a module of this crate, an image's root, a floor root.
    let mut head: Vec<ModuleId> = vec![CRATE_ROOT; modules.len()];
    for (id, module) in modules.iter().enumerate() {
        if id == 0 {
            continue;
        }
        let Some(parent) = module.parent else { continue };
        head[id] = match parent == CRATE_ROOT {
            true => id as ModuleId,
            false => head[parent as usize],
        };
        let mut chain = names.get(parent as usize).cloned().flatten();
        if let Some(chain) = chain.as_mut() {
            chain.push(module.name.clone());
        }
        names[id] = chain;
    }
    // Each module's crate, and whether the head module *is* that crate: a floor
    // root or a dependency's image is the crate (`core`, `clap_builder`), while a
    // `mod inner` beside the crate root is a name the path still carries.
    let mut crate_of: Vec<&str> = vec![inv.crate_name.as_str(); modules.len()];
    let mut head_is_the_crate: Vec<bool> = vec![false; modules.len()];
    for (id, spelling) in crate_of.iter_mut().enumerate() {
        let at = head[id];
        if let Some((name, _)) = res.floor_roots.iter().find(|(_, root)| *root == at) {
            *spelling = name.as_str();
            head_is_the_crate[id] = true;
            continue;
        }
        if let Some(image) = res.extern_images.iter().find(|image| image.root == at) {
            *spelling = image.krate.as_str();
            head_is_the_crate[id] = true;
        }
    }
    let mut out = busty_codegen::ByDef::new();
    for (def, row) in store.defs.iter().enumerate() {
        if !matches!(
            row.kind,
            busty_store::def_kind::STRUCT | busty_store::def_kind::ENUM | busty_store::def_kind::UNION | busty_store::def_kind::TRAIT
        ) {
            continue;
        }
        let Some(name) = store.get_str(row.name) else { continue };
        let module = res.module_of(def as busty_store::DefId);
        let mut path = String::from(crate_of.get(module as usize).copied().unwrap_or_default());
        // The chain's first segment is the head module itself — a spliced crate's
        // root or a dependency's — whose spelling `crate_of` already answers; for a
        // module of this crate the segment is a name the path keeps.
        let skip = usize::from(head_is_the_crate.get(module as usize).copied().unwrap_or(false));
        for segment in names.get(module as usize).cloned().flatten().unwrap_or_default().iter().skip(skip) {
            path.push_str("::");
            path.push_str(segment);
        }
        path.push_str("::");
        path.push_str(name);
        out.push(def as busty_store::DefId, path);
    }
    out
}

pub fn compile(inv: &Invocation, s: &mut Session) -> Status {
    s.error_format_hint = inv.error_format;
    // A run asked for the memory rows or the phase stamps is asked for the heap
    // accounting too: the capacity rows say what a structure costs, and the
    // allocator's own counter is what says how much of the process the named
    // structures do not explain. Both are opt-in because the counter is per
    // allocation and the tree walks below are per node.
    if s.stamps.wanted() || Session::is_print_memory(inv) {
        s.accounting = true;
        crate::accounting::enable();
    }
    let accounted_ast = |s: &Session, items: &[busty_syntax::ItemTree]| {
        if s.accounting {
            crate::accounting::set_tree_rows(
                busty_syntax::body_bytes(items),
                busty_syntax::token_bytes(items),
            );
        }
    };

    // Flags that were accepted by the parser and cannot be honoured here are
    // refused before any phase runs: an artifact a build asked for and did not
    // get is worse than a build that stops. `--emit` kinds this build does not
    // write are refused at the parse (see `EmitSet::parse`), so nothing is left
    // to check here for them.
    if let Some(request) = s.stop_request.clone() {
        match StopBoundary::from_name(&request) {
            Some(boundary) => s.stop_after = Some(boundary),
            None if StopBoundary::fused_phase(&request) => {
                s.diags.error(
                    Code::UNSUPPORTED,
                    Span::DUMMY,
                    format!(
                        "BUSTY_STOP_AFTER={request}: `{request}` is not a boundary this pipeline has. \
The per-item phases (typeck, mir, borrowck, mono, codegen) run fused inside one pass, so there \
is no point between them to stop at; the boundaries are {}.",
                        StopBoundary::names()
                    ),
                );
                return finish(s, inv, None);
            }
            None => {
                s.diags.error(
                    Code::UNSUPPORTED,
                    Span::DUMMY,
                    format!(
                        "BUSTY_STOP_AFTER={request}: no such boundary; the boundaries are {}",
                        StopBoundary::names()
                    ),
                );
                return finish(s, inv, None);
            }
        }
    }
    if inv.codegen.lto != "off" {
        s.diags.error(
            Code::UNSUPPORTED,
            Span::DUMMY,
            format!(
                "-C lto={} is not implemented: whole-crate IR is the shape this compiler removes",
                inv.codegen.lto
            ),
        );
        return finish(s, inv, None);
    }
    // `BUSTY_AST_ARENA=replace` builds bodies as flat nodes instead of the boxed
    // tree, and no phase after the parse has been converted to read them. A run
    // that did not stop at that boundary would compile empty bodies silently, so
    // the mode is refused rather than honoured with a wrong program.
    if matches!(busty_syntax::arena_mode(), busty_syntax::ArenaMode::Replace)
        && s.stop_after != Some(StopBoundary::Parse)
    {
        s.diags.error(
            Code::UNSUPPORTED,
            Span::DUMMY,
            "BUSTY_AST_ARENA=replace builds flat bodies that no later phase reads yet: it is only \
legal with BUSTY_STOP_AFTER=parse, and it is refused rather than compiling empty bodies",
        );
        return finish(s, inv, None);
    }
    // A proc-macro `--extern` is a dylib this build loads and expands (it reads no
    // metadata, exactly as rustc reads none for one). Every other extern is a
    // crate this compiler compiled itself, so its `.rmeta` beside the `.rlib` is
    // **this** compiler's image — the one format it can read. rustc's own images
    // are refused by name rather than guessed at.
    let externs = match read_externs(inv, &mut s.diags) {
        Some(externs) => externs,
        None => return finish(s, inv, None),
    };
    // A dependency's `#[macro_export]` macros, handed to expansion before the walk:
    // `use dep::name;` binds one and the arms of one of `dep`'s macros may invoke
    // another of its own. This is the crate's whole macro surface, and it is read
    // from the image rather than from the dependency again.
    for (krate, index) in &externs.crates {
        let macros: Vec<(String, String)> = index.macros.iter().map(|mac| (mac.name.clone(), mac.body.clone())).collect();
        if !macros.is_empty() {
            s.expansion.import_macros(krate, &macros);
        }
        // And the macros it re-exported out of a crate this build ships, because a
        // dependency's own arms invoke them by path: anyhow's `bail!` writes
        // `$crate::__private::format_args!`, which is `alloc::format_args` under a
        // module of anyhow's. Nothing of the macro crosses — the expansion is the
        // shipped one — so what the engine is handed is the path and the name.
        let reexports: Vec<(String, String)> =
            index.macro_reexports.iter().map(|item| (item.path.clone(), item.name.clone())).collect();
        if !reexports.is_empty() {
            s.expansion.import_macro_reexports(krate, &reexports);
        }
    }
    if inv.codegen.incremental.is_some() {
        s.diags.push(busty_diag::Diagnostic::warning(
            None,
            Span::DUMMY,
            "incremental compilation is accepted and ignored: this build recompiles the crate",
        ));
    }
    if inv.codegen.overflow_checks {
        // The divergence is named where it is decided: rustc's debug build panics
        // on an overflowing `+`, and this build's arithmetic wraps. A warning is
        // the same shape `-C incremental` and `-C debuginfo` get: accepted, said
        // out loud, and not pretended to be implemented.
        s.diags.push(busty_diag::Diagnostic::warning(
            None,
            Span::DUMMY,
            "overflow checks are accepted and not emitted: this build's integer arithmetic wraps on overflow",
        ));
    }
    if inv.codegen.debuginfo > 0 {
        s.diags.push(busty_diag::Diagnostic::warning(
            None,
            Span::DUMMY,
            format!(
                "-C debuginfo={} is accepted and not emitted: this build writes no debug information",
                inv.codegen.debuginfo
            ),
        ));
    }

    // 1. The input. v1 takes the crate root and reads it; `mod` file loading is a
    //    parse-phase detail (each file is parsed and lowered before the next is
    //    read, which is what keeps the phase on one file's budget).
    let (name, src) = match read_input(inv) {
        Ok(pair) => pair,
        Err(message) => {
            s.diags.error(Code::UNSUPPORTED, Span::DUMMY, message);
            return finish(s, inv, None);
        }
    };
    let input_path = inv.input.clone();
    let Some(file) = s.sources.add(name, src) else {
        s.diags.error(Code::UNSUPPORTED, Span::DUMMY, "more than 65,535 source files");
        return finish(s, inv, input_path.as_deref());
    };
    s.crate_files.push(file);
    let text = s.sources.get(file).map(|f| f.src.clone()).unwrap_or_default();

    // 2. Parse the crate root, then every file a `mod name;` names. A module
    //    file's items are spliced into the module that declared it, so one tree
    //    stands for the whole crate and every later phase walks one shape.
    s.trace.push(Phase::Parse);
    let before_parse = crate::accounting::live();
    // The tree census counts what this crate builds, so it starts from nothing:
    // a session that parses twice would otherwise publish the sum of both trees.
    busty_syntax::census::reset();
    let Some(mut parsed) = s.frontend.parse_file(file, &text, &mut s.diags) else {
        s.stamps.stamp(Phase::Parse, &s.store, &s.preludes());
        return finish(s, inv, input_path.as_deref());
    };
    s.account_parse(before_parse);
    accounted_ast(s, &parsed.items);
    if !apply_inner_attrs(s, file, &parsed.attrs, "") {
        s.stamps.stamp(Phase::Parse, &s.store, &s.preludes());
        return finish(s, inv, input_path.as_deref());
    }
    // The directory a root's `mod name;` is looked up in is the root file's own
    // directory, whatever the root is called: a crate root is not a module, so its
    // name says nothing about where its children live. A root read from stdin has
    // no directory at all.
    let root_dir = input_path
        .as_deref()
        .filter(|path| path.as_os_str() != "-")
        .and_then(|path| path.parent().map(Path::to_path_buf));
    if !load_modules(s, inv, &mut parsed.items, root_dir.as_deref(), root_dir.as_deref(), 0) {
        s.stamps.stamp(Phase::Parse, &s.store, &s.preludes());
        return finish(s, inv, input_path.as_deref());
    }
    // Every file the crate's `mod name;` items named is in the tree by now, so
    // this is the first reading of the parsed rows that describes the whole crate
    // rather than its root.
    accounted_ast(s, &parsed.items);
    // The crate's own `core`/`std` floor, shipped as source and parsed beside the
    // crate root. It is what `use core::fmt::…` resolves against: this build reads
    // no dependency's metadata, so the formatting traits, the `Formatter` and the
    // `Result` they return have to exist somewhere. Parsing it here rather than
    // registering it by hand keeps one registration path for every item.
    //
    // Both are read only when this crate can reach them: the crate's own text is
    // all in the map by now, which is the whole of what the decision needs. On an
    // empty crate the two parses are the entire front-end peak — 84 kB of Rust
    // through the front end costs about 4 MB, almost all of it the parse's own
    // transient tree — and a program that names nothing in them keeps nothing.
    // A test build writes a harness of its own over this crate, and that harness is
    // this compiler's source like the preludes are: it forces them. A crate with
    // no items names nothing either — an empty or comment-only file holds no
    // item whose resolution could read a prelude row — so the word scan is
    // skipped for it as well: building that set faults in the preludes' own
    // text (a few hundred kB of rodata) on the one crate shape that can never
    // use it, and the empty crate's peak is exactly that faulting.
    let mut demanded: Vec<&'static str> = Vec::new();
    if !s.ablate_prelude
        && (inv.test
            || Session::is_print_ast_census(inv)
            || !externs.crates.is_empty()
            || !externs.dependencies.is_empty()
            || (!parsed.items.is_empty() && names_the_prelude(s)))
    {
        // The floor's `alloc::rc` re-export names `crate::std::rc`, so it is spliced
        // exactly when this crate reaches `std::rc` — the same word scan that keeps
        // the `"rc"` fragment. Both or neither: an always-present `pub use` of a
        // module that was demanded away is an import no program wrote, and resolution
        // refuses it.
        //
        // Before this, the re-export was always there and `demanded_by` keeps a module
        // the floor names, so `std::rc` was kept for every crate: no crate refused,
        // and no crate elided it either. The 124 lines were spliced into every parse,
        // which is what this conditional takes away. What the conditional must not do
        // is decide from a file's name — the stdin root is `<stdin>`, and a scan that
        // filtered names read no text at all for a crate piped in.
        let mut wants = match crate_texts(s) {
            Some(texts) => {
                let mut texts = texts.into_iter();
                Floor {
                    proc_macro_build: inv.crate_types.iter().any(|kind| matches!(kind, crate::cli::CrateType::ProcMacro)),
                    // Set below from the demand set, which needs a floor to read.
                    mem: false,
                    cmp: false,
                    ops: false,
                    alloc_crate: crate::prelude::names_alloc_crate(texts.clone()),
                    alloc_rc: crate::prelude::names_rc(texts.clone()),
                    atomic: crate::prelude::names_atomic(texts.clone()),
                    arch: crate::prelude::names_arch(texts.clone()),
                    casemap: crate::prelude::names_casemap(texts.clone()),
                    hash: crate::prelude::names_hasher(texts.clone()),
                    ptr: crate::prelude::names_ptr(texts.clone()),
                    builders: crate::prelude::names_debug(texts.clone()),
                    scalar_rows: crate::prelude::names_scalar_rows(texts.clone()),
                    // Decided once the surface demand is known, just below: the floor's
                    // `core::str` and the surface's `std::str` are one decision.
                    text: false,
                    exact_size: crate::prelude::names_exact_size(texts.clone()),
                    iter_adaptors: crate::prelude::names_iter_adaptors(texts.clone())
                        || crate::prelude::names_exact_size(texts.clone()),
                    prim_mods: crate::prelude::names_primitive_modules(texts.clone()),
                    slice_iter: crate::prelude::names_slice_iter(texts.clone()),
                    slice_parts: crate::prelude::names_slice_parts(texts.clone()),
                    char_predicates: crate::prelude::names_char_predicates(texts.clone()),
                    any: crate::prelude::names_any(texts.clone()),
                    num: crate::prelude::names_num(texts.clone()),
                    hint: crate::prelude::names_hint(texts.clone()),
                    marker: crate::prelude::names_marker(texts.clone())
                        || externs_mention(&externs, "core::marker::PhantomData"),
                    debug_format: crate::prelude::names_debug_format(texts.clone()),
                    display_rows: crate::prelude::names_display(texts.clone()),
                    radix: crate::prelude::names_radix(texts.clone()),
                    box_rows: crate::prelude::names_boxed(texts.clone()),
                    vec_into_iter: crate::prelude::names_vec_into_iter(texts.clone())
                        || externs_body_mention(&externs, "alloc::vec::IntoIter"),
                    proc_macro: crate::prelude::names_proc_macro(texts.clone()),
                    alloc: crate::prelude::alloc_modules(texts),
                }
            }
            None => Floor::every(),
        };
        // The `None` arm above builds `Floor::every()`, whose one false field is the
        // proc-macro flavour: it is a property of the invocation, not of the crate's
        // text, so it is set for every arm here rather than repeated in each.
        let wants = Floor {
            proc_macro_build: inv.crate_types.iter().any(|kind| matches!(kind, crate::cli::CrateType::ProcMacro)),
            ..wants
        };
        // A test build wraps the crate in this compiler's own harness, which no
        // crate text describes; it keeps the superset.
        let mut wants = match inv.test {
            true => Floor { mem: true, cmp: true, ops: true, ..wants },
            false => wants,
        };
        // `alloc::vec::IntoIter` is a member of the crate's own module, so a crate
        // that names the iterator type needs the module that declares it — otherwise
        // the vec fragment is gated on and the module it lives in is not spliced.
        let wants = Floor { alloc_crate: wants.alloc_crate || wants.vec_into_iter, ..wants };
        // The demand answer, forced by the instrument when a paired row needs both
        // arms of one fragment from one binary: `BUSTY_ALLOC_CRATE=on|off` is the
        // switch, and nothing else reads it. Forced first, so the plain floor the text
        // decision prices below is the one this compile will actually splice.
        let mut wants = match crate::prelude::alloc_crate_forced() {
            Some(forced) => Floor { alloc_crate: forced, ..wants },
            None => wants,
        };
        let wants = match wants.proc_macro_build {
            true => Floor {
                alloc_crate: true,
                alloc_rc: true,
                exact_size: true,
                iter_adaptors: true,
                builders: true,
                scalar_rows: true,
                text: true,
                // The expander this compiler generates into the crate names the
                // surface (`crate::__busty_proc_macro_crate::TokenStream`), so a
                // proc-macro build cannot lack it however little its own text says.
                proc_macro: true,
                ..wants
            },
            false => wants,
        };
        let mut wants = wants;
        // A dependency's image may carry a type of the `proc_macro` crate — every
        // `proc-macro2` image does, because `Span::unwrap` answers
        // `proc_macro::Span` — and a crate that writes none of those names still
        // calls through the signature that crosses them. The surface is spliced for
        // it exactly as the crate's own text would have spliced it: without one, the
        // reader has no `Span` to bind the carried signature to and refused the item
        // — an error about this build, for a program rustc compiles. It costs the
        // surface's 383 lines, and only for a crate that roots such an image.
        wants.proc_macro = wants.proc_macro || crate::prelude::carried_proc_macro(&externs);
        // A proc-macro build's surface is not a name a crate writes: the crate names
        // `proc_macro` and the surface *is* the shared token tree, so it reaches
        // `Rc` (a stream is shared, not copied), `Vec`/`String` (the trees and their
        // text), `format!` and the walk's `ExactSizeIterator` without the crate ever
        // writing those names. Forced here for that one crate type, so no other
        // crate pays for a surface it cannot reach.
        // The floor's `core::str` and the surface's `std::str` are spliced together or not
        // at all, and the surface's demand is read from the crate's own words — so the
        // answer is taken against a floor without `core::str` and carried into both.
        let crate_files_now = s.crate_files.clone();
        // The images this crate reads are part of the demand scan and not an
        // addition to its answer: a dependency's record can carry
        // `std::ffi::CString` as a self type while the dependent writes none of
        // those words, and a fragment spliced away is a row withheld with a warning
        // for a type the dependent could have had. A module spliced for the image
        // then keeps the modules its own text names, by the same rule — and so does
        // a module a carried record *roots*: `proc-macro2`'s `Ident::cmp` answers
        // `core::cmp::Ordering` in a crate whose own text names no `cmp` at all, and
        // a reader with no `cmp` fragment has no type to bind that signature to.
        let mut image_modules = crate::prelude::image_demand(&externs);
        for module in crate::prelude::carried_modules(&externs) {
            if !image_modules.contains(&module) {
                image_modules.push(module);
            }
        }
        wants.alloc_crate = wants.alloc_crate || image_modules.contains(&"alloc");
        wants.hint = wants.hint || image_modules.contains(&"hint");
        let named = crate::prelude::demand_with(&s.sources, &crate_files_now, &core_prelude(wants), &image_modules);
        // `core::{mem, cmp, ops}` are decided by the same demand set the `std`
        // re-exports are, and only after it is computed: a fragment this crate keeps
        // can name one (`ffi`'s `OsString::cmp` answers `core::cmp::Ordering`), and
        // a module elided while its re-export stands is an import no program wrote.
        wants.mem = named.contains(&"mem");
        wants.cmp = named.contains(&"cmp");
        wants.alloc_rc = wants.alloc_rc || named.contains(&"rc") || image_modules.contains(&"rc");
        wants.iter_adaptors = wants.iter_adaptors || image_modules.contains(&"iter");
        wants.slice_iter = wants.slice_iter || image_modules.contains(&"slice");
        // A dependency's image that names `core::hash::Hash` or a `collections`
        // type splices that surface; the collections fragment re-exports
        // `RandomState` and `DefaultHasher` from `core::hash`, so the concrete
        // hashers have to be spliced with it even when the crate's own text
        // names none.
        wants.hash = wants.hash || image_modules.contains(&"hash") || image_modules.contains(&"collections");
        // A range value walked by a `for` reaches `impl IntoIterator for Range<T>`,
        // and the literal that builds it (`0..4`) is no word the scan can see.
        wants.ops = named.contains(&"ops") || crate_texts(s).is_some_and(|t| crate::prelude::names_range_syntax(t.into_iter()));
        // The surface's `std::num` is `pub use crate::core::num::{..}`, so the two are
        // one decision: a crate that keeps that fragment keeps the floor module it
        // names. `named` is the wider answer — a spliced fragment can name the module
        // without the crate writing any of its names — so it decides, as for `text`.
        wants.num = wants.num || named.contains(&"num");
        // `thread` and `sync` bound a parameter with `Send`/`Sync` in their own text
        // (`spawn<F: FnOnce() + Send>`), so the crate keeps those traits without ever
        // writing their names.
        wants.marker = wants.marker || named.iter().any(|module| *module == "thread" || *module == "sync");
        let text = match crate_texts(s) {
            Some(texts) => crate::prelude::names_text(texts.into_iter()),
            None => true,
        }
            // The `proc_macro` surface declares `impl FromStr for TokenStream` and
            // `for Literal`, so a crate that names `proc_macro` is spliced with the
            // one floor module that trait lives in — the fragment's own text names
            // `core::str::FromStr`, and a floor fragment may not name a module the
            // demand rule can elide. `proc-macro2` is the crate that needs both, and
            // it reads text everywhere, so this costs it nothing.
            || wants.proc_macro
            || named.iter().any(|module| crate::prelude::TEXT_DEPENDENTS.contains(module));
        let demanded_now = crate::prelude::close_text(named, text);
        wants.text = text;
        // The closure runs over the floor *and* the spliced `std` fragments: a floor
        // body is not the only one a crate type-checks (`Cell::take` lives in the
        // `cell` fragment), and a fragment spliced for its type can carry a body that
        // calls a row the crate never names.
        if !wants.scalar_rows && crate::prelude::fragment_bodies_reach_scalar_rows(&demanded_now) {
            wants.scalar_rows = true;
        }
        let floor = core_prelude(wants);
        if let Some(prelude_file) = s.sources.add("<core>".to_owned(), floor.clone()) {
            s.core_file = Some(prelude_file);
            let before_prelude = crate::accounting::live();
            // The prelude is this compiler's own source, not the crate's: the census
            // covers the crate's tree, so it stops for the prelude's parse. `resume`
            // sits immediately after the parse rather than in the `Some` arm below, so
            // a prelude that fails to parse cannot leave the census paused for the rest
            // of the compile and halve every count after it.
            busty_syntax::census::pause();
            let t_floor = std::time::Instant::now();
            let parsed_prelude = s.frontend.parse_file(prelude_file, &floor, &mut s.diags);
            if std::env::var_os("BUSTY_PRELUDE_REPORT").is_some() {
                eprintln!(
                    "busty-prelude: floor {} bytes {} lines parse {:?}",
                    floor.len(),
                    floor.lines().count(),
                    t_floor.elapsed()
                );
                // Per fragment, because the floor is the sum of its parts and a landing
                // adds to one of them: a reader pricing a change needs the part that
                // grew, not the total it was already paying.
                for (name, body, spliced) in floor_parts(wants) {
                    if spliced {
                        eprintln!("busty-prelude: part {name} {} lines", body.lines().count());
                    }
                }
            }
            busty_syntax::census::resume();
            s.account_parse(before_prelude);
            match parsed_prelude {
                Some(prelude) => {
                    s.core_file = Some(prelude_file);
                    // In front of the crate's own items, for the same reason the `std`
                    // prelude goes in front: a field may name a generic floor type
                    // (`NonNull<u8>` in a container's representation), and the field
                    // pass builds `NonNull`'s template before it reads the field that
                    // instantiates it.
                    let mut items = prelude.items;
                    items.append(&mut parsed.items);
                    parsed.items = items;
                }
                None => {
                    s.stamps.stamp(Phase::Parse, &s.store, &s.preludes());
                    return finish(s, inv, input_path.as_deref());
                }
            }
        }
        // The standard library's surface is a module of the crate: the same Rust, read
        // by the same front end, so a program's `use std::fs::File` resolves like any
        // other path. It goes in front of the crate root's items, because a program
        // that named a `mod std` of its own would otherwise shadow it.
        // The crate's files, by id, travel with the map: the splice's demand scan
        // reads them, and its ids say which files are the crate where a name cannot.
        let crate_files = s.crate_files.clone();
        let Session { sources, frontend, diags, .. } = s;
        // The standard surface is this compiler's source too, so it is outside the
        // census for the same reason the prelude is: the rows are about the crate.
        busty_syntax::census::pause();
        let spliced =
            crate::prelude::splice(
                sources,
                &**frontend,
                diags,
                &mut parsed.items,
                demanded_now,
                wants.arch,
                wants.ptr,
                wants.prim_mods,
            );
        busty_syntax::census::resume();
        match spliced {
            Some((file, asked)) => {
                s.prelude_file = Some(file);
                demanded = asked;
            }
            None => {
                s.stamps.stamp(Phase::Parse, &s.store, &s.preludes());
                return stop_at(s, inv, Phase::Parse, input_path.as_deref());
            }
        }
    }
    s.stamps.stamp(Phase::Parse, &s.store, &s.preludes());
    if s.stop_at(StopBoundary::Parse) {
        return finish(s, inv, input_path.as_deref());
    }

    // Items declared inside function bodies (`enum WordMode { … }` in heck's
    // `transform`) are hoisted to the enclosing module before anything below
    // reads the item list: derives then expand on them, lowering writes their
    // def rows, and a use of the name inside the body resolves to the module
    // item — which is where every later phase looks. The statement the body
    // carries computes nothing (the checker lowers it to no statement).
    hoist_nested_items(s, &mut parsed.items);

    // 3. Expand: item-level macros, then every body's, then the derives — a proc
    //    macro produces items, and everything after this phase sees the items that
    //    exist rather than the invocations that made them.
    s.trace.push(Phase::Expand);
    // A `mod name;` a macro writes names a real file, and the walk reads it. The
    // items in it are positioned at that file's own offsets, which is what pairs a
    // body's items with the body that declared them — one span per item, not one
    // span per file — so the walk mints the file's id against the source map's
    // length and the text is registered under it here, before anything reads a
    // span into it.
    // `line!()`'s answer is a position in the file the invocation sits in, so the
    // engine is told which path each real file's id stands for: it reads the text
    // back when the invocation needs the number, and never indexes the crate.
    if let Some(path) = input_path.as_deref() {
        s.expansion.set_file_path(file, path);
    }
    s.expansion.set_file_base(Some(s.sources.len().min(usize::from(u16::MAX)) as u16));
    s.expansion.expand_file(&mut parsed.items, &mut s.diags);
    s.expansion.set_file_base(None);
    for (name, text, header) in s.expansion.read_files() {
        let Some(file) = s.sources.add(name, text) else {
            s.diags.error(Code::UNSUPPORTED, Span::DUMMY, "more than 65,535 source files");
            break;
        };
        s.crate_files.push(file);
        if !apply_inner_attrs(s, file, &header, " in a module file a macro named") {
            break;
        }
    }
    // A call the expander could not honour is the end of the phase: the items it
    // would have written do not exist, so lowering what is there would report the
    // consequences (a missing function, a missing type) under a second code and
    // bury the one diagnostic the program needs.
    if s.diags.has_errors() {
        s.stamps.stamp(Phase::Expand, &s.store, &s.preludes());
        return stop_at(s, inv, Phase::Expand, input_path.as_deref());
    }
    // An item-level macro's output is items like any other: expansion put them in
    // the file's list in the place the call was written (a module included),
    // before derives are expanded, so a derive on an item a macro produced is
    // expanded too and a body a macro produced is expanded below.
    if !expand_all_derives(&mut parsed.items, inv, &mut s.diags) {
        // A refusal in expansion is the end of the phase: lowering the items that
        // exist so far would compile what a macro did not finish answering for, and
        // bury the refusal under the errors that follow from it.
        s.stamps.stamp(Phase::Expand, &s.store, &s.preludes());
        return stop_at(s, inv, Phase::Expand, input_path.as_deref());
    }
    // Taken inside the block below, from the last point at which the parsed trees
    // still hold their `const fn` bodies; read after it, while signatures register.
    let const_fns;
    {
        // Every body this phase expands, in every module: an `impl` block's
        // functions are bodies like any other, and a macro in one has to be
        // expanded or refused before a later phase sees it. Bodies the front
        // end stripped (`body_span` set) are the exception: their trees are
        // empty here, and the item pass re-reads and expands each one as it
        // reaches it — one at a time, dropped before the next — which is
        // also where a refusal in a deferred body stops the pass. `const fn`
        // bodies are materialised eagerly just below, because the evaluator
        // reads them while signatures register, and expanding them here is
        // what keeps that read honest.
        let ok = expand_bodies(&mut parsed.items, &mut *s.expansion, &mut s.diags);
        accounted_ast(s, &parsed.items);
        s.stamps.stamp(Phase::Expand, &s.store, &s.preludes());
        if !ok {
            // A body with a macro this engine cannot expand must not reach a later
            // phase half-expanded: expansion has already said which macro, with a
            // code, and the build stops here.
            return stop_at(s, inv, Phase::Expand, input_path.as_deref());
        }
        if s.stop_at(StopBoundary::Expand) {
            return finish(s, inv, input_path.as_deref());
        }
        // A test build gets its `main` from here, not from the crate: the harness
        // calls every `#[test]` the tree holds. It runs after expansion, because a
        // test a macro writes is as much a test as one written in the file, and
        // before lowering, because the harness is an item like any other.
        if inv.test && !append_test_harness(s, &mut parsed.items) {
            return finish(s, inv, input_path.as_deref());
        }
        // A proc-macro crate's registration is a generated item like the test
        // harness: it exists because of what the crate *is*, it is not the crate's
        // own source, and it has to be in the item list before lowering writes the
        // defs the loader's table names.
        if !append_proc_macro_registration(s, &mut parsed.items, inv) {
            return finish(s, inv, input_path.as_deref());
        }
        // The `const fn` bodies are read while signatures register, and lowering
        // moves every body out of the parsed tree first: the table is taken here,
        // from the last point at which the trees still hold their bodies. A
        // stripped `const fn` body is re-read here, once, and kept eager: it is
        // the one body shape the evaluator needs before the item pass exists.
        if !materialise_const_fns(s, &mut parsed.items) {
            return stop_at(s, inv, Phase::Expand, input_path.as_deref());
        }
        // An item an expansion declared inside a body is in the tree only now: the
        // hoist above ran before any macro did, and a deferred body's items were
        // read from its text. Everything below this line — lowering, registration,
        // the item pass — reads the item list, so the items are put in it here.
        hoist_expanded_items(s, &mut parsed.items);
        const_fns = busty_resolve::const_fns(&parsed.items);
        // The token streams are what a `macro_rules!` matcher reads, and expansion
        // is over: nothing below this line looks at an item's source again, so the
        // copy of the crate held as token trees goes back here rather than at the
        // end of the compile. It is the largest thing the parsed list holds.
        busty_syntax::drop_tokens(&mut parsed.items);
        // Every span this parse produced is one of this crate's own by now, and the
        // token streams that could still hold a proc-macro2 span are what
        // `drop_tokens` just released: the source text `proc_macro2` copied into its
        // thread-local map to answer `start()` for each of those files goes back
        // here, rather than staying resident for the rest of the compile.
        busty_syntax::release_parsed_spans();
        // 4. Lower into the flat store. One item, one row; the store's arenas are
        //    the budget, and nothing here is kept per file.
        s.trace.push(Phase::Lower);
        lower(s, &mut parsed.items);
        // Lowering cloned every scope it needs into the bodies table; the
        // tree's copies (a module-path `Vec<String>` per item) go back here,
        // before registration builds the resolver beside the tree.
        busty_syntax::drop_scopes(&mut parsed.items);
        // The tree is final: expansion, lowering and the scope drop are what change
        // its shape, and registration only reads it. Its slack is resident through
        // the whole of registration, and registration is the boundary a
        // `--emit=metadata` build (`cargo check`) peaks at.
        compact_tree(&mut parsed.items);
        accounted_ast(s, &parsed.items);
    }
    s.stamps.stamp(Phase::Lower, &s.store, &s.preludes());
    if s.stop_at(StopBoundary::Lower) {
        return finish(s, inv, input_path.as_deref());
    }

    // 5. Register every signature and impl header before a single body is checked.
    s.trace.push(Phase::Resolve);
    // Items whose kind this build does not implement are refused here, by name,
    // before any body runs and **before registration**. Half a crate compiled is
    // worse than none: a `struct` this compiler cannot lay out would make every
    // function that touches it wrong, and the build would say nothing.
    //
    // Before registration, and not after, because registration is where a *use* of
    // the item fails: a `union` a struct field or a signature names was reported as
    // `E0425 cannot find type `Bits`` with the refusal never printed, which is the
    // compiler losing the sentence it had for the program it could not compile.
    // The kind is a fact about the item, so it is decided on the tree alone.
    //
    // Item-level macros are left to expansion, which has already refused them by
    // name; every other item outside the kinds this layer compiles is refused here,
    // once — and a refusal about an item a macro produced names that macro and its
    // crate, because the source has no line to look at.
    let mut unsupported: Vec<(Span, String)> = Vec::new();
    walk_items(&parsed.items, &mut |item| {
        if let Some(refused) = refuse_item(item) {
            unsupported.push(refused);
        }
    });
    if !unsupported.is_empty() {
        for (span, refused) in unsupported {
            s.diags.error(Code::UNSUPPORTED, span, refused);
        }
        return stop_at(s, inv, Phase::Resolve, input_path.as_deref());
    }
    // The two reads the driver still needs from the item tree are taken here, before
    // `register` consumes it: the accounting rows (whole-tree body/token bytes, only
    // in accounting mode) and the variadic `fn` spans. Both used to be read after
    // registration, which pinned the tree until the phase ended; it is now dropped
    // inside `register` before the pass peak, so these are captured now and reported
    // at their original places below.
    let accounting_rows = s
        .accounting
        .then(|| (busty_syntax::body_bytes(&parsed.items), busty_syntax::token_bytes(&parsed.items)));
    let mut variadic: Vec<Span> = Vec::new();
    walk_items(&parsed.items, &mut |item| {
        if let ItemData::Fn(f) = &item.data {
            if f.variadic {
                variadic.push(item.span);
            }
        }
    });
    let proc_macro_build = inv.crate_types.iter().any(|kind| matches!(kind, crate::cli::CrateType::ProcMacro));
    release_crate_sources(s);
    crate::trim_heap();
    let mut resolution = busty_resolve::register(
        &mut s.store,
        parsed,
        const_fns,
        &externs,
        &s.hoisted,
        &s.block_uses,
        proc_macro_build,
        &mut s.diags,
    );
    restore_crate_sources(s);
    // The modules the splice left out, recorded against the resolver before any
    // phase asks about one: a demand-only module the crate does not need has a node
    // in the surface table and no text in the crate, and a path through it must not
    // answer as though the emitted crate contained it.
    let omitted = crate::prelude::omitted(&demanded);
    resolution.mark_unspliced(&omitted.iter().map(|(module, fragment)| (module.as_str(), *fragment)).collect::<Vec<_>>());
    // A derive is a declaration about the artifact: `#[proc_macro_derive]` on a
    // function is an expander, and only a `--crate-type proc-macro` build has a
    // loader that would ever call it. rustc refuses the attribute in any other
    // crate type, and so does this build — by name, at the declaration, because a
    // library that "compiled" and exported nothing a loader reads is the silent
    // failure this check exists to prevent.
    if !proc_macro_build && !resolution.proc_macro_derives.is_empty() {
        let first = &resolution.proc_macro_derives[0];
        s.diags.error(
            Code::UNSUPPORTED,
            Span::DUMMY,
            format!(
                "`#[proc_macro_derive({})]` on the function `{}` needs a `--crate-type proc-macro` build, and this crate is not one",
                first.name, first.function
            ),
        );
        return stop_at(s, inv, Phase::Resolve, input_path.as_deref());
    }
    // A `--test` build's entry point is the generated harness, not the crate's
    // `main`: the crate's function stays callable, and the harness gets the `main`
    // symbol. Registration found the crate's `main` first, so it is replaced here.
    if inv.test {
        if let Some(harness) = resolution.lookup_value(&s.store, busty_resolve::CRATE_ROOT, "busty_test_harness_main") {
            resolution.main = Some(harness);
        } else {
            s.diags.error(
                Code::NOT_BUILT,
                Span::DUMMY,
                "the test harness did not register: `busty_test_harness_main` is missing",
            );
            return stop_at(s, inv, Phase::Expand, input_path.as_deref());
        }
    }
    // Which prelude routine each def is, and which prelude type is which: `?`,
    // the `for` loop and the backend all read this table rather than a name. A
    // crate that reached no prelude item has no rows to classify, and a table with
    // no rows is the answer rather than a defect: every phase that needs one asks
    // `Store::prelude`, which is `None`.
    if !s.diags.has_errors()
        && !s.preludes().is_empty()
        && !crate::prelude::classify(&mut s.store, &mut resolution, &mut s.diags)
    {
        return stop_at(s, inv, Phase::Resolve, input_path.as_deref());
    }
    // A dependency's signature that names the floor's `Result` was left unbound
    // while its image was read, because `Result` had no parameters then and an
    // instantiation would have answered the bare template — the shape that made a
    // `Result` across a crate boundary a segfault rather than a value. The floor's
    // table is installed now, so the records settle here, before anything reads a
    // signature.
    if !s.diags.has_errors() && !resolution.settle_extern_results(&mut s.store, &mut s.diags) {
        return stop_at(s, inv, Phase::Resolve, input_path.as_deref());
    }
    if let Some((body, tokens)) = accounting_rows {
        crate::accounting::set_rows(body, tokens, resolution.resident_bytes());
    }
    s.stamps.stamp(Phase::Resolve, &s.store, &s.preludes());

    // A signature or a declaration this build cannot register is a coded refusal,
    // and the body that names it would only repeat itself as a missing signature:
    // the build stops at the phase that refused, and says that it did.
    if s.diags.has_errors() {
        return stop_at(s, inv, Phase::Resolve, input_path.as_deref());
    }
    if s.stop_at(StopBoundary::Resolve) {
        return finish(s, inv, input_path.as_deref());
    }

    // A binary crate without a `main` is rustc's E0601 on every artifact path,
    // `cargo check` included: the metadata path cannot skip it either.
    if inv.crate_types.contains(&CrateType::Bin) && resolution.main.is_none() {
        s.diags.error(
            Code::MAIN_NOT_FOUND,
            Span::DUMMY,
            format!("`main` function not found in crate `{}`: a binary crate needs a `fn main()`", inv.crate_name),
        );
        return finish(s, inv, input_path.as_deref());
    }

    // A variadic signature is a fact the def row has no bit for, so it is refused
    // here rather than dropped: `fn main(...)` built and printed before this. The
    // spans were read off the item tree before `register` consumed it, the items a
    // derive produced included: one a derive made is as variadic as one written in
    // the file.
    if !variadic.is_empty() {
        for span in variadic {
            s.diags.error(
                Code::UNSUPPORTED,
                span,
                "a variadic function (`...` in the parameter list) is not implemented in this build",
            );
        }
        return stop_at(s, inv, Phase::Resolve, input_path.as_deref());
    }

    // A `where` clause whose subject names no parameter — `where i64: Show`,
    // `where Self::Item: Clone` in an `impl` — is settled by the declaration
    // itself, and rustc refuses a failing one whether or not anything calls the
    // item. Registration is where the impls it asks about are finished, so it is
    // judged here and not where the clause was read.
    if !resolution.check_closed_subjects(&mut s.store, &mut s.diags) {
        return stop_at(s, inv, Phase::Resolve, input_path.as_deref());
    }

    // 6. Coherence: crate-wide, once. This layer's `impl` blocks are inherent and
    //    their methods share one namespace per type, which registration has
    //    already refused a duplicate in — so the index holds no trait impl and no
    //    body consults it. The pass still runs, on the order the design fixes, and
    //    it is what refuses a conflicting pair the day a trait impl arrives.
    s.trace.push(Phase::Coherence);
    let coherence = build_coherence(&s.store, &resolution, &mut s.diags);
    // The index is the trait-impl surface: registration refuses an overlapping
    // pair (E0119), and the key it is built in is the store's type row. What this
    // asserts is that the index and the store agree on which impls are trait impls
    // — a disagreement would mean the pass is reading a different crate than
    // registration wrote.
    debug_assert_eq!(
        coherence.entries(),
        s.store.impls.iter().filter(|row| row.trait_ty != 0).count(),
        "the coherence index and the store disagree on how many impls are trait impls"
    );
    s.stamps.stamp(Phase::Coherence, &s.store, &s.preludes());
    if !s.diags.has_errors() && s.stop_at(StopBoundary::Coherence) {
        return finish(s, inv, input_path.as_deref());
    }

    // 6b. Every module-level constant, read or not: rustc checks each item, and a
    //     constant whose value is not a constant expression or is of the wrong
    //     type is an error in a crate that never uses it. A constant a body reads
    //     is checked again there, which is the same check at the same type.
    let mut refused_consts: Vec<DefId> = Vec::new();
    for def in 0..s.store.counts().defs {
        if s.store.defs.get(def as usize).map(|row| row.kind) == Some(busty_store::def_kind::CONST) {
            if !check_item_const(&mut s.store, &mut resolution, def, &mut s.diags) {
                refused_consts.push(def);
            }
        }
    }

    // The item tree is already released: `register` takes it by value and drops it
    // once its last reader inside the pass has run, before the phase peak, rather
    // than leaving it live through the whole item pass. Both driver reads of it —
    // the variadic spans and the accounting rows — were taken above, before the call.
    if s.accounting {
        crate::accounting::set_tree_rows(0, 0);
    }

    // Registration's growth slack goes back before the pass that holds every
    // table resident: doubling leaves up to 2x capacity on `Vec`s and
    // `HashMap`s, which at `tier:100k` is several MB of peak that no live row
    // needs. Tables the pass appends to regrow from live size.
    resolution.shrink_to_fit();
    s.store.shrink_to_fit();

    // 7. The per-item pass: check → MIR → borrowck → mono → codegen → drop.
    // Object paths live in `s.written` (the cleanup list `finish` drains):
    // a second local copy of every path was held beside it through the
    // archive. The linker steps build transient `Object` views from it.
    let mut instances = InstanceIndex::default();
    let bodies: Vec<u32> = (0..s.store.counts().bodies).collect();
    // The item pass fuses five phases per item; the trace records the pass, and
    // `items_checked` says how many bodies went through it.
    s.trace.extend([Phase::Typeck, Phase::Mir, Phase::BorrowCheck, Phase::Mono, Phase::Codegen]);
    let mut items_with_objects: Vec<DefId> = Vec::new();
    // `--emit=metadata` alone is `cargo check`: rustc stops before codegen, and so
    // does this, which is why a check needs no IR assembler.
    let wants_objects = inv.emit.link || inv.emit.obj;
    // An out-dir the caller named but did not create is created: rustc does, and a
    // build system that hands the compiler a fresh directory expects its artifacts.
    // This runs *before* the first object is written — it used to run after them,
    // so `--emit=link --out-dir fresh` failed on the object it was about to create
    // the directory for, while `--emit=metadata` worked, which is how a test that
    // only checked the metadata ordering let it through.
    if let Err(e) = std::fs::create_dir_all(&inv.out_dir) {
        s.diags.error(Code::UNSUPPORTED, Span::DUMMY, format!("could not create {}: {e}", inv.out_dir.display()));
        return finish(s, inv, input_path.as_deref());
    }
    // A body made of concrete types is checked once, as it always was. A generic
    // item is a *template*: it is checked once per instantiation, and each
    // instantiation is its own def — so the work list starts with every
    // non-generic body and grows as call sites name the instantiations they need,
    // which is this pipeline's answer to monomorphisation.
    // First in, first out: a body's instantiations are checked after the body
    // that asked for them and before the ones later call sites ask for, which is
    // the order the source reads and the order a reader fixes errors in.
    let mut work: std::collections::VecDeque<Job> = std::collections::VecDeque::new();
    // A body is compiled when something reaches it. The standard library this build
    // carries is spliced into every crate, so seeding the list with *every* body
    // would compile and emit the whole prelude for a crate that names none of it —
    // 27 objects for a `hello`, and an archive full of them for a library. So the
    // list starts with the crate's own bodies and grows as calls name the rest.
    let mut body_of: std::collections::HashMap<DefId, u32> = std::collections::HashMap::new();
    // Owners of opaque `impl Trait` returns are checked before every other
    // seeded body: their concrete type settles here, and a caller checked
    // first would meet a type nobody has named yet (the retry below covers
    // the chains this ordering alone cannot, but the common case settles
    // in one pass this way).
    let mut opaque_work: std::collections::VecDeque<Job> = std::collections::VecDeque::new();
    let preludes = s.preludes();
    for body in bodies {
        let owner = s.store.bodies.get(body as usize).map(|row| row.owner).unwrap_or(0);
        body_of.insert(owner, body);
        if !resolution.params(owner).is_empty() {
            continue;
        }
        // A prelude body is emitted only once a crate reaches it — both halves of
        // the prelude, the `std` surface and the `core` floor beside it — and a
        // `core::fmt` leaf is lowered by the compiler rather than checked and
        // emitted from the prelude's placeholder body: it has no program of its own.
        let from_prelude = s
            .store
            .defs
            .get(owner as usize)
            .map(|row| preludes.contains(&row.file))
            .unwrap_or(false);
        // A `Drop::drop` body the floor declares is emitted even though the floor's
        // own bodies wait for a call: a value's glue names that function's symbol
        // directly, so there is no call site to reach it from, and a declaration
        // without its body is a link error naming `glue_<n>`.
        let drop_of_a_floor_type = from_prelude && resolution.drops.iter().any(|(_, method)| *method == owner);
        if (from_prelude && !drop_of_a_floor_type) || resolution.builtins.methods.contains_key(&owner) {
            continue;
        }
        let job = Job { instance: owner, template: owner, body: Some(body), args: Vec::new(), chain: Vec::new() };
        match resolution.opaque_of(owner) {
            Some(_) => opaque_work.push_back(job),
            None => work.push_back(job),
        }
    }
    opaque_work.append(&mut work);
    let mut work = opaque_work;
    // How many times a body was set aside for an opaque owner to settle
    // first: bounded, so a cycle of opaque owners that call each other
    // ends in the ordinary refusal at the unsettled type, not a loop here.
    let mut opaque_attempts: std::collections::HashMap<DefId, u32> = std::collections::HashMap::new();
    let mut abandoned_bodies: std::collections::HashSet<DefId> = std::collections::HashSet::new();
    let mut scheduled: std::collections::HashSet<DefId> = work.iter().map(|job| job.instance).collect();
    // The `std` primitives the backend emits itself, by def. The names come from
    // the prelude, and an instantiation clones the row it was built from — so the
    // clone carries the same name and is added here as it is created, which is
    // what keeps a lookup by def the whole of the match.
    let mut intrinsics: Vec<(u32, String)> = (0..s.store.defs.len() as u32)
        .filter_map(|def| {
            let name = s.store.defs.get(def as usize).and_then(|row| s.store.get_str(row.name))?;
            match name.starts_with("__busty_") {
                true => Some((def, name.to_owned())),
                false => None,
            }
        })
        .collect();
    // The instantiation rows already folded into `intrinsics`: the fold reads
    // the rows one body created, and every row an earlier body created was read
    // when that body finished. Scanning the whole table per body is quadratic in
    // instantiations, which is what a crate that instantiates thousands pays.
    let mut instances_seen = 0usize;
    let mut codegen_instances_seen = resolution.instances.len();
    let mut intrinsics_index: busty_codegen::ByDef<String> = intrinsics.iter().cloned().collect();
    // The three functions a proc-macro build exports for its loader. Their symbol is
    // their own name rather than this crate's mangling, because a loader reads them
    // out of the dynamic symbol table by the names in `crate::prelude` — a mangled
    // name is a def id, and a def id is not something outside the crate can know.
    // Nothing in the crate calls any of them, so no call site has to agree.
    let proc_macro_exports: Vec<(busty_store::DefId, &str)> = match proc_macro_build {
        true => [
            crate::prelude::PROC_MACRO_PUT_SYMBOL,
            crate::prelude::PROC_MACRO_EXPAND_SYMBOL,
            crate::prelude::PROC_MACRO_ANSWER_SYMBOL,
        ]
        .iter()
        .filter_map(|name| {
            resolution.lookup_value(&s.store, busty_resolve::CRATE_ROOT, name).map(|def| (def, *name))
        })
        .collect(),
        false => Vec::new(),
    };
    // Only the `ByDef` indexes live here, seeded straight from the resolver's
    // tables: the `Vec` twins (`builtin_adts`, `instance_args`, `drops`) were
    // read by nobody once the indexes existed, and at `tier:100k` scale they
    // were a second full copy of every instance's arguments held through the
    // whole item pass.
    let mut drops_seen = 0usize;
    let mut builtin_index: busty_codegen::ByDef<busty_store::BuiltinAdt> =
        resolution.builtin_adts().into_iter().map(|row| (row.def, row)).collect();
    // The emitters that read an instantiation's arguments (`BTreeEntry`'s key and
    // value, `size_of`/`align_of`'s type) read them from `resolution.instances`
    // itself, which already holds one row per instantiation: an index built beside
    // it was a second `Box<[Ty]>` per ADT instance — 956 kB at `tier:100k` — and a
    // per-item fold to keep it current, for a lookup that table answers.
    // The drop bodies an instantiation runs are minted as the types are released,
    // so this index is filled by the per-item fold below rather than built here:
    // `drops_seen` starts at zero so that the first item folds every layout the
    // declaration pass made, exactly as the old up-front walk did. A minted body is
    // an instantiation like any other, and `queue_instances` schedules it — which
    // is why the fold runs before this item's codegen and is followed by one.
    let mut drops_index: busty_codegen::ByDef<busty_store::DefId> = busty_codegen::ByDef::default();
    let mut externs_index: busty_codegen::ByDef<String> = resolution.extern_symbols.iter().cloned().collect();
    // The `extern "C"` declarations: a call to one is a SysV call to a symbol this
    // crate does not define, which is the one fact the module text carries as
    // `declare ccc`.
    let mut c_abi_index: busty_codegen::ByDef<()> = resolution.c_abi.iter().cloned().collect();
    // Every named type's crate-qualified path, for the one reader that needs one:
    // `type_name` (and through it `PhantomData<T>`'s derived `{:?}`) writes
    // `alloc::rc::Rc<u8>` where a def row holds only `Rc`. Resolution is the only
    // phase that knows the chain of modules above a def, so the paths are built
    // here once and read by every item's body.
    let type_names = type_name_paths(&s.store, &resolution, inv);
    let mut position = 0usize;
    // The object stem every item's file/member name carries, built once
    // rather than formatted per item.
    let object_stem = format!("{}{}", inv.crate_name, inv.codegen.extra_filename);
    // The parsed trees of the last few deferred bodies: a template's
    // instantiations are queued together and each one used to parse the same
    // text off the source again.
    let mut body_cache = BodyCache::new();
    while let Some(job) = work.pop_front() {
        if s.store.defs.get(job.instance as usize).map(|row| Some(row.file) != s.prelude_file).unwrap_or(true) {
            s.items_checked += 1;
        }
        // One body at a time. A deferred body is re-read from its span in the
        // source the session keeps, expanded under its item's scope, and
        // dropped with its object — for a template too, which re-reads the
        // same bytes per instantiation instead of keeping its tree resident
        // for the compile. An eager body (a macro's, a derive's, a `const fn`
        // materialised for its evaluator) is taken out of its slot, or cloned
        // for a template, exactly as bodies were before spans existed.
        // Where this body's MIR comes from. A **local** body is the crate's own
        // tree, re-read from its span and checked with the instantiation's
        // arguments. An **imported** one is a generic template the declaring crate
        // carried in its side file: the dependency already checked and borrow-checked
        // it, so there is no tree here to check — this crate substitutes the
        // arguments into its locals and emits the object under its own symbol.
        let (mut mir, mut closure_bodies) = match job.body {
            None => {
                let Some(imported) = resolution.foreign_bodies.get(&job.template).cloned() else {
                    s.diags.error(
                        Code::NOT_BUILT,
                        Span::DUMMY,
                        format!(
                            "the instantiation of def {} (`{}`) has no body: the side file that named it carries none",
                            job.template,
                            s.store.def_name(job.template).unwrap_or("?"),
                        ),
                    );
                    return finish(s, inv, input_path.as_deref());
                };
                resolution.chain = job.chain.clone();
                let (mir, imported_closures) = match crate::carry::instantiate(&mut s.store, &mut resolution, &imported, &job.args, job.instance) {
                    Ok(built) => {
                        if let Some(sig) = resolution.sigs.get_mut(job.instance) {
                            sig.ret = built.0.ret;
                        }
                        built
                    }
                    // The reason is the encoder's own sentence: "a value of type
                    // `Text` is left behind", "`m` is a body the declaration
                    // provides" — a reader has to know *which* shape stopped it,
                    // and one sentence for every refusal sends them to look at the
                    // whole body.
                    Err(why) => {
                        s.diags.error(
                            Code::UNSUPPORTED,
                            Span::DUMMY,
                            format!(
                                "`{}` is a generic item of a dependency, and this instantiation is not implemented: {why}",
                                s.store.def_name(job.template).unwrap_or("?"),
                            ),
                        );
                        return finish(s, inv, input_path.as_deref());
                    }
                };
                // An imported body that calls a template mints the instantiation
                // here, and its body is lowered by the same work list a local call's
                // is: the side file that named it is read the way it is for the
                // calling template itself.
                if !queue_instances(s, &mut resolution, &body_of, &mut work) {
                    return finish(s, inv, input_path.as_deref());
                }
                if position == 0 {
                    s.stamps.stamp(Phase::Typeck, &s.store, &s.preludes());
                    s.stamps.stamp(Phase::Mir, &s.store, &s.preludes());
                    s.stamps.stamp(Phase::BorrowCheck, &s.store, &s.preludes());
                }
                (mir, imported_closures)
            }
            Some(local_body) => {
            let Some((params, deferred, scope)) = s
                .bodies
                .get(local_body as usize)
                .and_then(|slot| slot.as_ref())
                .map(|lowered| (lowered.params.clone(), lowered.span, lowered.scope.clone()))
            else {
                s.diags.error(
                    Code::NOT_BUILT,
                    Span::DUMMY,
                    format!("body {} was lowered and has no statement tree: lowering and the body table disagree", local_body),
                );
                return finish(s, inv, input_path.as_deref());
            };
            // Whether this attempt *took* the body's tree out of its slot: a taken
            // tree has no second attempt to read, so a body whose tree was taken
            // cannot be set aside and rechecked below.
            let mut body_taken = false;
            let ast = match deferred {
                Some(span) => {
                    // The text behind a span is parsed once per body while a burst of
                    // instantiations needs it, not once per instantiation: see
                    // [`BodyCache`]. A miss is the only read of the source, so the
                    // copy of the body's bytes is inside it.
                    if body_cache.get(local_body).is_none() {
                        let Some(src) = s.sources.get(span.file).map(|file| file.src[span.lo as usize..span.hi as usize].to_owned()) else {
                            s.diags.error(Code::NOT_BUILT, Span::DUMMY, format!("body {} names a file the session does not hold", local_body));
                            return finish(s, inv, input_path.as_deref());
                        };
                        let body = match parse_deferred_body(span.file, &src, span.lo, &s.cfgs, &mut s.diags) {
                            Some(body) => body,
                            // The refusal is already the diagnostic: the body parser
                            // named the program's own syntax at the byte that failed,
                            // and a second error blaming the item pass would be this
                            // compiler reporting its own reading of text it has the
                            // span of.
                            None => return finish(s, inv, input_path.as_deref()),
                        };
                        body_cache.insert(local_body, body);
                    }
                    let body = body_cache.get(local_body).expect("the body was parsed above");
                    // The body's macros expand here, under the scope of the item
                    // that wrote them — the expansion the crate-wide pass used to
                    // do while every tree was resident.
                    s.expansion.set_scope(scope);
                    // A deferred body was re-read from a real file, whose directory the
                    // engine already holds by `FileId`; nothing was spliced.
                    s.expansion.set_item_dir(None);
                    match s.expansion.expand_body(body, &mut s.diags) {
                        Some(expanded) => expanded,
                        None => return finish(s, inv, input_path.as_deref()),
                    }
                }
                // While an opaque type is unsettled a body may be rechecked (see
                // the retry at its check below), so its eager tree is cloned
                // rather than taken: a taken tree has no second attempt to read.
                None => match job.args.is_empty() && !resolution.has_unsettled_opaque() {
                    true => {
                        body_taken = true;
                        match s.bodies.get_mut(local_body as usize).and_then(|slot| slot.take()) {
                        Some(lowered) => lowered.ast,
                        None => {
                            s.diags.error(
                                Code::NOT_BUILT,
                                Span::DUMMY,
                                format!("body {} was lowered and has no statement tree: lowering and the body table disagree", local_body),
                            );
                            return finish(s, inv, input_path.as_deref());
                        }
                        }
                    }
                    false => match s.bodies.get(local_body as usize).and_then(|slot| slot.as_ref()) {
                        Some(lowered) => lowered.ast.clone(),
                        None => {
                            s.diags.error(
                                Code::NOT_BUILT,
                                Span::DUMMY,
                                format!("body {} was lowered and has no statement tree: lowering and the body table disagree", local_body),
                            );
                            return finish(s, inv, input_path.as_deref());
                        }
                    },
                },
            };
            let self_ty = match resolution.self_ty_of_method(job.template) {
                Some(template_ty) => resolution.subst_ty(&mut s.store, template_ty, &job.args),
                None => None,
            };
            resolution.chain = job.chain.clone();
            // A body that comes back unbuilt *without* a diagnostic is the worst
            // outcome this compiler can produce: `finish` reports no error, the crate
            // "succeeds", and the object it writes is missing that function's code — a
            // program that prints nothing rather than one that fails. Every `None` in
            // the checker is meant to have said why, so a silent one is this build's own
            // defect and is reported as one here rather than discovered at run time.
            let diagnosed_before = s.diags.errors();
            // While an opaque return is unsettled, this attempt's diagnostics go
            // to a scratch bag: a body that met an unsettled opaque is set aside
            // and rechecked once its owner settles, and the first attempt's
            // errors (against a type that was not named yet) must not survive
            // into the build that the retry decides.
            // While an opaque return is unsettled, this attempt's diagnostics go
            // to a scratch bag: a body that met an unsettled opaque is set aside
            // and rechecked once its owner settles, and the first attempt's
            // errors (against a type that was not named yet) must not survive
            // into the build that the retry decides. The bag is swapped whatever
            // this body turns out to meet, because whether it met one is only
            // known after the check has run.
            let mut saved_diags = std::mem::replace(&mut s.diags, Diags::new());
            // A call that answered an opaque `impl Trait` nobody has settled yet is
            // the one meeting an unify does not see: the method, the field or the
            // `for` loop over the return is judged against a type the checker
            // cannot name, and the attempt's errors say "no method named … for
            // `impl Trait`". The instantiation that settles it was queued by this
            // attempt, so the body is set aside exactly as the unify case is.
            let opaque_waits_before = resolution.opaque_waiting;
            let bodies_before = s.store.counts().bodies;
            let checked = check_body(
                &mut s.store,
                &mut resolution,
                &ast,
                &params,
                local_body,
                &job.args,
                self_ty,
                &mut s.diags,
                inv.lints,
                &refused_consts,
                &[s.prelude_file, s.core_file].into_iter().flatten().collect::<Vec<_>>(),
                // An instantiation is not the place a declaration's promise is
                // asked: the body is checked once, open, before its objects, and
                // anything this check would record is already recorded there.
                &mut Vec::new(),
                    true,
            );
            {
                let attempt_diags = std::mem::replace(&mut s.diags, std::mem::take(&mut saved_diags));
                let attempts = opaque_attempts.get(&job.instance).copied().unwrap_or(0);
                let met_unsettled = !body_taken
                    && (checked.as_ref().is_some_and(|checked| checked.opaque_needed)
                        || resolution.opaque_waiting != opaque_waits_before);
                if met_unsettled && attempts < 8 {
                    for body in bodies_before..s.store.counts().bodies {
                        if let Some(row) = s.store.bodies.get(body as usize) {
                            abandoned_bodies.insert(row.owner);
                        }
                    }
                    opaque_attempts.insert(job.instance, attempts + 1);
                    // The instantiations this attempt asked for join the list first:
                    // one of them is the body that settles the opaque this attempt
                    // could not read, so it has to run before this body is checked
                    // again — otherwise the retry meets the same unnamed type.
                    if !queue_instances(s, &mut resolution, &body_of, &mut work) {
                        return finish(s, inv, input_path.as_deref());
                    }
                    work.push_back(job);
                    continue;
                }
                // `saved_diags` was emptied by the `take` above, whose contents are
                // `s.diags` now; the bag to keep is that one, with this attempt's
                // errors on top. Reading `saved_diags` here kept nothing, so every
                // diagnostic an attempt raised before the swap — a `static`'s
                // overflow folded while a body read it — was dropped in silence.
                let mut restored = std::mem::take(&mut s.diags);
                for diag in attempt_diags.items() {
                    restored.push(diag.clone());
                }
                s.diags = restored;
            }
            let Some(mut checked) = checked else {
                // Only a crate that was clean: a checker that returned nothing after an
                // earlier error already failed the build, and its silence is that
                // failure's consequence rather than a body lost from a build that
                // otherwise succeeded.
                // Unreachable from a program. A checker that answers `None` has pushed
                // the diagnostic that made it stop; the one shape that reached this —
                // an annotation naming a type whose declaration has no layout,
                // `let w: Option<Wrap<&dyn E>> = None` — resolved to `None` with
                // nothing said, and resolution refuses that written type now. The guard
                // stays so a silent `None` from a future path cannot read as a body
                // that was merely dropped.
                if diagnosed_before == 0 && s.diags.errors() == 0 {
                    s.diags.error(
                        Code::NOT_BUILT,
                        Span::DUMMY,
                        format!(
                            "the body of def {} (`{}`) was dropped with no diagnostic: the checker returned nothing and said nothing",
                            job.template,
                            s.store.def_name(job.template).unwrap_or("?"),
                        ),
                    );
                }
                return finish(s, inv, input_path.as_deref());
            };
            drop(ast);
            if position == 0 {
                s.stamps.stamp(Phase::Typeck, &s.store, &s.preludes());
            }
            // The instantiations this body asked for join the work list: the checker
            // created one clone def per (template, arguments) tuple and left its body
            // for this pass, so a call from a call is monomorphised the same way.
            if !queue_instances(s, &mut resolution, &body_of, &mut work) {
                return finish(s, inv, input_path.as_deref());
            }
            let Some(mut mir) = busty_mir::build(&s.store, &resolution, &checked, local_body, &mut s.diags) else {
                return finish(s, inv, input_path.as_deref());
            };
            if position == 0 {
                s.stamps.stamp(Phase::Mir, &s.store, &s.preludes());
            }
            if !busty_mir::borrow_check(&mut mir, &mut s.diags) {
                return finish(s, inv, input_path.as_deref());
            }
            s.resolve_panic_sites(&mut mir);
            if position == 0 {
                s.stamps.stamp(Phase::BorrowCheck, &s.store, &s.preludes());
            }
            // A closure's body is a body of its own: its MIR is built and checked here,
            // before the `--emit` question is asked, so `--emit=metadata` — the mode
            // `cargo check` uses — sees the same structural audit a linked build does.
            let mut closure_bodies: Vec<(busty_store::DefId, busty_mir::MirBody)> = Vec::new();
            let mut closure_queue: std::collections::VecDeque<busty_typeck::CheckedBody> =
                std::mem::take(&mut checked.closures).into();
            while let Some(mut closure) = closure_queue.pop_front() {
                for inner in std::mem::take(&mut closure.closures) {
                    closure_queue.push_back(inner);
                }
                let Some(mut closure_mir) = busty_mir::build(&s.store, &resolution, &closure, closure.body, &mut s.diags) else {
                    return finish(s, inv, input_path.as_deref());
                };
                if !busty_mir::borrow_check(&mut closure_mir, &mut s.diags) {
                    return finish(s, inv, input_path.as_deref());
                }
                s.resolve_panic_sites(&mut closure_mir);
                closure_bodies.push((closure.owner, closure_mir));
            }
                (mir, closure_bodies)
            }
        };
        // Every instantiation this body asked for is a def of its own, and one whose
        // template is an intrinsic is the same primitive under a new name.
        for row in resolution.instances.rows_since(instances_seen) {
            if intrinsics_index.get(row.def).is_some() {
                continue;
            }
            let Some(name) = intrinsics_index.get(row.template).cloned() else {
                continue;
            };
            intrinsics.push((row.def, name.clone()));
            intrinsics_index.push(row.def, name);
        }
        instances_seen = resolution.instances.len();
        // Everything this body calls is a body that has to exist too: a function
        // item is compiled when it is called or when its address is taken, never
        // because it was declared.
        // A closure's body is a body this compilation emits, so what it calls is
        // scheduled exactly as the outer body's callees are. Without this a method
        // only a closure names — `Option::filter(|w| !w.is_empty())` — was
        // referenced and never compiled, and the link failed on the symbol.
        let mut reached: Vec<busty_store::DefId> = busty_mir::callees(&mir);
        for (_, closure_mir) in closure_bodies.iter() {
            reached.extend(busty_mir::callees(closure_mir));
        }
        for callee in reached {
            if scheduled.contains(&callee) {
                continue;
            }
            if !resolution.params(callee).is_empty() {
                continue;
            }
            let Some(body) = body_of.get(&callee).copied() else { continue };
            scheduled.insert(callee);
            work.push_back(Job { instance: callee, template: callee, body: Some(body), args: Vec::new(), chain: Vec::new() });
        }
        // A trait object's table names each of its methods' symbols, so those are
        // bodies this crate emits with no call site to reach them from — the same
        // shape as a floor type's `Drop::drop`, which the seed list carries for the
        // same reason. A floor body waits for a call, so `Box<dyn Error>` over the
        // floor's own `ParseIntError` named `Display::fmt` and never emitted it, and
        // the link failed on the table's own `.rodata` entry.
        for row in busty_mir::vtables(&mir) {
            let Some(table) = s.store.vtables.get(row as usize) else { continue };
            let methods = table.methods.clone();
            for method in methods {
                if scheduled.contains(&method) || !resolution.params(method).is_empty() {
                    continue;
                }
                let Some(body) = body_of.get(&method).copied() else { continue };
                scheduled.insert(method);
                work.push_back(Job { instance: method, template: method, body: Some(body), args: Vec::new(), chain: Vec::new() });
            }
        }
        let item_instances = busty_mono::instantiate(&mir, &mut instances, Span::DUMMY);
        if position == 0 {
            s.stamps.stamp(Phase::Mono, &s.store, &s.preludes());
        }
        position += 1;
        // Per-item churn (a checked body, MIR, IR text and an object per
        // item) fragments glibc's arenas: freed blocks stay resident in
        // bins and RSS climbs toward the sum of every item's transient
        // peak even though live heap is flat. Returning pages every few
        // thousand items keeps RSS tracking live heap instead. Cost is a
        // trim walk per few thousand items — noise against an item's
        // check+codegen.
        //
        // The cadence is for the big rungs and does nothing for the small ones:
        // at `portable:2k` (154 items) it never fires, and firing it every 256, 64
        // or 16 items there reads +40, +40 and +88 kB against the shipped row
        // while `portable:20k` gains 52, 180 and 208 kB (measured, BUST-434). So
        // this call is not what holds the peak below a few thousand items — the
        // arena is sized by the parse phase's own peak (1,931 kB on `2k`, against
        // 432 kB live when parse ends), and `malloc_trim` cannot return free space
        // in the interior of an arena, only its tail.
        if position % 4096 == 0 {
            crate::trim_heap();
            // A body parsed through the `syn` fallback leaves its text in
            // `proc_macro2`'s thread-local map, 262 B that never comes back. The
            // parse rebased every span it produced onto this crate's own `Span`
            // before it returned, so the last window's entries are readable by
            // nobody and the map is bounded by the window rather than by the crate.
            busty_syntax::release_parsed_spans();
        }
        if !wants_objects {
            drop(mir);
            continue;
        }
        // The one symbol outside this crate is the entry point. Everything else is
        // emitted `internal` under a name derived from its def id, never from its
        // Rust name: `fn puts()` redefined libc's, `fn café()` is not an LLVM
        // identifier, and a Rust identifier's meaning is not a linker's business.
        // An instantiation is a def of its own, so its symbol is its own too.
        let prefix = symbol_prefix(inv);
        // These two crate-wide tables used to be rebuilt from scratch for
        // every item — `builtin_adts` walks every instantiation and `drops`
        // walks every layout — which is quadratic in the crate size and is where
        // `tier:100k` spent its codegen wall time. They only grow as the item pass
        // creates new instantiations, so they are folded in incrementally:
        // `builtin` gains the rows this body created (the same `rows_since` fold
        // `intrinsics` already uses), and `drops` gains the layouts registered
        // since the last item. The tables themselves are read-only inputs to
        // codegen, so hoisting them changes no answer. An instantiation's
        // arguments need no fold at all: codegen reads the resolver's own
        // instance table, which the pass appends to.
        for row in resolution.instances.rows_since(codegen_instances_seen) {
            if let Some(kind) = builtin_kind_of_template(&resolution, row.template) {
                let row_builtin = busty_store::BuiltinAdt { def: row.def, kind, args: row.args.to_vec() };
                builtin_index.push(row.def, row_builtin);
            }
        }
        codegen_instances_seen = resolution.instances.len();
        // A generic impl's body is one per instantiation, and the type's release is
        // the only thing that reaches it: `drop_body` mints it and leaves its body
        // on `resolution.pending`, so the queue below is what compiles it. Without
        // that call the glue names a symbol nothing defines and the link fails —
        // which is why the fold is followed by one, here, rather than left to the
        // next body's own queueing (a program with one body would never reach it).
        let folded_upto = resolution.layouts.len();
        let layouts_new: Vec<busty_store::DefId> =
            resolution.layouts.iter().skip(drops_seen).map(|(def, _)| *def).collect();
        for def in layouts_new {
            match resolution.drop_body(&mut s.store, def) {
                Some(method) => drops_index.push(def, method),
                // A type whose impl is generic and whose arguments are settled must
                // get a body: glue that released only the fields would run no
                // destructor at all and say nothing, which is the one answer a
                // build cannot report later. A layout laid out at a parameter is
                // not that — no value of it exists — so it is left alone.
                None => {
                    let generic = resolution
                        .drop_method(busty_store::Ty::Adt(def))
                        .is_some_and(|method| !resolution.params(method).is_empty());
                    let settled = resolution.instance(def).is_some_and(|row| {
                        !row.args.iter().any(|arg| {
                            matches!(
                                arg,
                                busty_store::Ty::Param(_) | busty_store::Ty::GenVar(_) | busty_store::Ty::IntVar(_) | busty_store::Ty::FloatVar(_) | busty_store::Ty::Assoc(_)
                            )
                        })
                    });
                    if generic && settled {
                        s.diags.error(
                            Code::NOT_BUILT,
                            Span::DUMMY,
                            format!(
                                "the `Drop` body a value of def {def} (`{}`) runs was not instantiated: the impl declares parameters and the instantiation they settle was refused here",
                                s.store.def_name(def).unwrap_or("?")
                            ),
                        );
                    }
                }
            }
        }
        drops_seen = folded_upto;
        if !queue_instances(s, &mut resolution, &body_of, &mut work) {
            return finish(s, inv, input_path.as_deref());
        }
        let mut mir = mir;
        for (_, closure_mir) in closure_bodies.iter_mut() {
            instantiate_mir_calls(closure_mir, &mut s.store, &mut resolution);
        }
        instantiate_mir_calls(&mut mir, &mut s.store, &mut resolution);
        for ty in mir.locals.iter_mut() {
            *ty = settle_closed_app(&mut resolution, &mut s.store, *ty);
        }
        let (builtin, drops) = (&builtin_index, &drops_index);
        let instance_args = &resolution.instances;
        let symbol = match resolution.main == Some(job.instance) {
            true => "main".to_owned(),
            false => match proc_macro_exports.iter().find(|(def, _)| *def == job.instance) {
                Some((_, name)) => (*name).to_owned(),
                None => busty_codegen::item_symbol(&prefix, job.instance),
            },
        };

/// The instantiation a closed application names, as codegen's `Adt`/`Ref`: an
/// `App`/`AppRef` left in a body's locals with every argument settled (a generic
/// answer substituted after the fact) has no layout name codegen can emit.
fn settle_closed_app(res: &mut busty_resolve::Resolution, store: &mut busty_store::Store, ty: busty_store::Ty) -> busty_store::Ty {
    match ty {
        busty_store::Ty::Assoc(id) => match res.settle_projection(store, id) {
            Some(settled) if settled != ty => settle_closed_app(res, store, settled),
            _ => ty,
        },
        busty_store::Ty::App(_) => {
            let Some((def, args)) = res.decompose(ty) else { return ty };
            if args.is_empty() {
                return ty;
            }
            let settled: Vec<_> = args.iter().map(|arg| settle_closed_app(res, store, *arg)).collect();
            if settled.iter().all(|arg| res.is_closed(*arg)) {
                return res.instantiate(store, def, &settled).map(busty_store::Ty::Adt).unwrap_or(ty);
            }
            if settled == args {
                ty
            } else {
                res.app(def, settled)
            }
        }
        busty_store::Ty::AppRef { app, mutable } => {
            let Some((def, args)) = res.decompose(busty_store::Ty::App(app)) else { return ty };
            if args.is_empty() {
                return ty;
            }
            let settled: Vec<_> = args.iter().map(|arg| settle_closed_app(res, store, *arg)).collect();
            if settled.iter().all(|arg| res.is_closed(*arg)) {
                return match res.instantiate(store, def, &settled) {
                    Some(clone) => busty_store::Ty::Ref { def: clone, mutable },
                    None => ty,
                };
            }
            match settled == args {
                true => ty,
                false => match res.app(def, settled) {
                    busty_store::Ty::App(id) => busty_store::Ty::AppRef { app: id, mutable },
                    other => other,
                },
            }
        }
        busty_store::Ty::Adt(_) | busty_store::Ty::Ref { .. } => {
            let (template, args) = match res.decompose(ty) {
                Some(found) => found,
                None => return ty,
            };
            if args.is_empty() {
                return ty;
            }
            let settled: Vec<_> = args.iter().map(|arg| settle_closed_app(res, store, *arg)).collect();
            if settled == args {
                return ty;
            }
            let Some(clone) = res.instantiate(store, template, &settled) else { return ty };
            match ty {
                busty_store::Ty::Adt(_) => busty_store::Ty::Adt(clone),
                busty_store::Ty::Ref { mutable, .. } => busty_store::Ty::Ref { def: clone, mutable },
                other => other,
            }
        }
        other => other,
    }
}

/// The first **projection** this body carries as a local whose instantiation did not
/// settle, worded the way the checker's finaliser words it.
///
/// Narrow on purpose: only `Ty::Assoc` is read, because it is the shape a carried
/// generic body leaves open (`<I as IntoIterator>::IntoIter`) and the only one this
/// stage can name. Every other open type keeps the codegen guard's own message,
/// which is a defect of the monomorphiser rather than a construct.
fn open_projection_in(res: &busty_resolve::Resolution, store: &busty_store::Store, mir: &busty_mir::MirBody) -> Option<String> {
    for ty in &mir.locals {
        let id = match ty {
            busty_store::Ty::Assoc(id) => *id,
            busty_store::Ty::AssocRef { assoc, .. } => *assoc,
            _ => continue,
        };
        let Some(row) = res.projection_row(id) else { continue };
        let name = store.get_str(row.name).unwrap_or_default().to_owned();
        return Some(format!("the associated type `{name}`, which this instantiation does not settle"));
    }
    None
}

        let codegen_item = CodegenItem {
            def: job.instance,
            def_name: s.store.def_name(job.instance).unwrap_or("?"),
            symbol: &symbol,
            mir: &mir,
            instances: &item_instances,
            sigs: &resolution.sigs,
            layouts: &resolution.layouts,
            tuples: &s.store.tuples,
            closures: &s.store.closures,
            pointees: &s.store.pointees,
            fn_ptrs: &s.store.fn_ptrs,
            vtables: &s.store.vtables,
            dyn_args: &s.store.dyn_args,
            globals: &s.store.globals,
            prefix: &prefix,
            intrinsics: &intrinsics_index,
            builtin: &builtin,
            drops: &drops,
            externs: &externs_index,
            c_abi: &c_abi_index,
            instance_args: &instance_args,
            type_names: &type_names,
        };
        let owner = job.instance;
        // A body about to be **emitted** with an open projection is a refusal, not an
        // internal error: the program reaches a shape this build cannot represent, and
        // `BUSTY001` says the compiler broke rather than that it lacks a capability.
        // The sentence is the checker's own for the same projection, so the two stages
        // agree — `#1676` let a body this far and the codegen guard reported it as a
        // defect of this build instead.
        if let Some(what) = open_projection_in(&resolution, &s.store, &mir) {
            s.diags.error(Code::UNSUPPORTED, Span::DUMMY, format!("{what} is not implemented in this build"));
            return finish(s, inv, input_path.as_deref());
        }
        match busty_codegen::codegen_item(s.backend.as_mut(), codegen_item, Span::DUMMY, &mut s.diags) {
            Some(object) => {
                if s.store.defs.get(owner as usize).map(|row| Some(row.file) != s.prelude_file).unwrap_or(true) {
                    s.objects += 1;
                }
                record_object(s, inv, &object_stem, owner, &object);
                items_with_objects.push(owner);
            }
            None => return finish(s, inv, input_path.as_deref()),
        }
        // A closure's body is a body of its own, emitted as its own item: the shim
        // is what a closure value's first word points at, and it is a function like
        // any other. Its signature is concrete by construction — a closure is only
        // created inside a body that was already instantiated — so it needs no
        // monomorphisation of its own.
        for (closure_owner, closure_mir) in closure_bodies.iter() {
            let symbol = busty_codegen::item_symbol(&prefix, *closure_owner);
            let codegen_item = CodegenItem {
                def: *closure_owner,
                def_name: s.store.def_name(*closure_owner).unwrap_or("?"),
                symbol: &symbol,
                mir: &closure_mir,
                instances: &[],
                sigs: &resolution.sigs,
                layouts: &resolution.layouts,
                tuples: &s.store.tuples,
                closures: &s.store.closures,
                pointees: &s.store.pointees,
                fn_ptrs: &s.store.fn_ptrs,
                vtables: &s.store.vtables,
                dyn_args: &s.store.dyn_args,
                globals: &s.store.globals,
                prefix: &prefix,
                intrinsics: &intrinsics_index,
                builtin: &builtin,
                drops: &drops,
                externs: &externs_index,
                c_abi: &c_abi_index,
                instance_args: &instance_args,
                type_names: &type_names,
            };
            match busty_codegen::codegen_item(s.backend.as_mut(), codegen_item, Span::DUMMY, &mut s.diags) {
                Some(object) => {
                    if s.store.defs.get(*closure_owner as usize).map(|row| Some(row.file) != s.prelude_file).unwrap_or(true) {
                        s.objects += 1;
                    }
                    record_object(s, inv, &object_stem, *closure_owner, &object);
                    items_with_objects.push(*closure_owner);
                }
                None => return finish(s, inv, input_path.as_deref()),
            }
        }
        if position == 1 {
            s.stamps.stamp(Phase::Codegen, &s.store, &s.preludes());
        }
        // The item's body is dropped here, not at the end of the crate.
        drop(mir);
    }
    // A generic item's body, carried for the dependents that will instantiate it.
    // Here, and not at the metadata step, because this is the last point where the
    // bodies, the source text and the expansion are all still alive: the item pass
    // frees them before the archive's peak. What it keeps is the encoded file, a
    // few hundred bytes per item.
    // The bodies the walk below lowers are the *carried* items' own, and a closure
    // inside one of them lands in the store as a body this crate never emits — it
    // has no object because the item it belongs to is a template whose object the
    // dependent emits. `bodies_without_objects` is told where the crate's own
    // bodies end so it does not read those as a body that silently skipped codegen.
    let crate_bodies = s.store.counts().bodies;
    if !s.diags.has_errors() {
        seed_published_traits(&s.store, &mut resolution);
        let carried = carry_generic_bodies(
            s,
            &mut resolution,
            &body_of,
            &mut body_cache,
            inv.lints,
            &refused_consts,
            crate_bodies,
            &symbol_prefix(inv),
        );
        s.carried = carried;
    }
    // The item pass is the last reader of the crate's source text (deferred
    // bodies re-read their slices inside it). Freeing every crate file's text
    // here — names stay, for any later diagnostic location — returns about
    // 2.7 MB at `tier:100k` before the archive pass, which is where the peak
    // is: the symbol harvest and the streaming copy run with the whole
    // resolver and store still resident.
    if !s.diags.has_errors() {
        for file in s.crate_files.clone() {
            s.sources.drop_text(file);
        }
    }
    // The pass tables and body slots have no reader below this line
    // (metadata reads modules/signatures/ADTs; the archive reads object
    // paths): free them before the archive peak instead of holding the
    // instantiation cache through it.
    s.bodies.clear();
    s.bodies.shrink_to_fit();
    resolution.drop_pass_tables();
    s.store.drop_intern_indexes();
    intrinsics.clear();
    intrinsics.shrink_to_fit();
    intrinsics_index.clear();
    builtin_index.clear();
    drops_index.clear();
    externs_index.clear();
    c_abi_index.clear();
    // The item pass freed every body's tree as it went; returning those
    // pages now keeps the archive's transient buffers (symbol harvest,
    // index strings) from stacking on top of parse-era retention.
    crate::trim_heap();
    let preludes = s.preludes();
    if wants_objects && bodies_without_objects(&s.store, &resolution, &items_with_objects, &preludes, &scheduled, &abandoned_bodies, crate_bodies) {
        // Unreachable while every body is codegen'd; kept as a check so a body
        // that silently skipped codegen cannot pass as a finished crate.
        s.diags.error(Code::NOT_BUILT, Span::DUMMY, "a body was lowered and never emitted");
        return finish(s, inv, input_path.as_deref());
    }
    if !s.diags.has_errors() {
        // `--emit=obj -o <path>`: the crate's objects become the one file the
        // caller named. The merge runs here because the pass is the only place
        // that knows how many objects a crate has — an instantiation is one the
        // pass creates as it goes.
        if let Err(message) = one_object_at(s, inv) {
            s.diags.error(Code::UNSUPPORTED, Span::DUMMY, message);
        }
    }

    if s.diags.has_errors() {
        return finish(s, inv, input_path.as_deref());
    }
    if s.stop_at(StopBoundary::Items) {
        return finish(s, inv, input_path.as_deref());
    }

    // 8. Artifacts: metadata, dep-info, and the link.
    if inv.emit.metadata {
        let preludes = s.preludes();
        let index = metadata_image(
            inv,
            &mut s.store,
            &mut resolution,
            &preludes,
            &*s.expansion,
            &s.carried,
            &s.carried_private_types,
            &s.carried_private_fns,
            &s.carried_private_methods,
            &mut s.diags,
        );
        let bytes = busty_meta::write_meta(&index);
        resolution.drop_metadata_tables();
        // `lib{stem}.rmeta`, for a binary as much as for a library — that is the
        // name rustc actually writes, and `--print=file-names` does not print it for
        // a bin, so deriving it from that list landed the metadata on the binary's
        // own name. (The review caught this: two bins checked with rustc leave
        // `liba-<hash>.rmeta`; ours left `a-<hash>`.)
        let name = format!("lib{}{}.rmeta", inv.crate_name, inv.codegen.extra_filename);
        // `-o` names the *primary* artifact, and rustc puts everything else beside
        // it rather than in `--out-dir`. Honouring `-o` here and then linking over
        // the same path lost the rmeta with exit 0 — the one failure this block
        // exists to prevent.
        let path = match (inv.emit.link, &inv.output) {
            (true, Some(output)) => output.parent().unwrap_or(Path::new(".")).join(&name),
            (true, None) => Path::new(&inv.out_dir).join(&name),
            (false, _) => crate::cli::output_path(inv, &name),
        };
        if let Err(e) = std::fs::write(&path, bytes) {
            s.diags.error(Code::UNSUPPORTED, Span::DUMMY, format!("could not write {}: {e}", path.display()));
            return finish(s, inv, input_path.as_deref());
        }
        // The generic bodies that cross, beside the image and in a file of their
        // own: an image is read by every dependent that links the crate, and a body
        // only by one that instantiates it. A crate with no generic surface writes
        // none, so a dependent's read finds nothing and calls the withheld refusal
        // it had before bodies crossed at all.
        if !s.carried.is_empty() {
            let side = path.with_extension("bmeta");
            if let Err(e) = std::fs::write(&side, busty_meta::write_bodies(&s.carried)) {
                s.diags.error(Code::UNSUPPORTED, Span::DUMMY, format!("could not write {}: {e}", side.display()));
                return finish(s, inv, input_path.as_deref());
            }
        }
    }
    if inv.emit.dep_info {
        // Rustc names the dep-info after the artifact stem, `-C extra-filename`
        // included: cargo looks for the file it would have written.
        let stem = format!("{}{}", inv.crate_name, inv.codegen.extra_filename);
        // rustc puts the dep-info at the `-o` path's own stem (`-o sub/y` writes
        // `sub/y.d` naming `sub/y`) rather than in `--out-dir` naming a file that
        // is not there, and the target line names the artifact that exists.
        let output = match (&inv.output, inv.emit.link) {
            (Some(output), true) => Some(output.clone()),
            _ => None,
        };
        let dep = format!(
            "{}: {}\n",
            output.as_ref().unwrap_or(&out_path(inv, &stem)).display(),
            inv.input.as_ref().map(|p| p.display().to_string()).unwrap_or_default()
        );
        let path = match &output {
            Some(output) => output.with_extension("d"),
            None => Path::new(&inv.out_dir).join(format!("{stem}.d")),
        };
        if let Err(e) = std::fs::write(&path, dep) {
            s.diags.error(Code::UNSUPPORTED, Span::DUMMY, format!("could not write {}: {e}", path.display()));
            return finish(s, inv, input_path.as_deref());
        }
    }
    if inv.emit.link {
        s.trace.push(Phase::Link);
        if s.written.is_empty() && s.pack.as_ref().map_or(true, |p| p.member_count() == 0) {
            // A crate whose items are all macros emits no object, and rustc archives
            // an `.rlib` for it anyway: cargo passes a dependent that archive by
            // `--extern`, so a missing one is a file nothing can link. An `ar`
            // archive with no members is still an archive, and rustc writes exactly
            // that, so this writes it too rather than skipping the phase.
            match inv.crate_types.contains(&CrateType::Bin) {
                // A binary that got here has already been refused for having no
                // `main`: there is nothing to link and nothing to write.
                true => return finish(s, inv, input_path.as_deref()),
                false => {}
            }
            let stem = format!("{}{}", inv.crate_name, inv.codegen.extra_filename);
            let out = inv.output.clone().unwrap_or_else(|| Path::new(&inv.out_dir).join(format!("lib{stem}.rlib")));
            if let Err(message) = s.linker.archive(&object_views(&s.written), &out) {
                s.diags.error(Code::UNSUPPORTED, Span::DUMMY, format!("linking failed: {message}"));
                return finish(s, inv, input_path.as_deref());
            }
            s.stamps.stamp(Phase::Link, &s.store, &s.preludes());
            return finish(s, inv, input_path.as_deref());
        }
        let stem = format!("{}{}", inv.crate_name, inv.codegen.extra_filename);
        // What each crate type writes. A binary is linked to an executable; a
        // `dylib`, a `cdylib` and a `proc-macro` crate are each linked to a *shared
        // object*, which is what a loader can `dlopen`; a plain library, an `rlib`
        // and a `staticlib` are archives of the objects, which is what a link line
        // reads. The name is the one `--print file-names` promised cargo — cargo
        // builds the artifact name from that probe and looks for exactly it, so a
        // `cdylib` written under `lib{stem}.rlib` is a file nothing reads and an
        // archive under `lib{stem}.so` is a file nothing can load.
        let artifact = Artifact::of(inv);
        let out = inv.output.clone().unwrap_or_else(|| artifact.path(&inv.out_dir, &stem));
        let result = match artifact {
            Artifact::Binary => {
                // Every binary is linked against the map table's runtime, compiled
                // by the same `cc` the link itself uses: there is no sysroot here to
                // have shipped it. It cannot follow the *program's* own use of a
                // map, because a dependency that uses one archives objects that
                // call it — `libtally.rlib` holding `busty_map_insert` was an
                // undefined reference at the final link, and a link step cannot read
                // an archive's symbol table to look for it.
                let mut objects = object_views(&s.written);
                let mut keeping = Vec::new();
                for stem in ["hashmap_runtime", "std_runtime"] {
                    match runtime_object(stem) {
                        Ok(runtime) => {
                            objects.push(runtime.object);
                            keeping.push(runtime.scratch);
                        }
                        Err(message) => {
                            s.diags.error(Code::UNSUPPORTED, Span::DUMMY, message);
                            return finish(s, inv, input_path.as_deref());
                        }
                    }
                }
                let linked = s.linker.link(&objects, &out, inv);
                // A runtime the cache could not keep lived in this link's scratch:
                // the linker has read it, so the guard may take the directory back.
                drop(keeping);
                linked
            }
            Artifact::Shared => {
                // A shared object carries the same C runtimes a binary does: a
                // proc-macro dylib expands code that calls them (`syn` reaches
                // `busty_str_test` through `str::starts_with`), and the loader
                // resolves every undefined symbol before running an expansion.
                let mut objects = object_views(&s.written);
                let mut keeping = Vec::new();
                for stem in ["hashmap_runtime", "std_runtime"] {
                    match runtime_object(stem) {
                        Ok(runtime) => {
                            objects.push(runtime.object);
                            keeping.push(runtime.scratch);
                        }
                        Err(message) => {
                            s.diags.error(Code::UNSUPPORTED, Span::DUMMY, message);
                            return finish(s, inv, input_path.as_deref());
                        }
                    }
                }
                let linked = s.linker.link_shared(&objects, &out, inv);
                drop(keeping);
                linked
            }
            Artifact::Archive | Artifact::StaticArchive => match s.pack.take() {
                Some(pack) => s.linker.archive_packed(pack, &out),
                None => s.linker.archive(&object_views(&s.written), &out),
            },
        };
        if let Err(message) = result {
            s.diags.error(Code::UNSUPPORTED, Span::DUMMY, format!("linking failed: {message}"));
            return finish(s, inv, input_path.as_deref());
        }
        s.stamps.stamp(Phase::Link, &s.store, &s.preludes());
        if s.stop_at(StopBoundary::Link) {
            return finish(s, inv, input_path.as_deref());
        }
    }

    finish(s, inv, input_path.as_deref())
}

/// The objects the two C runtimes compile to, built by this crate's build script
/// (`build.rs`) and carried inside the compiler.
///
/// They were built at every binary link, then once per host behind a `$TMPDIR`
/// cache (#287); both paid a `cc -c` over 1,348 + 492 lines of C at the point the
/// link needed the object, and on a host with no cache yet the `cc1` doing it
/// (37 MB) was the largest single process in the link's whole tree. Nothing in
/// the object varies with the program being linked — the source is a literal in
/// this crate and the flags are fixed — so it is built when the compiler is, and
/// a link only writes it where the linker can read it.
const MAP_RUNTIME_OBJECT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/hashmap_runtime.o.packed"));

/// The std runtime's object: float formatting, `str::replace`, the `catch_unwind`
/// checkpoint and the `BTreeMap` table.
const STD_RUNTIME_OBJECT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/std_runtime.o.packed"));

/// The object one of the shipped C runtimes contributes to a link.
///
/// The compiler carries the bytes and the linker takes a path, so this writes the
/// object into a private scratch directory and hands back the guard that removes
/// it once the link has read it. The write is 33 kB in total and the directory is
/// per build, not per process: this compiler is called once per crate by cargo but
/// many times over by its own tests, which link in parallel threads of one process.
fn runtime_object(stem: &str) -> Result<Runtime, String> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let packed = match stem {
        "std_runtime" => STD_RUNTIME_OBJECT,
        _ => MAP_RUNTIME_OBJECT,
    };
    let bytes = crate::embedded::unpack_bytes(packed);
    let nth = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    // Created exclusively: an existing path is an error rather than a directory
    // this build writes into and then deletes.
    let dir = std::env::temp_dir().join(format!("busty-rt-{}-{nth}", std::process::id()));
    std::fs::create_dir(&dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    // Armed only once the directory is this build's: a `create_dir` that refused
    // because the path exists must not hand the guard a path to delete.
    let scratch = Scratch { dir };
    let object = scratch.dir.join(format!("{stem}.o"));
    std::fs::write(&object, &bytes).map_err(|e| format!("could not write {}: {e}", object.display()))?;
    Ok(Runtime { object: at(&object), scratch })
}

/// The object one runtime contributes to a link, and the scratch directory it was
/// written into. The link reads the path, so the guard has to outlive this value.
struct Runtime {
    object: Object,
    scratch: Scratch,
}

/// An object the linker will read from a path.
fn at(path: &Path) -> Object {
    Object { name: path.display().to_string(), bytes: Vec::new() }
}

/// A directory this build created and must take back, on success, on a failed
/// compile inside it, and on a rename that failed after it.
struct Scratch {
    dir: PathBuf,
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn out_path(inv: &Invocation, stem: &str) -> PathBuf {
    Path::new(&inv.out_dir).join(stem)
}

/// The `.rmeta` that belongs to an `--extern` path: the file beside the artifact
/// with the metadata's own extension. Cargo hands a dependency over as its
/// `.rlib` and never as the `.rmeta`, so the sibling is what a reader looks for.
fn meta_path(artifact: &Path) -> PathBuf {
    match artifact.extension().and_then(|extension| extension.to_str()) {
        Some("rmeta") => artifact.to_path_buf(),
        _ => artifact.with_extension("rmeta"),
    }
}

/// The side body file that belongs to an `--extern` path: the same stem as the
/// image, with this build's own extension. It is a file of its own on purpose —
/// an image is read by every dependent, a generic body only by one that
/// instantiates it — so a crate whose generic code nobody calls costs nothing.
fn body_path(artifact: &Path) -> PathBuf {
    match artifact.extension().and_then(|extension| extension.to_str()) {
        Some("rmeta" | "rlib" | "a" | "so") => artifact.with_extension("bmeta"),
        _ => artifact.with_extension("bmeta"),
    }
}

/// The name an archive is recorded under, and linked by. Cargo hands a *library*
/// dependent its dependency's `.rmeta` rather than the `.rlib` (a lib unit links
/// nothing), and a `.rmeta` is not a link input: the archive beside it is.
fn link_name(artifact: &Path) -> Option<String> {
    let archive = match artifact.extension().and_then(|extension| extension.to_str()) {
        Some("rlib" | "a" | "so") => artifact.to_path_buf(),
        Some("rmeta") => artifact.with_extension("rlib"),
        _ => return None,
    };
    archive.file_name().and_then(|name| name.to_str()).map(str::to_owned)
}

/// Whether a dependency image names a type whose surface must be spliced.
fn externs_body_mention(externs: &busty_resolve::Externs, needle: &str) -> bool {
    externs.body_files.values().any(|file| {
        let Ok(bytes) = std::fs::read(file) else { return false };
        let Ok(bodies) = busty_meta::read_bodies(&bytes) else { return false };
        busty_resolve::carried_body_paths(&bodies).iter().any(|path| path == needle)
    })
}

fn externs_mention(externs: &busty_resolve::Externs, needle: &str) -> bool {
    externs.crates.iter().chain(externs.dependencies.iter()).any(|(_, index)| {
        index.structs.iter().any(|item| item.path == needle)
            || index.traits.iter().any(|item| item.path == needle)
            || index.aliases.iter().any(|item| item.path == needle)
    })
}

/// Read every non-proc-macro `--extern`'s metadata into the table registration
/// resolves against. `None` is a refused build: a dependency whose image this
/// compiler cannot read is named, not skipped, because skipping it would compile
/// the crate against a surface its own `use` says exists.
fn read_externs(inv: &Invocation, diags: &mut Diags) -> Option<busty_resolve::Externs> {
    let mut crates = Vec::new();
    let mut body_files: std::collections::HashMap<String, std::path::PathBuf> = std::collections::HashMap::new();
    let mut ok = true;
    for extern_crate in &inv.externs {
        if extern_crate.is_proc_macro() {
            continue;
        }
        let path = meta_path(&extern_crate.path);
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) => {
                diags.error(
                    Code::UNSUPPORTED,
                    Span::DUMMY,
                    format!(
                        "`--extern {}({})` has no metadata image beside it: {} could not be read ({e})",
                        extern_crate.name,
                        extern_crate.path.display(),
                        path.display()
                    ),
                );
                ok = false;
                continue;
            }
        };
        match busty_meta::read_meta(&bytes) {
            Ok(index) => {
                // Where the dependency's side body file is, if it wrote one. **Not
                // read**: a generic item's body is read the first time an
                // instantiation needs it, so a dependency whose generic items nobody
                // calls costs one `exists` and no page of its body file.
                let side = body_path(&extern_crate.path);
                if side.is_file() {
                    body_files.insert(index.name.clone(), side);
                }
                crates.push((extern_crate.name.clone(), index))
            }
            Err(busty_meta::MetaError::NotBuilt) => {
                diags.error(
                    Code::UNSUPPORTED,
                    Span::DUMMY,
                    format!(
                        "`--extern {}({})` is rustc's metadata format, and this build reads only images it wrote itself (`{}`)",
                        extern_crate.name,
                        extern_crate.path.display(),
                        path.display()
                    ),
                );
                ok = false;
            }
            Err(busty_meta::MetaError::Version { found }) => {
                diags.error(
                    Code::UNSUPPORTED,
                    Span::DUMMY,
                    format!(
                        "the metadata of `{}` is an image from another build of this compiler (`{found}`, this build writes `{}`): rebuild the dependency",
                        extern_crate.name,
                        busty_meta::MAGIC
                    ),
                );
                ok = false;
            }
            Err(error) => {
                diags.error(
                    Code::UNSUPPORTED,
                    Span::DUMMY,
                    format!(
                        "the metadata of `{}` cannot be read this build: {} ({:?})",
                        extern_crate.name,
                        path.display(),
                        error
                    ),
                );
                ok = false;
            }
        }
    }
    if !ok {
        return None;
    }
    // A proc-macro crate carries no metadata image, but it is still in the extern
    // prelude: `use clap_derive::{self, Parser};` names its root and the macros its
    // dylib declares.
    let proc_macro_crates = match crate::macros::declarations(inv, diags) {
        Some(declared) => declared,
        None => return None,
    };
    // The crates the direct dependencies were linked against: cargo hands a
    // dependent only its *direct* dependencies as `--extern`, while an image's
    // record may name a type of any image its crate linked. Each archive is found
    // the way the link line finds it — by the base name the image recorded, in the
    // `-L` search paths and beside the archive that named it — and read as a hidden
    // dependency image. An image that resolves nowhere is left out: a dependent
    // that names its path is then told the crate is not one this build was handed,
    // rather than handed a name that resolves to nothing.
    let mut dependencies: Vec<(String, busty_meta::MetaIndex)> = Vec::new();
    let mut pending: Vec<String> = crates.iter().flat_map(|(_, index)| index.deps.clone()).collect();
    let mut seen_bases: std::collections::HashSet<String> = std::collections::HashSet::new();
    while let Some(base) = pending.pop() {
        if !seen_bases.insert(base.clone()) {
            continue;
        }
        let candidates = inv
            .codegen
            .link_search
            .iter()
            .map(|dir| std::path::Path::new(dir).join(&base))
            .chain(inv.externs.iter().filter_map(|extern_crate| extern_crate.path.parent().map(|dir| dir.join(&base))));
        let Some(archive) = candidates.into_iter().find(|candidate| candidate.is_file()) else { continue };
        let Ok(bytes) = std::fs::read(meta_path(&archive)) else { continue };
        let Ok(index) = busty_meta::read_meta(&bytes) else { continue };
        pending.extend(index.deps.iter().cloned());
        if crates.iter().any(|(_, direct)| direct.name == index.name)
            || dependencies.iter().any(|(_, seen)| seen.name == index.name)
        {
            continue;
        }
        let side = body_path(&archive);
        if side.is_file() {
            body_files.insert(index.name.clone(), side);
        }
        let name = index.name.clone();
        dependencies.push((name, index));
    }
    ok.then_some(busty_resolve::Externs { crates, dependencies, body_files, proc_macro_crates })
}

/// The shape that keeps a public item out of the image: a generic item's
/// signature names its own type parameters, which the image has no spelling for,
/// while any other refusal is a type only the crate that wrote it can name.
fn withheld_shape(res: &busty_resolve::Resolution, def: DefId) -> busty_meta::MetaShape {
    match res.params(def).is_empty() {
        true => busty_meta::MetaShape::Unspellable,
        false => busty_meta::MetaShape::Generic,
    }
}

/// Record that a method of a carried trait `impl` stayed out of the image, under
/// the path a dependent names it by.
///
/// An inherent method that cannot be written owes the same record, and a trait
/// method owed it too: without one, `TokenStream::extend(…)` written as a path was
/// `E0599 no function or associated item named`, which claims the name does not
/// exist about one the crate's `impl` declares. One record per name, because six
/// `impl Extend<…> for TokenStream` blocks drop one `extend` between them.
fn withhold_trait_method(
    index: &mut busty_meta::MetaIndex,
    diags: &mut Diags,
    method: &busty_resolve::Method,
    self_name: &str,
    res: &busty_resolve::Resolution,
) {
    let path = format!("{self_name}::{}", method.name);
    // Either list makes the row generic: a method's own parameters are carried now,
    // so what is recorded here is the `impl`'s — and asking only the method would
    // call `impl<T> Foo for Bar<T> { fn id(&self) }` unspellable, which is a
    // sentence about the wrong layer.
    let shape = match res.params(method.def).is_empty() && res.params(method.impl_def).is_empty() {
        true => busty_meta::MetaShape::Unspellable,
        false => busty_meta::MetaShape::Generic,
    };
    if index.opaque.iter().any(|item| item.path == path) {
        return;
    }
    diags.push(busty_diag::Diagnostic::warning(
        None,
        Span::DUMMY,
        format!(
            "the public method `{path}` is not in this crate's metadata image: {}, so a dependent cannot call it",
            match shape {
                busty_meta::MetaShape::Generic => {
                    "its signature names a type parameter, and this image carries no generics for the `impl` it hangs from"
                }
                _ => "its signature names a type this image cannot spell",
            }
        ),
    ));
    index.opaque.push(busty_meta::MetaOpaque { path, shape });
}

/// Record that a **generic** method stayed out of the image, under the path a
/// dependent names it by, with the side file's own reason when it wrote one.
///
/// A generic method whose body could not be carried is the shape this exists for:
/// publishing its row would let a dependent write the call and be refused at the
/// instantiation, which names the item and not the statement that stopped it. The
/// row is withheld instead, and the reason — `an rvalue of shape binary`, `a body
/// with a run-time panic site` — travels to the dependent's own sentence.
fn withhold_generic_method(
    index: &mut busty_meta::MetaIndex,
    carried: &busty_meta::BodyFile,
    path: &str,
    key: &str,
    diags: &mut Diags,
) {
    // The row is *named* by the path a dependent writes and a sentence quotes; the
    // reason is read from the **key**, because six `fn extend` share one path and a
    // lookup by path would quote whichever impl was walked first.
    let why = carried.withheld(key).map(|item| item.why.clone());
    if !index.opaque.iter().any(|item| item.path == path) {
        diags.push(busty_diag::Diagnostic::warning(
            None,
            Span::DUMMY,
            match &why {
                Some(why) => format!(
                    "the public method `{path}` is not in this crate's metadata image: it declares type parameters and its side body file carries no body for it ({why}), so a dependent cannot call it"
                ),
                None => format!(
                    "the public method `{path}` is not in this crate's metadata image: it declares type parameters and its side body file carries no body for it, so a dependent cannot call it"
                ),
            },
        ));
        index.opaque.push(busty_meta::MetaOpaque { path: path.to_owned(), shape: busty_meta::MetaShape::Generic });
    }
    if let Some(why) = why {
        if !index.opaque_why.iter().any(|(seen, _)| seen == path) {
            index.opaque_why.push((path.to_owned(), why));
        }
    }
}

/// Whether a def was declared `unsafe fn`, from the bit its own def row carries.
///
/// It is the same bit a call site asks for — `require_unsafe_callee` reads
/// `row.sig & def_sig::UNSAFE` — so a record written from it and a reader that
/// sets it back are the two halves of one question. The registered `FnSig` does
/// not carry it for a function *item*: a signature is unsafe only when it is a
/// function pointer's, which is why the def row is where this is asked.
fn unsafe_def(store: &Store, def: DefId) -> bool {
    store.defs.get(def as usize).is_some_and(|row| row.sig & busty_store::def_sig::UNSAFE != 0)
}

/// Whether a def belongs to the compiler's own shipped surface rather than the
/// crate being compiled: the splice's prelude files, and the rows synthesised with
/// a dummy file.
fn shipped_def(store: &Store, preludes: &[FileId], def: DefId) -> bool {
    store
        .defs
        .get(def as usize)
        .map(|row| preludes.contains(&row.file) || row.file == FileId::DUMMY)
        .unwrap_or(false)
}

/// One public trait's record for the metadata image, from the declaration this
/// crate read. Carries the shape a dependent's `impl` of the trait is judged
/// against — the methods, which of them are provided, the associated types, and
/// whether the declaration was read whole — and not one signature: a call through
/// a foreign trait runs an impl that lives in the crate this image belongs to.
/// The declaration's own methods, as rows: the **signatures** a dependent needs to
/// type a call through a `dyn` of this trait, and the order a trait object's vtable
/// puts them in. The `trait` record carries their names and which are provided; a
/// name is not a signature, and an imported declaration had none — so a dependent
/// could not type a call through its object nor lay its table out. A provided
/// method also carries its body's symbol so a concrete impl that leaves it out runs
/// the declaration's body across the crate boundary.
///
/// `impl_ix` is `-` (no impl) and the self type is written `Self`, which is what
/// tells the reader this row is the declaration's.
#[inline(never)]
fn publish_declared_trait_methods(
    index: &mut busty_meta::MetaIndex,
    res: &busty_resolve::Resolution,
    store: &Store,
    prefix: &str,
    declared_path: &str,
    trait_def: DefId,
    published_name: &dyn Fn(DefId) -> Option<String>,
) {
    let Some(declaration) = res.trait_of(trait_def) else { return };
    for method in &declaration.methods {
        let spelled = method
            .params
            .iter()
            .map(|param| declaration_ty(res, store, *param, &published_name, 0))
            .collect::<Option<Vec<_>>>();
        let (Some(params), Some(ret)) = (spelled, declaration_ty(res, store, method.ret, &published_name, 0)) else {
            // A signature the image cannot spell is one this row does not carry:
            // the dependent keeps the refusal it had, and the `trait` record still
            // names the method.
            continue;
        };
        // The declaration's own type parameters, the same way an impl's row spells
        // them: a method generic over its own parameters is one a dependent checks
        // arity against.
        let type_params: Vec<Option<busty_meta::MetaTy>> = method
            .own_params
            .iter()
            .map(|param| param.default.and_then(|ty| ty_to_meta(ty, &published_name, store)))
            .collect();
        index.trait_methods.push(busty_meta::MetaTraitMethod {
            impl_ix: None,
            trait_path: declared_path.to_owned(),
            self_ty: "Self".to_owned(),
            name: method.name.clone(),
            symbol: method
                .default
                .map(|def| busty_codegen::item_symbol(prefix, def))
                .unwrap_or_else(|| "-".to_owned()),
            receiver: match method.receiver {
                Some(busty_syntax::ReceiverKind::Value) => busty_meta::MetaReceiver::Value,
                Some(busty_syntax::ReceiverKind::Ref) => busty_meta::MetaReceiver::Ref,
                Some(busty_syntax::ReceiverKind::MutRef) => busty_meta::MetaReceiver::MutRef,
                None => busty_meta::MetaReceiver::None,
            },
            type_params,
            params,
            ret,
            // A provided method's body is the declaration's; an `unsafe fn`
            // declaration's is unsafe. The flag is the record's, not the body's, so
            // it is read off the declaration either way.
            unsafety: false,
            sized_self: method.sized_self,
        });
    }
}

fn meta_trait(
    path: String,
    def: DefId,
    declaration: Option<&busty_resolve::TraitDef>,
    res: &busty_resolve::Resolution,
    adt_name: &impl Fn(DefId) -> Option<String>,
    bound_path: &impl Fn(DefId) -> Option<String>,
    store: &Store,
) -> busty_meta::MetaTrait {
    let Some(declaration) = declaration else {
        return busty_meta::MetaTrait {
            path,
            params: Vec::new(),
            methods: Vec::new(),
            provided: Vec::new(),
            assoc_types: Vec::new(),
            assoc_bounds: Vec::new(),
            supertraits: Vec::new(),
            markers: Vec::new(),
            whole: false,
            unsafety: false,
            assoc_consts: Vec::new(),
            private_supertraits: Vec::new(),
        };
    };
    busty_meta::MetaTrait {
        path,
        // `Self` holds position 0 of a trait's parameter list, so the written
        // parameters are the rest, in order. A default the image cannot spell is
        // written as none: a use that omits that argument is then `E0107` rather
        // than a substitution of a type the image invented.
        params: res
            .params(def)
            .iter()
            .skip(1)
            .map(|param| busty_meta::MetaParam {
                default: param.default.and_then(|ty| ty_to_meta(ty, adt_name, store)),
                is_const: param.is_const,
            })
            .collect(),
        methods: declaration.methods.iter().map(|method| method.name.clone()).collect(),
        provided: declaration
            .methods
            .iter()
            .filter(|method| method.default.is_some())
            .map(|method| method.name.clone())
            .collect(),
        assoc_types: declaration.assoc_types.iter().map(|assoc| assoc.name.clone()).collect(),
        assoc_bounds: declaration
            .assoc_types
            .iter()
            .map(|assoc| {
                assoc
                    .bounds
                    .iter()
                    .filter_map(|bound| {
                        let path = bound_path(bound.def)?;
                        let args = match &bound.args {
                            Some(args) => {
                                args.iter().map(|ty| declaration_ty(res, store, *ty, adt_name, 0)).collect::<Option<Vec<_>>>()
                            }
                            None => None,
                        };
                        let bindings = bound
                            .bindings
                            .iter()
                            .map(|(name, ty)| declaration_ty(res, store, *ty, adt_name, 0).map(|ty| (name.clone(), ty)))
                            .collect::<Option<Vec<_>>>();
                        Some(match (args, bindings) {
                            (Some(args), Some(bindings)) => busty_meta::MetaBound { path, args: Some(args), bindings },
                            _ => busty_meta::MetaBound { path, args: None, bindings: Vec::new() },
                        })
                    })
                    .collect()
            })
            .collect(),
        // The bounds after the colon: what a dependent's `impl` of this trait is
        // now held to, and what a bound `T: ThisTrait` implies. An argument the
        // image cannot spell makes the whole bound an unknown one — the supertrait
        // is stated, and the obligation is not asked on arguments this image
        // invented.
        // The bounds whose path no dependent can name: the sealed idiom,
        // `pub trait Widget: private::Sealed`. The bound itself cannot cross — its
        // path names a module the dependent cannot resolve — but the *fact* that
        // the declaration wrote one does, because nothing outside the crate can
        // ever satisfy it, which is what an `impl` of the trait here is `E0277`
        // for. A writer that dropped it instead accepted the `impl`.
        private_supertraits: declaration
            .supertraits
            .iter()
            .filter(|bound| bound_path(bound.def).is_none())
            .map(|bound| res.trait_name(store, bound.def))
            .collect(),
        // The declaration's associated constants, with the scalar a *provided* one
        // folded to: an `impl` in a dependent owes every required one (`E0046`) and
        // reads a provided one by name. A provided constant whose initialiser is not
        // a scalar this image carries crosses as provided with no value, which a
        // read here refuses by name rather than answering with a number this image
        // invented.
        assoc_consts: declaration
            .consts
            .iter()
            .map(|constant| busty_meta::MetaTraitConst {
                name: constant.name.clone(),
                ty: ty_to_meta(constant.ty, adt_name, store).unwrap_or(busty_meta::MetaTy::Opaque { size: 0, align: 1 }),
                provided: constant.default.is_some(),
                value: constant.default.as_ref().and_then(|default| {
                    match busty_resolve::trait_const_value(store, res, res.module_of(def), default) {
                        Some(busty_resolve::ConstVal::Int(value)) => Some(busty_meta::MetaConstVal::Int(value)),
                        Some(busty_resolve::ConstVal::Bool(value)) => Some(busty_meta::MetaConstVal::Bool(value)),
                        // A float, an aggregate, or a default that names `Self`:
                        // provided with no value, which a dependent is told rather
                        // than handed a number this image invented.
                        _ => None,
                    }
                }),
            })
            .collect(),
        supertraits: declaration
            .supertraits
            .iter()
            .filter_map(|bound| {
                let path = bound_path(bound.def)?;
                let args = match &bound.args {
                    Some(args) => args.iter().map(|ty| declaration_ty(res, store, *ty, adt_name, 0)).collect::<Option<Vec<_>>>(),
                    None => None,
                };
                let bindings = bound
                    .bindings
                    .iter()
                    .map(|(name, ty)| declaration_ty(res, store, *ty, adt_name, 0).map(|ty| (name.clone(), ty)))
                    .collect::<Option<Vec<_>>>();
                Some(match (args, bindings) {
                    (Some(args), Some(bindings)) => busty_meta::MetaBound { path, args: Some(args), bindings },
                    _ => busty_meta::MetaBound { path, args: None, bindings: Vec::new() },
                })
            })
            .collect(),
        markers: declaration.markers.clone(),
        whole: declaration.methods_read,
        // The declaration's `unsafe`: what holds a dependent's `impl` to an
        // `unsafe impl` of a trait the compiler cannot verify, bytemuck's `Pod`
        // being the shape that reaches a real build.
        unsafety: declaration.unsafety,
    }
}

/// The public surface this crate's metadata image carries: its public functions
/// with their signatures and symbols, the public structs and enums those
/// signatures mention, the modules a dependent's path passes through, the public
/// traits by name and method, the `#[macro_export]` names, and the public
/// re-exports under both spellings.
///
/// The symbol is the one codegen will emit (`busty_<stem>_<def>`); a dependent
/// cannot derive it, because the def id is this compilation's. Anything whose
/// type this image cannot spell is left out rather than written wrong, and its
/// name is recorded as withheld with the shape that stopped it, so a dependent
/// that reaches for it is told why instead of "cannot find".
/// The path a program writes for a def the **compiler ships**: `core::any::TypeId`,
/// `core::fmt::Formatter`.
///
/// A shipped type is the floor's, not this crate's, so the image publishes no
/// record for it — but a signature may still name one, and the spelling a
/// dependent can resolve is the path, not a def id. The dependent reads it through
/// its own floor, so the two crates' `TypeId` is one type by construction rather
/// than by agreement about a hash. That is the same rule `Debug::fmt`'s
/// `&mut Formatter<'_>` already took (#688); this answers it for every signature
/// walk, not the trait one alone.
fn shipped_path(res: &busty_resolve::Resolution, store: &Store, def: DefId) -> Option<String> {
    let name = store.defs.get(def as usize).and_then(|row| store.get_str(row.name))?;
    // The path has to be one a *reader* can resolve from its own crate root, which
    // means it has to name a module: a shipped item is declared inside one, and a
    // def this build never placed in a module (`module_of` answers the crate root)
    // has no path a reader could write. Answering `None` here leaves it withheld,
    // which is what the image did for every shipped type before this unit.
    match res.module_name(res.module_of(def)).as_str() {
        "the crate root" => None,
        path => Some(format!("{path}::{name}")),
    }
}

/// One trait impl this image carries: the rows a dependent's calls run and the
/// record an obligation is answered from.
struct SpelledImpl {
    def: DefId,
    trait_def: DefId,
    self_ty: Ty,
    trait_path: String,
    self_name: String,
    /// The index of the `trait-impl` record written for it, absent when the
    /// impl's arguments or bindings name a shape this image cannot spell. The
    /// methods are still carried: they are answerable by trait and self type, and
    /// only the obligation is lost.
    record: Option<usize>,
}

/// Every local ADT a signature's type names, recursing into generic arguments and
/// the container spellings a trait method returns.
fn collect_signature_adts(res: &busty_resolve::Resolution, store: &Store, ty: Ty, out: &mut Vec<DefId>) {
    match ty {
        Ty::Adt(def) => {
            if res.adt(def).is_some() && !out.contains(&def) {
                out.push(def);
            }
            if let Some((_, args)) = res.decompose(ty) {
                for arg in args {
                    collect_signature_adts(res, store, arg, out);
                }
            }
        }
        Ty::Ref { def, .. } | Ty::PrimRef { elem: busty_store::ElemTy::Adt(def), .. } => {
            if res.adt(def).is_some() && !out.contains(&def) {
                out.push(def);
            }
        }
        Ty::Option { elem } | Ty::Vec { elem } | Ty::Slice { elem, .. } | Ty::Array { elem, .. } => {
            collect_signature_adts(res, store, elem.ty(store), out);
        }
        Ty::RawPtr { elem, .. } => collect_signature_adts(res, store, elem.ty(store), out),
        _ => {}
    }
}

fn metadata_image(
    inv: &Invocation,
    store: &mut Store,
    res: &mut busty_resolve::Resolution,
    preludes: &[FileId],
    expansion: &dyn busty_syntax::Expand,
    carried: &busty_meta::BodyFile,
    carried_private: &[(DefId, String)],
    carried_private_fns: &[(DefId, String)],
    carried_private_methods: &[DefId],
    diags: &mut Diags,
) -> busty_meta::MetaIndex {
    let prefix = symbol_prefix(inv);
    // Every module's public path, from its chain of public ancestors.
    let modules = &res.modules.modules;
    let mut module_paths: Vec<Option<Vec<String>>> = vec![None; modules.len()];
    module_paths[0] = Some(Vec::new());
    for (id, module) in modules.iter().enumerate() {
        if id == 0 {
            continue;
        }
        let Some(parent) = module.parent else { continue };
        let mut path = match parent {
            busty_resolve::CRATE_ROOT => Some(Vec::new()),
            other => module_paths.get(other as usize).cloned().flatten(),
        };
        if let Some(path) = path.as_mut() {
            path.push(module.name.clone());
            module_paths[id] = Some(path.clone());
        }
    }
    // A module is public when every `mod` on its chain is: the tree stores that
    // on the parent's `Child`, so an item inside a private module is not part of
    // the surface however it is declared.
    let mut public_module: Vec<bool> = vec![false; modules.len()];
    public_module[0] = true;
    for (id, module) in modules.iter().enumerate() {
        if id == 0 {
            continue;
        }
        let Some(parent) = module.parent else { continue };
        let this_public = modules[parent as usize].children.iter().any(|child| {
            child.module as usize == id && store.get_str(child.name) == Some(module.name.as_str()) && matches!(child.vis, busty_syntax::Vis::Public)
        });
        public_module[id] = public_module[parent as usize] && this_public;
    }
    // A module a public `pub use` re-exports out of a private module is part of
    // the surface at the re-export's path: `serde_core`'s `pub mod __private {
    // pub use crate::private::*; }` names `__private::string`. The declaration's
    // own path is not one a dependent can write, so the re-export's path is the
    // one the image publishes the module — and the items inside it — under.
    for id in 1..modules.len() {
        if public_module[id] {
            continue;
        }
        let spliced = match modules[id].def {
            Some(def) => shipped_def(store, preludes, def),
            None => true,
        };
        if spliced || res.extern_image_of(id as busty_resolve::ModuleId).is_some() {
            continue;
        }
        let alias = (0..modules.len()).filter(|i| public_module[*i]).find_map(|i| {
            let mut path = module_paths[i].clone()?;
            res.public_reexports(store, i as busty_resolve::ModuleId)
                .into_iter()
                .find(|reexport| reexport.module == Some(id as busty_resolve::ModuleId))
                .map(|reexport| {
                    path.push(reexport.name);
                    path
                })
        });
        let Some(alias) = alias else { continue };
        module_paths[id] = Some(alias);
        public_module[id] = true;
    }
    // A public child of a module that became public above is public with it, at
    // the path that module is now published under.
    for id in 1..modules.len() {
        if public_module[id] {
            continue;
        }
        let Some(parent) = modules[id].parent else { continue };
        if parent == busty_resolve::CRATE_ROOT || !public_module[parent as usize] {
            continue;
        }
        let this_public = modules[parent as usize].children.iter().any(|child| {
            child.module as usize == id && store.get_str(child.name) == Some(modules[id].name.as_str()) && matches!(child.vis, busty_syntax::Vis::Public)
        });
        let Some(parent_path) = module_paths[parent as usize].clone() else { continue };
        if !this_public {
            continue;
        }
        let mut path = parent_path;
        path.push(modules[id].name.clone());
        module_paths[id] = Some(path);
        public_module[id] = true;
    }

    // Every public ADT's path, for encoding a signature that names one.
    // The crate's own surface only: the shipped floor is the compiler's (a
    // dependent has its own), and a def from another crate's image is not
    // something this crate re-exports.
    let mut adt_paths: Vec<(DefId, String)> = Vec::new();
    for (id, _) in res.adts.iter() {
        if shipped_def(store, preludes, *id) {
            continue;
        }
        let module = res.module_of(*id);
        let Some(module_path) = module_paths.get(module as usize).cloned().flatten() else { continue };
        let Some(name) = store.defs.get(*id as usize).and_then(|row| store.get_str(row.name)) else { continue };
        let mut path = module_path;
        path.push(name.to_owned());
        adt_paths.push((*id, path.join("::")));
    }
    // A published ADT is representable only if every type it names is itself
    // representable: a `pub struct Pub { helper: Helper }` whose field type is
    // private is left out rather than written with a path the reader cannot
    // resolve (rustc warns `private_interfaces` and builds). Dropping one type
    // can make another unrepresentable, so the set shrinks to a fixpoint.
    let mut candidates: Vec<(DefId, String)> = adt_paths
        .iter()
        .filter(|(def, _)| {
            let module = res.module_of(*def);
            public_module[module as usize]
                && modules[module as usize]
                    .types
                    .iter()
                    .any(|entry| entry.def == *def && matches!(entry.vis, busty_syntax::Vis::Public))
        })
        .cloned()
        .collect();
    // A type a `pub use` publishes is a type this image carries like any other, and
    // when its declaration sits in a private module the re-export path is the only
    // one it has. Collected here, **before** the representability fixpoint below,
    // because the two sets are one closure: a re-exported type may have a public
    // field of a type declared in a public module and the other way round, and a
    // type written earlier in its file may name one written after it
    // (`enum Color { Ansi(AnsiColor) }` with `Color` declared first). A def the
    // declared walk already carries keeps its declared path, and the re-export is
    // an alias of it.
    for (id, module_path) in module_paths.iter().enumerate() {
        let Some(module_path) = module_path else { continue };
        let spliced = match modules[id].def {
            Some(def) => shipped_def(store, preludes, def),
            None => id != 0,
        };
        if !public_module[id] || spliced {
            continue;
        }
        for reexport in res.public_reexports(store, id as busty_resolve::ModuleId) {
            for def in &reexport.defs {
                // A type the compiler ships (`pub use core::any::TypeId`) is the
                // dependent's already, and one another crate declared is not this
                // crate's to publish: both are the `foreign` shape the re-export
                // walk withholds by name.
                if res.adt(*def).is_none() || shipped_def(store, preludes, *def) || candidates.iter().any(|(carried, _)| carried == def) {
                    continue;
                }
                let mut path = module_path.clone();
                path.push(reexport.name.clone());
                candidates.push((*def, path.join("::")));
            }
        }
    }
    // The floor's own types, by the path a program writes them with. A signature or
    // a public field may name one — this crate's `TypeId` is the floor's — and the
    // dependent resolves the path through its own floor, so the row costs no new
    // record kind. Read here, before any row is spelled: naming a def borrows the
    // resolver and the store one way, spelling a row borrows them another.
    // Answered on demand, per def, and never for a table of the whole floor: a crate
    // that publishes nothing — `hello` — names no shipped type and so allocates no
    // string here at all, which is what keeps this spelling off a graded row.
    //
    // A shipped instance — `MaybeUninit<u8>` — is not spelled by its template's
    // path: the path carries no type arguments, so writing one down would say
    // `MaybeUninit` of nothing. The image withholds it, exactly as it did before a
    // shipped path could be written at all, and a private field of one is carried
    // by its layout instead.
    // Only a crate that publishes something can have a signature or a public field
    // that names one of them, and the table costs a string per shipped struct — for
    // a crate that publishes nothing (`hello`) it is pure weight on a graded row.
    // So the scan below is skipped whole when no module entry is public, which is
    // the same set of crates the walk below writes nothing for.
    let publishes = !candidates.is_empty()
        || modules.iter().any(|module| {
            module.values.iter().any(|entry| matches!(entry.vis, busty_syntax::Vis::Public) && !entry.imported)
                || module.types.iter().any(|entry| matches!(entry.vis, busty_syntax::Vis::Public) && !entry.imported)
        });
    let shipped_paths: Vec<(DefId, String)> = if !publishes {
        Vec::new()
    } else {
        res.adts
            .iter()
            // A shipped instance — `MaybeUninit<u8>` — is not spelled by its
            // template's path: the path carries no type arguments, so writing one
            // down would say `MaybeUninit` of nothing. The image withholds it,
            // exactly as it did before a shipped path could be written at all, and a
            // private field of one is carried by its layout instead.
            .filter(|(def, _)| shipped_def(store, preludes, *def) && res.instance(*def).is_none())
            .filter_map(|(def, _)| shipped_path(res, store, *def).map(|path| (*def, path)))
            .collect()
    };
    let shipped_name = |def: DefId| shipped_paths.iter().find(|(id, _)| *id == def).map(|(_, path)| path.clone());
    // Every candidate is kept to begin with: a `#[repr(align(N))]` type used to be
    // dropped here because the image had no field to carry the alignment, and v13
    // carries all three `#[repr]` facts — so the type crosses and its dependent
    // lays it out as its declaring crate did.
    let mut kept: Vec<(DefId, String)> = candidates.clone();
    loop {
        let snapshot = kept.clone();
        let name = |def: DefId| snapshot.iter().find(|(id, _)| *id == def).map(|(_, path)| path.clone()).or_else(|| shipped_name(def));
        let mut keep: Vec<bool> = Vec::with_capacity(kept.len());
        for (def, _) in &kept {
            // A **private** field is representable however its type is spelled: what
            // a dependent needs from it is the layout, not the name (`ryu::Buffer`'s
            // `[MaybeUninit<u8>; 24]`), and `meta_struct_of` writes that instead. A
            // public field is a name a dependent could write, so an unspellable one
            // still takes the whole type out.
            let representable = res.adt(*def).is_some_and(|adt| {
                adt.variants.iter().all(|variant| {
                    variant.fields.iter().all(|field| {
                        stored_ty_to_meta(res, store, field.ty, &name).is_some()
                            || !matches!(field.vis, busty_store::FieldVis::Public)
                    })
                })
            });
            keep.push(representable);
        }
        let before = kept.len();
        let mut next = Vec::with_capacity(before);
        for (index, entry) in std::mem::take(&mut kept).into_iter().enumerate() {
            if keep[index] {
                next.push(entry);
            }
        }
        kept = next;
        if kept.len() == before {
            break;
        }
    }
    let adt_name = |def: DefId| kept.iter().find(|(id, _)| *id == def).map(|(_, path)| path.clone());

    let mut index = busty_meta::MetaIndex {
        name: inv.crate_name.clone(),
        touched_items: 0,
        fns: Vec::new(),
        consts: Vec::new(),
        structs: Vec::new(),
        // The archives this crate was linked against, by base name: a dependent's
        // link line needs them, because cargo only passes the direct dependencies
        // as `--extern` and rustc gets the transitive ones from the image.
        deps: inv
            .externs
            .iter()
            .filter(|extern_crate| !extern_crate.is_proc_macro())
            .filter_map(|extern_crate| link_name(&extern_crate.path))
            .collect(),
        ..busty_meta::MetaIndex::default()
    };
    // A public item the image withholds is said out loud: a dependent that names
    // it gets "cannot find", and the crate's own build should say why before that
    // becomes a puzzle.
    for (def, path) in &candidates {
        if !kept.iter().any(|(kept_def, _)| kept_def == def) {
            // The dependent's own diagnostic names this: a public type the image
            // withholds is one a crate exports, so "cannot find type" would claim
            // the export is not there.
            index.opaque.push(busty_meta::MetaOpaque { path: path.clone(), shape: withheld_shape(res, *def) });
            diags.push(busty_diag::Diagnostic::warning(
                Some(Code::UNSUPPORTED),
                Span::DUMMY,
                format!(
                    "the public type `{path}` is not in this crate's metadata image: a field's type is not a type this image can spell (only local, carried types are), so a dependent cannot name it"
                ),
            ));
        }
    }
    // Only a represented ADT, or a type the compiler ships, may appear in a
    // published signature: a `pub fn` returning a type the image does not carry is
    // left out, and a dependent sees "cannot find".
    //
    // A **private** type the side body file's bodies name is represented too, under
    // the braced path they spell, so a record that *holds* one spells it rather
    // than its layout: a field written `opaque:<size>/<align>` is a field whose
    // type a dependent cannot see, and a body that borrows it then carries a
    // reference to one type and a field of another. Publishing the field under the
    // type's own unnameable path keeps the two the same type on both sides.
    // A private-module type named only by a public trait method's signature —
    // `clap_lex`'s `OsStrExt::split` returns `Split<'s, 'n>` from a private `ext`
    // module — still has to cross so the dependent can call the method and walk
    // the answer. It is carried under the braced path `publishable_path` gives,
    // exactly like a type a carried body dispatches on.
    let mut carried_private = carried_private.to_vec();
    let mut note_signature = |sig: &busty_store::FnSig| {
        let mut named = Vec::new();
        for ty in sig.params.iter().copied().chain(std::iter::once(sig.ret)) {
            collect_signature_adts(res, store, ty, &mut named);
        }
        for def in named {
            if shipped_def(store, preludes, def)
                || kept.iter().any(|(seen, _)| *seen == def)
                || carried_private.iter().any(|(seen, _)| *seen == def)
            {
                continue;
            }
            if let Some(path) = res.publishable_path(store, def).filter(|path| path.contains('{')) {
                carried_private.push((def, path));
            }
        }
    };
    for method in res.methods.iter() {
        note_signature(&method.sig);
    }
    let mut public_fn_defs: Vec<DefId> = Vec::new();
    for (module_id, module) in modules.iter().enumerate() {
        if !public_module[module_id] {
            continue;
        }
        for entry in &module.values {
            if matches!(entry.vis, busty_syntax::Vis::Public)
                && !entry.imported
                && store.defs.get(entry.def as usize).map(|row| row.kind) == Some(busty_store::def_kind::FN)
            {
                public_fn_defs.push(entry.def);
            }
        }
        for reexport in res.public_reexports(store, module_id as busty_resolve::ModuleId) {
            for def in &reexport.defs {
                if store.defs.get(*def as usize).map(|row| row.kind) == Some(busty_store::def_kind::FN) {
                    public_fn_defs.push(*def);
                }
            }
        }
    }
    for def in public_fn_defs {
        if let Some(sig) = res.sig(def) {
            note_signature(sig);
        }
    }
    let private_path = |def: DefId| carried_private.iter().find(|(seen, _)| *seen == def).map(|(_, path)| path.clone());
    let published_name = |def: DefId| adt_name(def).or_else(|| shipped_name(def)).or_else(|| private_path(def));
    // Structs first: a function's signature is encoded against this list.
    for (def, path) in &kept {
        if let Some(mut structure) = meta_struct_of(res, *def, path, &published_name, &*store) {
            // The type's own symbol, which nothing links but a second crate cannot
            // derive: `TypeId::of::<T>()` folds a type's identity from it in both
            // crates, so a `TypeId` made here and one made where the type is
            // declared answer one number.
            structure.symbol = busty_codegen::item_symbol(&prefix, *def);
            index.structs.push(structure);
        }
    }
    // The private types the side body file's bodies dispatch on. They are not a
    // catalogue of the crate's private surface: each one is here because a carried
    // body named it, and the path is the braced one that body spells so the reader
    // resolves the same record the writer meant. Nothing about the type becomes
    // writable in a dependent — braces cannot appear in an identifier — and a
    // dependent that never instantiates such a body never reads the record.
    let mut published_private: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for (def, path) in &carried_private {
        // A generic type's template and its instantiation are two defs that spell
        // one braced path. Two records under one name leave the dependent's method
        // table attached to one def and its call resolving against the other; the
        // first def's record is the one every reader sees.
        if published_private.contains(path.as_str()) {
            continue;
        }
        if let Some(mut structure) = meta_struct_beneath(res, *def, path, &published_name, &*store, true) {
            structure.symbol = busty_codegen::item_symbol(&prefix, *def);
            index.structs.push(structure);
            published_private.insert(path.as_str());
        }
    }
    // The functions and constants a module publishes, by def and path. Collected
    // before either is spelled, because a signature's spelling borrows the
    // resolver mutably and the module tree is a borrow of it.
    //
    // A `pub const` follows the same surface rule as a function: one whose
    // initialiser folds to a scalar is written with its value, so a dependent
    // reads the value where it names the constant — in a `use`, in a path, in a
    // length. One that does not fold (a float, an aggregate, a constant this
    // build cannot evaluate) is said out loud and left out, exactly as a function
    // whose signature cannot be spelled is.
    let mut fn_candidates: Vec<(DefId, String)> = Vec::new();
    let mut const_candidates: Vec<(String, busty_resolve::ValueItem)> = Vec::new();
    for (module_id, (module, path)) in modules.iter().zip(module_paths.iter()).enumerate() {
        let Some(module_path) = path else { continue };
        // An item inside a private module is not part of the surface, however it
        // is declared: the same rule the struct loop applies.
        if !public_module[module_id] {
            continue;
        }
        for entry in &module.values {
            if !matches!(entry.vis, busty_syntax::Vis::Public) || entry.imported {
                continue;
            }
            let def = entry.def;
            if shipped_def(store, preludes, def) {
                continue;
            }
            let kind = store.defs.get(def as usize).map(|row| row.kind);
            if kind == Some(busty_store::def_kind::CONST) {
                let Some(item) = res.value_item(def).cloned() else { continue };
                let Some(name) = store.get_str(entry.name) else { continue };
                let mut item_path = module_path.clone();
                item_path.push(name.to_owned());
                let path = item_path.join("::");
                // A `static` is a place, not a value: the constant record carries a
                // folded value, so a dependent could not read the storage the other
                // crate owns. Withheld by name rather than skipped, because the crate
                // does export it.
                if item.is_static {
                    index.opaque.push(busty_meta::MetaOpaque { path, shape: busty_meta::MetaShape::Static });
                    continue;
                }
                const_candidates.push((path, item));
                continue;
            }
            if kind != Some(busty_store::def_kind::FN) {
                continue;
            }
            let Some(name) = store.get_str(entry.name) else { continue };
            let mut item_path = module_path.clone();
            item_path.push(name.to_owned());
            fn_candidates.push((def, item_path.join("::")));
        }
    }
    for (def, path) in fn_candidates {
        // A function that declares type parameters of its own has no record this
        // image can carry: the `fn` record has no field for them, so publishing it
        // told a dependent the function takes none. Both positions of a call were
        // then wrong in the same direction: `name_of::<T>()` — the spelling rustc
        // accepts — was refused `E0107` in the *dependent*, and a bare `name_of()`
        // was accepted where rustc wants an annotation and died at the link on a
        // template symbol no object holds. Withheld by name, exactly as a method
        // that declares its own parameters already is
        // (`corpus/crate/withheld_method_refused`).
        if !res.params(def).is_empty() {
            // A generic function whose body crossed in the side file is published
            // like any other: its signature spells `param:<pos>` and its parameter
            // list says how many there are, so a dependent checks the call and
            // instantiates the carried body under its own symbol. One whose body
            // could not be carried — the abstract check refused it, or a statement
            // is a shape this format does not spell — stays withheld by name and
            // shape, which is what it was before bodies crossed at all.
            let Some(body) = carried.body(&path) else {
                if let Some(why) = carried.withheld(&path) {
                    index.opaque_why.push((path.clone(), why.why.clone()));
                }
                index.opaque.push(busty_meta::MetaOpaque { path: path.clone(), shape: busty_meta::MetaShape::Generic });
                diags.push(busty_diag::Diagnostic::warning(
                    None,
                    Span::DUMMY,
                    format!(
                        "the public function `{path}` is not in this crate's metadata image: it declares its own type parameters and its side body file carries no body for it, so a dependent cannot call it"
                    ),
                ));
                continue;
            };
            let Some(sig) = res.sig(def).cloned() else { continue };
        let Some(params) = sig.params.iter().map(|ty| signature_ty(res, store, *ty, &published_name)).collect::<Option<Vec<_>>>() else {
                index.opaque.push(busty_meta::MetaOpaque { path: path.clone(), shape: busty_meta::MetaShape::Generic });
                continue;
            };
            let ret = match signature_ty(res, store, sig.ret, &published_name) {
                Some(ret) => ret,
                None => busty_meta::MetaTy::Opaque {
                    size: busty_store::size_of(sig.ret, &res.layouts, &store.tuples, &store.pointees),
                    align: busty_store::align_of(sig.ret, &res.layouts, &store.tuples, &store.pointees),
                },
            };
            let defaults: Vec<Option<Ty>> = res.params(def).iter().map(|param| param.default).collect();
            let mut type_params: Vec<Option<busty_meta::MetaTy>> = Vec::with_capacity(defaults.len());
            for default in defaults {
                type_params.push(match default {
                    Some(ty) => signature_ty(res, store, ty, &published_name),
                    None => None,
                });
            }
            let const_params: Vec<bool> = res.params(def).iter().map(|param| param.is_const).collect();
            index.fns.push(busty_meta::MetaFn {
                path,
                // No object holds a symbol for a template: the dependent emits the
                // instantiation under its own name, so this crate names none.
                symbol: String::new(),
                type_params,
                const_params,
                params,
                ret,
                unsafety: unsafe_def(store, def),
            });
            continue;
        }
        let Some(sig) = res.sig(def).cloned() else { continue };
        // A declaration in an `extern "C"` block names the symbol another object
        // provides, and this crate defines nothing under its own name for one: an
        // image that published the mangled symbol would name a function no object
        // holds. A dependent reaches a C function by declaring it itself, which
        // is the reading this build supports.
        if res.c_abi.get(def).is_some() {
            index.opaque.push(busty_meta::MetaOpaque { path: path.clone(), shape: busty_meta::MetaShape::Foreign });
            diags.push(busty_diag::Diagnostic::warning(
                None,
                Span::DUMMY,
                format!(
                    "the public function `{path}` is not in this crate's metadata image: it is declared in an `extern \"C\"` block, so the symbol it names belongs to another object and a dependent declares it itself"
                ),
            ));
            continue;
        }
        let Some(params) = sig.params.iter().map(|ty| signature_ty(res, store, *ty, &published_name)).collect::<Option<Vec<_>>>() else {
            index.opaque.push(busty_meta::MetaOpaque { path: path.clone(), shape: withheld_shape(res, def) });
            diags.push(busty_diag::Diagnostic::warning(
                None,
                Span::DUMMY,
                format!(
                    "the public function `{path}` is not in this crate's metadata image: a parameter's type is not a type this image can spell, so a dependent cannot call it"
                ),
            ));
            continue;
        };
        let Some(ret) = signature_ty(res, store, sig.ret, &published_name) else {
            index.opaque.push(busty_meta::MetaOpaque { path: path.clone(), shape: withheld_shape(res, def) });
            diags.push(busty_diag::Diagnostic::warning(
                None,
                Span::DUMMY,
                format!(
                    "the public function `{path}` is not in this crate's metadata image: its return type is not a type this image can spell, so a dependent cannot call it"
                ),
            ));
            continue;
        };
        index.fns.push(busty_meta::MetaFn {
            path,
            symbol: busty_codegen::item_symbol(&prefix, def),
            type_params: Vec::new(),
            const_params: Vec::new(),
            params,
            ret,
            unsafety: unsafe_def(store, def),
        });
    }
    for (def, path) in carried_private_fns {
        if !res.params(*def).is_empty() {
            // A private generic function a carried body calls: its body crossed
            // with the caller's, so the record names its parameters and the
            // dependent instantiates it under its own symbol — the same shape a
            // public generic function takes.
            if carried.body(path).is_none() {
                continue;
            }
            let Some(sig) = res.sig(*def).cloned() else { continue };
            let Some(params) = sig.params.iter().map(|ty| signature_ty(res, store, *ty, &published_name)).collect::<Option<Vec<_>>>() else { continue };
            let Some(ret) = signature_ty(res, store, sig.ret, &published_name) else { continue };
            let defaults: Vec<Option<Ty>> = res.params(*def).iter().map(|param| param.default).collect();
            let mut type_params: Vec<Option<busty_meta::MetaTy>> = Vec::with_capacity(defaults.len());
            for default in defaults {
                type_params.push(match default {
                    Some(ty) => signature_ty(res, store, ty, &published_name),
                    None => None,
                });
            }
            let const_params: Vec<bool> = res.params(*def).iter().map(|param| param.is_const).collect();
            index.fns.push(busty_meta::MetaFn {
                path: path.clone(),
                symbol: String::new(),
                type_params,
                const_params,
                params,
                ret,
                unsafety: unsafe_def(store, *def),
            });
                        continue;
        }
        let Some(sig) = res.sig(*def).cloned() else { continue };
        let Some(params) = sig.params.iter().map(|ty| signature_ty(res, store, *ty, &published_name)).collect::<Option<Vec<_>>>() else { continue };
        let Some(ret) = signature_ty(res, store, sig.ret, &published_name) else { continue };
        index.fns.push(busty_meta::MetaFn {
            path: path.clone(),
            symbol: busty_codegen::item_symbol(&prefix, *def),
            type_params: Vec::new(),
            const_params: Vec::new(),
            params,
            ret,
            unsafety: unsafe_def(store, *def),
        });
    }
    for (path, item) in &const_candidates {
        let Some(ty) = ty_to_meta(item.ty, &published_name, store) else {
            index.opaque.push(busty_meta::MetaOpaque { path: path.clone(), shape: busty_meta::MetaShape::Unspellable });
            diags.push(busty_diag::Diagnostic::warning(
                None,
                Span::DUMMY,
                format!(
                    "the public constant `{path}` is not in this crate's metadata image: its type is not a type this image can spell, so a dependent cannot read it"
                ),
            ));
            continue;
        };
        let value = match busty_resolve::const_scalar_value(store, res, item.module, &item.value) {
            busty_resolve::ScalarFold::Int(value) => busty_meta::MetaConstVal::Int(value),
            busty_resolve::ScalarFold::Bool(value) => busty_meta::MetaConstVal::Bool(value),
            busty_resolve::ScalarFold::Unit => busty_meta::MetaConstVal::Unit,
            busty_resolve::ScalarFold::Waiting => {
                index.opaque.push(busty_meta::MetaOpaque { path: path.clone(), shape: busty_meta::MetaShape::Unspellable });
                diags.push(busty_diag::Diagnostic::warning(
                    None,
                    Span::DUMMY,
                    format!(
                        "the public constant `{path}` is not in this crate's metadata image: its initialiser names a constant registration has not read, so a dependent cannot read it"
                    ),
                ));
                continue;
            }
            busty_resolve::ScalarFold::Refused(_) => {
                index.opaque.push(busty_meta::MetaOpaque { path: path.clone(), shape: busty_meta::MetaShape::Unspellable });
                diags.push(busty_diag::Diagnostic::warning(
                    None,
                    Span::DUMMY,
                    format!(
                        "the public constant `{path}` is not in this crate's metadata image: its initialiser does not fold to a scalar this image can spell, so a dependent cannot read it"
                    ),
                ));
                continue;
            }
        };
        index.consts.push(busty_meta::MetaConst { path: path.clone(), ty, value });
    }
    // Re-borrowed after the constant loop: that loop reads `res` mutably, so the
    // borrow taken at the top of this function cannot still be live here.
    let modules = &res.modules.modules;
    // The public path each item of this crate answers to: its own module when that
    // module is public, and the path a `pub use` gave it when it is not — a trait
    // written in a private module and re-exported (`mod kebab; pub use
    // kebab::ToKebabCase;`) has no path of its own a dependent may name, so the
    // re-export is the only one its impl — or its *supertrait list* — can be
    // carried under.
    let mut public_paths: Vec<(busty_store::DefId, String)> = Vec::new();
    // The path each trait's impl rows were filed under, flushed into the resolver once
    // the loop's immutable borrow of it is over: the body encoder names a trait by the
    // same string, and two tables would be two spellings of one trait.
    let mut filed_traits: Vec<(busty_store::DefId, String)> = Vec::new();
    for (id, (module, path)) in modules.iter().zip(module_paths.iter()).enumerate() {
        let Some(module_path) = path else { continue };
        let spliced = match module.def {
            Some(def) => shipped_def(store, preludes, def),
            None => id != 0,
        };
        if !public_module[id] || spliced {
            continue;
        }
        for reexport in res.public_reexports(store, id as busty_resolve::ModuleId) {
            let mut published_path = module_path.clone();
            published_path.push(reexport.name.clone());
            let published_path = published_path.join("::");
            for def in &reexport.defs {
                if !public_paths.iter().any(|(id, _)| id == def) {
                    public_paths.push((*def, published_path.clone()));
                }
            }
        }
    }
    let public_path = |def: busty_store::DefId| -> Option<String> {
        let module = res.module_of(def);
        let path = module_paths.get(module as usize).cloned().flatten();
        let name = store.defs.get(def as usize).and_then(|row| store.get_str(row.name))?;
        match path.filter(|_| public_module.get(module as usize).copied().unwrap_or(false)) {
            Some(mut inner) if public_module[module as usize] && !shipped_def(store, preludes, def) => {
                inner.push(name.to_owned());
                Some(inner.join("::"))
            }
            _ => public_paths.iter().find(|(id, _)| *id == def).map(|(_, path)| path.clone()),
        }
    };
    // The path a trait is spelled by, in an image a dependent reads: a trait the
    // floor declares keeps the shipped crate's own root (`core::ops::Add`), and a
    // trait this crate declares answers to its public path or the alias a `pub use`
    // gave it. A bound that names a trait with no such path is a bound this image
    // cannot spell — it is carried as one whose arguments are unknown rather than
    // written under a path that resolves to nothing.
    let bound_path = |def: busty_store::DefId| -> Option<String> {
        match shipped_def(store, preludes, def) {
            true => res.item_path_of(store, def),
            false => public_path(def),
        }
    };
    for (id, (module, path)) in modules.iter().zip(module_paths.iter()).enumerate() {
        let Some(module_path) = path else { continue };
        if !public_module[id] {
            continue;
        }
        // A module of the compiler's own splice is not this crate's surface: a
        // dependent has its own `std`, and a path through this one would name a
        // module the emitted crate does not contain.
        let spliced = match module.def {
            Some(def) => shipped_def(store, preludes, def),
            None => id != 0,
        };
        if !spliced && id != 0 {
            index.modules.push(busty_meta::MetaModule { path: module_path.join("::") });
        }
        for entry in &module.types {
            if !matches!(entry.vis, busty_syntax::Vis::Public) || entry.imported || shipped_def(store, preludes, entry.def) {
                continue;
            }
            let Some(name) = store.get_str(entry.name) else { continue };
            let mut item_path = module_path.clone();
            item_path.push(name.to_owned());
            let kind = store.defs.get(entry.def as usize).map(|row| row.kind);
            match kind {
                Some(busty_store::def_kind::TRAIT) => {
                    let declared_path = item_path.join("::");
                    publish_declared_trait_methods(&mut index, res, store, &prefix, &declared_path, entry.def, &published_name);
                    index.traits.push(meta_trait(
                        declared_path,
                        entry.def,
                        res.trait_of(entry.def),
                        res,
                        &published_name,
                        &bound_path,
                        store,
                    ));
                }
                // A `type` alias crosses as the record a dependent expands, or
                // is withheld by name when the image cannot spell its right-hand
                // side, so a dependent that names one is told why rather than
                // that it does not exist.
                Some(busty_store::def_kind::ALIAS) => {
                    match meta_alias(&*res, store, entry.def, &item_path.join("::"), &published_name) {
                        Some(alias) => index.aliases.push(alias),
                        None => index.opaque.push(busty_meta::MetaOpaque {
                            path: item_path.join("::"),
                            shape: busty_meta::MetaShape::TypeAlias,
                        }),
                    }
                }
                _ => {}
            }
        }
    }
    // The macros `#[macro_export]` put at the crate root, with the arms they expand
    // with. The body comes from the expander rather than from `res`, which carries
    // the name and not the tokens, and it is asked for after the whole walk: a
    // definition written below its use in this file is still one a dependent may
    // invoke, so the image cannot depend on the order the defining file wrote them
    // in. A name `res` recorded as exported that the expander has no arms for is
    // published by name only — a dependent's `use` is then refused with the shape
    // that stopped it instead of "cannot find", which would claim the crate does
    // not export a name it does.
    let bodies: Vec<(String, String)> = expansion.exported_macros();
    let mut published: Vec<String> = Vec::new();
    for (name, _, exported) in &res.macros {
        if !exported {
            continue;
        }
        let body = bodies.iter().find(|(recorded, _)| recorded == name).map(|(_, body)| body.clone());
        if body.is_none() {
            diags.push(busty_diag::Diagnostic::warning(
                None,
                Span::DUMMY,
                format!(
                    "the macro `{name}` is `#[macro_export]`ed and this build could not read its arms, so this crate's metadata image names it without its tokens: a dependent cannot invoke it"
                ),
            ));
        }
        published.push(name.clone());
        index.macros.push(busty_meta::MetaMacro { name: name.clone(), body: body.unwrap_or_default() });
    }
    // A `#[macro_export] macro_rules!` an expansion wrote lives in the expander's
    // exported set without an item of its own, so the item walk never named it.
    // Publish every exported body the walk did not reach: `quote`'s `quote!` macro
    // is written by its own `__quote!` invocation this way.
    for (name, body) in &bodies {
        if published.contains(name) {
            continue;
        }
        index.macros.push(busty_meta::MetaMacro { name: name.clone(), body: body.clone() });
    }
    // The public re-exports: an item the crate re-exported answers to the path the
    // `pub use` gave it as well as the module it was written in, and the image lists
    // it under the latter. A re-export out of a **private** module is the case the
    // canonical path cannot answer: the item is published under the public path
    // instead, because a `reexport` record pointing at a path the image does not
    // carry would hand a dependent a name that resolves to nothing.
    // The methods of the crate's own `impl`s of the traits it publishes, because a
    // trait impl is what makes a call through the trait answerable: `impl
    // ToKebabCase for str` in a dependency is the body `"FooBar".to_kebab_case()`
    // runs, and the image carries no impls at all, so without these rows the call
    // is refused as the cross-crate call it is. The self type is a token rather
    // than a `MetaTy` (a bare `str` is no `MetaTy`), and the receiver's type is
    // written into the first parameter the way a call lowers it.
    //
    // A method that declares type parameters of its own carries them, the way a
    // free function does — `proc-macro2`'s `extend<I: IntoIterator<Item = u8>>` is
    // the shape, and a dependent cannot write the call without knowing how many
    // parameters the method takes. What is left out is what a free function of the
    // same shape is left out for: an **`impl`** that declares type parameters (one
    // `param:<pos>` cannot name two lists), and a signature that names a type it
    // cannot spell, including an associated type the floor cannot answer. A
    // trait's *provided* method is left out too: its body is the declaration's, and
    // a dependent that needs one keeps the refusal it has.
    let shipped_trait_path = |trait_def: busty_store::DefId| res.item_path_of(store, trait_def);
    let self_token = |ty: Ty| -> Option<String> {
        match ty {
            // An impl written on a **trait object** — `impl Display for dyn Expected + '_`.
            // The object is the whole type rustc keys the impl on, markers included:
            // `dyn Expected + Send` is not `dyn Expected`, so a row that dropped the
            // markers would answer for a type the crate never implemented the trait for.
            Ty::DynPointee { def, row } => {
                let suffix = "";
                let path = match shipped_def(store, preludes, def) {
                    true => shipped_trait_path(def),
                    false => public_path(def),
                }?;
                Some(format!("dyn {path}{suffix}{}", row.markers().suffix()))
            }
            Ty::Dyn { def, row } if !row.owned() && !row.mutable() => {
                let suffix = "";
                let path = match shipped_def(store, preludes, def) {
                    true => shipped_trait_path(def),
                    false => public_path(def),
                }?;
                Some(format!("dyn {path}{suffix}{}", row.markers().suffix()))
            }
            Ty::Unit => Some("()".to_owned()),
            Ty::StrPointee => Some("str".to_owned()),
            Ty::String => Some("String".to_owned()),
            Ty::Bool => Some("bool".to_owned()),
            Ty::Char => Some("char".to_owned()),
            Ty::Int(int) => Some(int.name().to_owned()),
            Ty::Float(float) => Some(float.name().to_owned()),
            Ty::Adt(def) => stored_ty_to_meta(res, store, ty, &published_name)
                .map(|ty| ty.encode())
                .or_else(|| published_name(def)),
            Ty::App(_) => stored_ty_to_meta(res, store, ty, &published_name).map(|ty| ty.encode()),
            Ty::Ref { def, mutable } => {
                let path = published_name(def)?;
                Some(format!("&{}{path}", if mutable { "mut " } else { "" }))
            }
            _ => None,
        }
    };
    // Read before the rows are spelled: naming a trait and reading a method's
    // signature borrow the resolver one way, and normalising a projection borrows
    // it another.
    // A trait the compiler ships is a path a dependent already has — `Clone`,
    // `PartialEq`, `Debug` — so an impl of one is carried under that path, spelled
    // the way a program spells it (`core::clone::Clone`). This is what makes a
    // `#[derive]` in a dependency answerable: the derive wrote an impl in that
    // crate, and its method's symbol is in that crate's object.
    // A builtin trait — `Clone`, `Into`, `AsRef` — is synthesised rather than
    // declared in a module, so it has no module path to spell and the name a
    // program writes is the one in the prelude. Everything else the floor declares
    // keeps the path its own module gives it.
    // The path a program writes for a trait the floor declares: `Resolution::item_path_of`
    // keeps the shipped crate's own root name, which `module_name` drops — without it
    // `core::ops::Add` came back as a bare `Add` a dependent cannot resolve.
    // Every impl of a trait the image can name, as a row of its own: an
    // obligation (`A: Into<B>`, `It: Iterator<Item = u8>`) is answered from the
    // impl and not from a method, and a row without the header's own trait
    // arguments answers the wrong one of two conversions a crate wrote.
    //
    // An impl that declares parameters of its own is not carried: a dependent's
    // instantiation of it is a body this image does not produce. The floor's own
    // impls — `Clone for i8`, `ToOwned for String` — are the dependent's already,
    // and their symbols are not this crate's.
    let mut spelled_impls: Vec<SpelledImpl> = Vec::new();
    let mut generic_spelled_impls: Vec<SpelledImpl> = Vec::new();
    let mut spelled_impl_keys: std::collections::HashSet<(String, String, String)> = std::collections::HashSet::new();
    for header in &res.impls {
        if !res.params(header.def).is_empty() {
            // A blanket `impl<T: ?Sized + AsRef<str>> PartialEq<T> for Ident` does
            // not cross as an impl (its body is generic), but a dependent comparing
            // the value with `&str` needs to know the promise exists: the record
            // names the self type so the dependent can compare through its Display.
            let is_text_eq = header.trait_def.is_some_and(|trait_def| {
                res.trait_of(trait_def).is_some_and(|decl| decl.builtin && decl.name == "PartialEq")
            }) && res.params(header.def).len() == 1
                && matches!(header.trait_args(), [Ty::Param(_)])
                && res.params(header.def).first().is_some_and(|param| {
                    res.param_bounds(param).iter().any(|(bound, args)| {
                        res.trait_of(*bound).is_some_and(|decl| decl.name == "AsRef")
                            && matches!(args, [Ty::Str | Ty::StrPointee])
                    })
                });

            if is_text_eq && !shipped_def(store, preludes, header.def) {
                if let Some(name) = self_token(header.self_ty) {
                    if !index.text_eq.contains(&name) {
                        index.text_eq.push(name);
                    }
                }
            }
            // A generic impl keyed on a container over its parameter —
            // `impl<T: ToTokens> ToTokens for Option<T>` — crosses as its header
            // and its methods, each method's body carried in the side file like a
            // generic function's.
            let phantom_over_param = match header.self_ty {
                Ty::Adt(def) => store.def_name(def).as_deref() == Some("PhantomData"),
                _ => false,
            };
            if !res.params(header.def).is_empty()
                && (busty_resolve::generic_container_name(store, header.self_ty).is_some()
                    || matches!(
                        header.self_ty,
                        Ty::Param(0)
                            | Ty::ParamRef { .. }
                            | Ty::GenRef { .. }
                            | Ty::Adt(_)
                            | Ty::Ref { .. }
                            | Ty::AppRef { .. }
                            | Ty::RefTo { .. }
                            | Ty::SlicePointee { .. }
                            | Ty::Slice { .. }
                            | Ty::ArrayParam { .. }
                            // A scalar's generic impl crosses like a type's:
                            // serde_core's `impl<'de, E> IntoDeserializer<'de, E> for
                            // u64` is what makes `<u64 as IntoDeserializer>::Deserializer`
                            // an obligation a dependent can answer.
                            | Ty::Bool
                            | Ty::Char
                            | Ty::Int(_)
                            | Ty::Float(_)
                            | Ty::Unit
                            | Ty::Never
                            | Ty::Str
                            | Ty::StrPointee
                            | Ty::Tuple(_)
                            | Ty::Array { .. }
                    )
                    || phantom_over_param)
                && !shipped_def(store, preludes, header.def)
            {
                if let Some(trait_def) = header.trait_def {
                    let trait_path = match shipped_def(store, preludes, trait_def) {
                        true => shipped_trait_path(trait_def),
                        false => public_path(trait_def).or_else(|| res.publishable_path(store, trait_def)),
                    };
                    if let Some(trait_path) = trait_path {
                        let spell = |ty: Ty| stored_ty_to_meta(res, store, ty, &published_name);
                        let spelled = (|| {
                            let self_meta = if phantom_over_param {
                                let Ty::Adt(def) = header.self_ty else { return None };
                                let path = "core::marker::PhantomData".to_owned();
                                busty_meta::MetaTy::App { path, args: vec![busty_meta::MetaTy::Param(0)] }
                            } else {
                                stored_ty_to_meta(res, store, header.self_ty, &published_name)?
                            };
                            let self_name = self_meta.encode();
                            let trait_args =
                                header.trait_args().iter().map(|ty| spell(*ty)).collect::<Option<Vec<_>>>();
                            let assoc = header
                                .assoc()
                                .iter()
                                .map(|(name, ty)| Some((name.clone(), spell(*ty)?)))
                                .collect::<Option<Vec<_>>>();
                            let trait_args = trait_args?;
                            let assoc = assoc?;
                            let mut bounds_groups = Vec::new();
                            for param in res.params(header.def) {
                                let mut list = Vec::new();
                                if param.markers.iter().any(|marker| marker == "?Sized") {
                                    list.push(busty_meta::MetaBound { path: "?Sized".to_owned(), args: None, bindings: Vec::new() });
                                }
                                for (bound, args) in res.param_bounds(param) {
                                    let path = match shipped_def(store, preludes, bound) {
                                        true => shipped_trait_path(bound),
                                        false => public_path(bound).or_else(|| res.publishable_path(store, bound)),
                                    }?;
                                    let args = if args.is_empty() {
                                        Some(Vec::new())
                                    } else {
                                        args.iter().map(|ty| spell(*ty)).collect::<Option<Vec<_>>>()
                                    }?;
                                    list.push(busty_meta::MetaBound { path, args: Some(args), bindings: Vec::new() });
                                }
                                bounds_groups.push(list);
                            }
                            let mut calls = Vec::new();
                            for param in res.params(header.def) {
                                match &param.call {
                                    None => calls.push(None),
                                    Some(call) => {
                                        let kind = match call.kind {
                                            busty_store::CallKind::Fn => "Fn",
                                            busty_store::CallKind::FnMut => "FnMut",
                                            busty_store::CallKind::FnOnce => "FnOnce",
                                        }
                                        .to_owned();
                                        let params = call
                                            .sig
                                            .params
                                            .iter()
                                            .map(|ty| spell(*ty))
                                            .collect::<Option<Vec<_>>>()?;
                                        let ret = spell(call.sig.ret)?;
                                        calls.push(Some(busty_meta::MetaCall { kind, params, ret }));
                                    }
                                }
                            }
                            Some((self_meta, self_name, trait_args, assoc, bounds_groups, calls))
                        })();
                        if let Some((self_meta, self_name, trait_args, assoc, bounds, calls)) = spelled {
                            let record = index.generic_impls.len();
                            index.generic_impls.push(busty_meta::MetaGenericImpl {
                                trait_path: trait_path.clone(),
                                self_ty: self_meta,
                                trait_args,
                                assoc,
                                bounds,
                                calls,
                            });
                            generic_spelled_impls.push(SpelledImpl {
                                def: header.def,
                                trait_def,
                                self_ty: header.self_ty,
                                trait_path,
                                self_name,
                                record: Some(record),
                            });
                        }
                    }
                }
            }
            continue;
        }
        if shipped_def(store, preludes, header.def) {
            continue;
        }
        let Some(trait_def) = header.trait_def else { continue };
        // A trait in a private module is filed under a path no source can spell
        // (`{private}::Sealed`): a dependent has to be able to *dispatch* through the
        // impl, and must not be able to *name* the trait — a `sealed` trait exists so
        // that no downstream crate can implement it.
        let Some(path) = (match shipped_def(store, preludes, trait_def) {
            true => shipped_trait_path(trait_def),
            false => public_path(trait_def).or_else(|| res.publishable_path(store, trait_def)),
        }) else {
            continue;
        };
        // The encoder files a carried call under the same path this impl row got, so
        // the two can never disagree about where a trait lives.
        if !shipped_def(store, preludes, trait_def) {
            filed_traits.push((trait_def, path.clone()));
        }
        let Some(self_name) = self_token(header.self_ty) else { continue };
        let spell = |ty: Ty| stored_ty_to_meta(res, store, ty, &published_name);
        let trait_args = header
            .trait_args()
            .iter()
            .map(|ty| spell(*ty))
            .collect::<Option<Vec<_>>>();
        let assoc = header
            .assoc()
            .iter()
            .map(|(name, ty)| Some((name.clone(), spell(*ty)?)))
            .collect::<Option<Vec<_>>>();
        // Two block-local types can carry one module path — serde's macro writes
        // an `EnumVisitor` inside two functions — and two trait-impl rows under
        // one path are two impls of one trait for one type to a dependent, which
        // coherence refuses. The dependent cannot name either type, so the first
        // record is the whole surface. The key keeps the trait's arguments:
        // `From<Literal>` and `From<Ident>` are distinct impls for one self type.
        let arg_key = trait_args.as_ref().map(|args| args.iter().map(|a| a.encode()).collect::<Vec<_>>().join(",")).unwrap_or_default();
        if !spelled_impl_keys.insert((path.clone(), self_name.clone(), arg_key)) {
            continue;
        }
        let record = trait_args.zip(assoc).map(|(trait_args, assoc)| {
            index.trait_impls.push(busty_meta::MetaImpl {
                trait_path: path.clone(),
                self_ty: self_name.clone(),
                trait_args,
                assoc,
            });
            index.trait_impls.len() - 1
        });
        spelled_impls.push(SpelledImpl { def: header.def, trait_def, self_ty: header.self_ty, trait_path: path, self_name, record });
    }
    for SpelledImpl { def: impl_def, trait_def, self_ty, trait_path, self_name, record } in &spelled_impls {
        let rows: Vec<busty_resolve::Method> = res
            .methods
            .iter()
            .filter(|method| method.impl_def == *impl_def && method.trait_def == Some(*trait_def) && method.provided.is_none())
            .cloned()
            .collect();
        for method in rows {
            // The method's **own** type parameters are carried, not withheld: a
            // dependent can only write `stream.extend(iter::once(self.clone()))`
            // if it knows `extend` takes one, and its signature spells that
            // parameter as `param:<pos>` for it to substitute. What stays withheld
            // is a method whose `impl` declares parameters, because one argument
            // list cannot say which of the two declared `param:0`.
            let own_params: Vec<Option<busty_meta::MetaTy>> = vec![None; res.params(method.def).len()];
            // The body is the half a generic method cannot cross without: see
            // `publish_methods`. Withheld by name with the writer's reason, never
            // published to fail at the dependent's instantiation.
            let item_path = format!("{self_name}::{}", method.name);
            let key = busty_resolve::carried_key(&item_path, &busty_codegen::item_symbol(&prefix, method.def));
            if !own_params.is_empty() && carried.body(&key).is_none() {
                withhold_generic_method(&mut index, carried, &item_path, &key, diags);
                continue;
            }
            // The receiver's own type is not written: `&self` on `u32` is a
            // `&u32` this image has no spelling for, and the receiver is the self
            // type under a kind the record already carries — the reader rebuilds
            // it, so the two spellings cannot disagree.
            let written = method.sig.params.iter().skip(usize::from(method.receiver.is_some())).copied().collect::<Vec<Ty>>();
            let sig_ret = method.sig.ret;
            let mut params = Vec::with_capacity(method.sig.params.len());
            let mut spelled = true;
            for param in written {
                match signature_ty(res, store, param, &published_name) {
                    Some(meta) => params.push(meta),
                    None => {
                        spelled = false;
                        break;
                    }
                }
            }
            let ret = signature_ty(res, store, sig_ret, &published_name);
            let Some(ret) = ret.filter(|_| spelled) else {
                withhold_trait_method(&mut index, diags, &method, self_name, res);
                continue;
            };
            index.trait_methods.push(busty_meta::MetaTraitMethod {
                impl_ix: *record,
                trait_path: trait_path.clone(),
                self_ty: self_name.clone(),
                name: method.name.clone(),
                symbol: busty_codegen::item_symbol(&prefix, method.def),
                type_params: own_params,
                receiver: match method.receiver {
                    Some(busty_syntax::ReceiverKind::Value) => busty_meta::MetaReceiver::Value,
                    Some(busty_syntax::ReceiverKind::Ref) => busty_meta::MetaReceiver::Ref,
                    Some(busty_syntax::ReceiverKind::MutRef) => busty_meta::MetaReceiver::MutRef,
                    None => busty_meta::MetaReceiver::None,
                },
                params,
                ret,
                unsafety: unsafe_def(store, method.def),
                // An impl's method is a concrete body: `where Self: Sized` is a fact
                // about the *declaration*, and it crosses on the declaration's row.
                sized_self: false,
            });
        }
    }
    for SpelledImpl { def: impl_def, trait_def, self_ty, trait_path, self_name, record } in &generic_spelled_impls {
        let rows: Vec<busty_resolve::Method> = res
            .methods
            .iter()
            .filter(|method| method.impl_def == *impl_def && method.trait_def == Some(*trait_def) && method.provided.is_none())
            .cloned()
            .collect();
        let impl_param_count = res.params(*impl_def).len();
        for method in rows {
            let total = res.params(method.def).len();
            let own_count = total.saturating_sub(impl_param_count);
            let own_params: Vec<Option<busty_meta::MetaTy>> = vec![None; own_count];
            let item_path = format!("{self_name}::{}", method.name);
            let symbol = busty_codegen::item_symbol(&prefix, method.def);
            let mut key = busty_resolve::carried_key(&item_path, &symbol);
            if carried.body(&key).is_none() {
                if let Some(found) = carried
                    .bodies
                    .iter()
                    .find(|body| body.path.rsplit_once('#').is_some_and(|(_, seen)| seen == symbol))
                {
                    key = found.path.clone();
                }
            }
            if carried.body(&key).is_none() {
                withhold_generic_method(&mut index, carried, &item_path, &key, diags);
                continue;
            }
            let written = method.sig.params.iter().skip(usize::from(method.receiver.is_some())).copied().collect::<Vec<Ty>>();
            let mut params = Vec::with_capacity(written.len());
            let mut spelled = true;
            for param in written {
                match signature_ty(res, store, param, &published_name) {
                    Some(meta) => params.push(meta),
                    None => {
                        spelled = false;
                        break;
                    }
                }
            }
            let ret = signature_ty(res, store, method.sig.ret, &published_name);
            let Some(ret) = ret.filter(|_| spelled) else {
                withhold_trait_method(&mut index, diags, &method, self_name, res);
                continue;
            };
            index.generic_trait_methods.push(busty_meta::MetaTraitMethod {
                impl_ix: *record,
                trait_path: trait_path.clone(),
                self_ty: self_name.clone(),
                name: method.name.clone(),
                symbol: busty_codegen::item_symbol(&prefix, method.def),
                type_params: own_params,
                receiver: match method.receiver {
                    Some(busty_syntax::ReceiverKind::Value) => busty_meta::MetaReceiver::Value,
                    Some(busty_syntax::ReceiverKind::Ref) => busty_meta::MetaReceiver::Ref,
                    Some(busty_syntax::ReceiverKind::MutRef) => busty_meta::MetaReceiver::MutRef,
                    None => busty_meta::MetaReceiver::None,
                },
                params,
                ret,
                unsafety: unsafe_def(store, method.def),
                sized_self: false,
            });
        }
    }
    // A type's associated *constants*, beside its methods: `Effects::BOLD` is a
    // value a dependent reads where it names it, so the record carries the value
    // the dependency folded rather than a symbol (nothing links a constant).
    publish_assoc_consts(&mut index, &*store, &*res, &kept, &spelled_impls, &shipped_paths, diags);
    let proc_macro_externs: Vec<(String, String)> = inv
        .externs
        .iter()
        .filter(|extern_crate| extern_crate.is_proc_macro())
        .filter_map(|extern_crate| {
            Some((extern_crate.name.clone(), extern_crate.path.file_name()?.to_str()?.to_owned()))
        })
        .collect();
    let published = publish_reexports(&mut index, store, res, &module_paths, &public_module, preludes, &shipped_paths, &kept, &prefix, &proc_macro_externs);
    // A type's inherent methods come last, and cover every type the image ended up
    // carrying: a type published under a `pub use` path is reachable exactly like
    // one declared in a public module, and `ryu`'s `Buffer` is one. The walk reads
    // the types, so it runs once both lists are known.
    let mut method_types: Vec<(DefId, String)> = kept.clone();
    method_types.extend(published.into_iter().filter(|(def, _)| res.adt(*def).is_some()));
    method_types.extend(carried_private.iter().cloned());
    publish_methods(&mut index, store, res, &prefix, &shipped_paths, &method_types, carried, carried_private_methods, diags);
    index.touched_items = index.fns.len() + index.consts.len() + index.structs.len();
    // Flushed last: the closures above hold an immutable borrow of the resolver, and a
    // carried call must name a trait exactly where its impl rows were filed.
    for (def, path) in filed_traits {
        res.published_traits.entry(def).or_insert(path);
    }
    index
}

/// The shipped macro a re-export's target path names, when it names one:
/// `alloc::format` is the macro `format`, and `core::result::Result::Err` is not
/// a macro at all. Only paths rooted at a shipped crate are asked about, because a
/// macro this image cannot expand is one no record here could help.
fn shipped_macro(res: &busty_resolve::Resolution, target: &[String]) -> Option<String> {
    let (root, last) = match target {
        [_, .., last] => (target.first()?, last),
        _ => return None,
    };
    (res.floor_root(root).is_some() && busty_syntax::is_builtin_macro(last)).then(|| last.clone())
}

/// A foreign item's crate and public path, found through the image that declared
/// it. A re-export of another crate's item needs both sides: the crate root the
/// dependent binds the path through, and the path inside that crate's surface.
fn extern_def_path(
    store: &busty_store::Store,
    res: &busty_resolve::Resolution,
    def: busty_store::DefId,
) -> Option<(String, String)> {
    for image in &res.extern_images {
        if image.krate.is_empty() {
            continue;
        }
        let mut seen = std::collections::HashSet::new();
        let mut stack = vec![(image.root, Vec::<String>::new())];
        while let Some((module, path)) = stack.pop() {
            if !seen.insert(module) {
                continue;
            }
            let row = &res.modules.modules[module as usize];
            if let Some(name) = row.types.iter().chain(row.values.iter()).find(|entry| entry.def == def).and_then(|entry| store.get_str(entry.name)) {
                let mut full = path;
                full.push(name.to_owned());
                return Some((image.krate.clone(), full.join("::")));
            }
            for child in &row.children {
                if let Some(name) = store.get_str(child.name) {
                    let mut next = path.clone();
                    next.push(name.to_owned());
                    stack.push((child.module, next));
                }
            }
        }
    }
    None
}

/// Bind one crate's public re-exports into its own image.
///
/// A re-export answers to two paths: the one the `pub use` wrote, and the module
/// the item was *declared* in. When the declaration is public both exist and the
/// image records the alias; when the declaration is inside a private module the
/// alias is the only public path there is, so the item is written **under it** —
/// a `reexport` record pointing at a path the image does not carry would give a
/// dependent a name that resolves to nothing, which is the failure this section
/// exists to prevent. An item that cannot be spelled is withheld by name at the
/// public path, with the shape that stopped it.
#[allow(clippy::too_many_arguments)]
fn publish_reexports(
    index: &mut busty_meta::MetaIndex,
    store: &mut Store,
    res: &mut busty_resolve::Resolution,
    module_paths: &[Option<Vec<String>>],
    public_module: &[bool],
    preludes: &[FileId],
    shipped_paths: &[(DefId, String)],
    carried: &[(DefId, String)],
    prefix: &str,
    proc_macro_externs: &[(String, String)],
) -> Vec<(busty_store::DefId, String)> {
    // Collected before anything is written: resolving a re-export borrows the
    // resolver, and publishing to it borrows the store mutably.
    let mut written: Vec<(Vec<String>, busty_resolve::Reexport)> = Vec::new();
    {
        let modules = &res.modules.modules;
        for (id, module) in modules.iter().enumerate() {
            let Some(module_path) = module_paths.get(id).cloned().flatten() else { continue };
            // A re-export written in the compiler's own splice (`std` re-exporting
            // `core::fmt`) is not this crate's surface: the dependent has its own.
            let spliced = match module.def {
                Some(def) => shipped_def(store, preludes, def),
                None => id != 0,
            };
            if !public_module[id] || spliced {
                continue;
            }
            for reexport in res.public_reexports(store, id as busty_resolve::ModuleId) {
                written.push((module_path.clone(), reexport));
            }
        }
    }
    // The paths this image already answers to, and the ones published here. A
    // function's signature is encoded against the types the image carries, so the
    // types go first in a pass of their own.
    let mut published: Vec<(busty_store::DefId, String)> = Vec::new();
    let mut new_structs: Vec<busty_meta::MetaStruct> = Vec::new();
    let mut new_traits: Vec<busty_meta::MetaTrait> = Vec::new();
    let mut new_fns: Vec<busty_meta::MetaFn> = Vec::new();
    let mut new_consts: Vec<busty_meta::MetaConst> = Vec::new();
    for kind_first in [true, false] {
        for (module_path, reexport) in &written {
            let mut path = module_path.clone();
            path.push(reexport.name.clone());
            let path = path.join("::");
            // A `pub use alloc::format;` — a **macro** re-exported out of a crate
            // this compiler ships. There is no declaration to publish and no item
            // path to record, so the image carries the one thing a dependent's
            // expansion asks: the path the `pub use` created, and the shipped macro
            // it expands as. anyhow's `bail!` is the shape — it expands to
            // `::anyhow::__private::format_args!`, a path through its own
            // `__private` module that this record is the only answer to.
            if reexport.module.is_none() && reexport.defs.is_empty() && reexport.variants.is_empty() {
                if !kind_first {
                    if let Some(name) = shipped_macro(res, &reexport.target_path) {
                        index.macro_reexports.push(busty_meta::MetaMacroReexport { path: path.clone(), name });
                    } else if let Some(target) = reexport.builtin.and_then(busty_resolve::builtin_canonical_path) {
                        // A builtin collection type re-exported out of a shipped
                        // module binds no def (`pub use std::vec::Vec;`): the image
                        // records the re-export path and the builtin it names, and
                        // a dependent reads it as the same path its own resolver
                        // answers through the shipped module.
                        index.reexports.push(busty_meta::MetaReexport { path: path.clone(), target: format!("::{target}") });
                    }
                    // `pub use clap_derive::{Args, Parser}`: a macro of a proc-macro
                    // crate this compilation links, published under the path this
                    // crate's surface gives it. A dependent handed only this crate
                    // has no `--extern` for the declaring one, so the record names it
                    // and the dylib file to open.
                    if reexport.target_path.len() >= 2 {
                        let krate = &reexport.target_path[0];
                        if let Some((_, dylib)) = proc_macro_externs.iter().find(|(name, _)| name == krate) {
                            index.proc_macro_reexports.push(busty_meta::MetaProcMacroReexport {
                                path: path.clone(),
                                krate: krate.clone(),
                                name: reexport.target_path[reexport.target_path.len() - 1].clone(),
                                dylib: dylib.clone(),
                            });
                        }
                    }
                }
                continue;
            }
            // A re-exported module: the path the `pub use` gave it walks to the same
            // module, so a dependent's `use dep::sub::…` reaches it — when that
            // module is this crate's and published. A module of *another* crate's
            // image has no path in this image (`leaf::sub` would name a module the
            // emitted crate does not contain), and neither has one a `pub use`
            // reached through a private module of this one; both are withheld.
            if let Some(module) = reexport.module {
                // Once, not once per publishing pass.
                if kind_first {
                    continue;
                }
                let inner = module_paths.get(module as usize).cloned().flatten();
                let foreign = res.extern_image_of(module);
                match inner.filter(|inner| !inner.is_empty() && public_module[module as usize] && foreign.is_none()) {
                    // A module the image publishes under the re-export's own path
                    // (one re-exported out of a private module) is already the
                    // record a dependent reads; a re-export pointing at itself
                    // would say it twice.
                    Some(inner) if inner.join("::") != path => {
                        index.reexports.push(busty_meta::MetaReexport { path: path.clone(), target: inner.join("::") })
                    }
                    Some(_) => {}
                    // `pub use quote;` — a whole crate root under this crate's name
                    // for it. The root is another crate's, so no path in this image
                    // reaches it; what a dependent can resolve is the crate, and it
                    // has that crate only when cargo handed it over. Recorded by name
                    // and answered there, rather than withheld as a dead end.
                    None => match &foreign {
                        Some((image, inside)) if inside.is_empty() && !image.krate.is_empty() => index
                            .reexport_crates
                            .push(busty_meta::MetaReexportCrate { path: path.clone(), krate: image.krate.clone() }),
                        _ => match res.is_floor(module).then(|| res.module_name(module)).filter(|name| !name.contains("::")) {
                            Some(krate) => index
                                .reexport_crates
                                .push(busty_meta::MetaReexportCrate { path: path.clone(), krate }),
                            None => index.opaque.push(busty_meta::MetaOpaque { path: path.clone(), shape: busty_meta::MetaShape::Module }),
                        },
                    },
                }
                continue;
            }
            if !kind_first && !reexport.variants.is_empty() {
                let shipped = reexport.variants.iter().any(|(variant_def, _)| shipped_def(store, preludes, *variant_def));
                let target = if shipped {
                    format!("::{}", reexport.target_path.join("::"))
                } else {
                    reexport.target_path.join("::")
                };
                index.reexports.push(busty_meta::MetaReexport { path: path.clone(), target });
            }
            for def in &reexport.defs {
                // One copy per item: a `use a::{B, C}` re-exports two names through
                // one leaf, and each record below owns the path it writes.
                let path = path.clone();
                let kind = store.defs.get(*def as usize).map(|row| row.kind).unwrap_or(busty_store::def_kind::OTHER);
                let is_type = matches!(
                    kind,
                    busty_store::def_kind::STRUCT
                        | busty_store::def_kind::ENUM
                        | busty_store::def_kind::UNION
                        | busty_store::def_kind::TRAIT
                );
                if is_type != kind_first {
                    continue;
                }
                // A `pub use` of another crate's item: the declaration lives in that
                // crate's image, so carry an absolute path through its crate root.
                // The dependent resolves it through the image it already read for
                // that crate (directly or as a transitive link).
                if let Some((krate, target)) = extern_def_path(store, res, *def) {
                    index.reexports.push(busty_meta::MetaReexport { path, target: format!("::{krate}::{target}") });
                    continue;
                }
                if shipped_def(store, preludes, *def) {
                    // A `pub use` of a **foreign** item: there is no declaration in
                    // this crate to publish, so the image cannot carry the item. It
                    // can carry a path, when the item is one the compiler *splices*
                    // into every crate it compiles — the dependent then walks that
                    // path in its own tree, and both crates name one type. An item
                    // another crate's image put here has no such path, so it is
                    // withheld by name: the crate does export it, and dropping it
                    // would leave a dependent with `E0432` for a name rustc resolves.
                    let spliced = store.defs.get(*def as usize).is_some_and(|row| preludes.contains(&row.file));
                    match shipped_path(res, store, *def).filter(|_| spliced) {
                        Some(target) => index.reexports.push(busty_meta::MetaReexport { path, target: format!("::{target}") }),
                        None => index.opaque.push(busty_meta::MetaOpaque { path, shape: busty_meta::MetaShape::Foreign }),
                    }
                    continue;
                }
                // The path the crate itself knows the item by, when that path is
                // part of the published surface.
                let declaration = {
                    let module = res.module_of(*def);
                    let name = store.defs.get(*def as usize).and_then(|row| store.get_str(row.name));
                    match (module_paths.get(module as usize).cloned().flatten(), name) {
                        (Some(mut inner), Some(name)) if public_module[module as usize] => {
                            inner.push(name.to_owned());
                            Some(inner.join("::"))
                        }
                        _ => None,
                    }
                };
                let carried_at_declaration = declaration.as_deref().is_some_and(|declaration| {
                    index.fns.iter().any(|item| item.path == declaration)
                        || index.consts.iter().any(|item| item.path == declaration)
                        || index.structs.iter().any(|item| item.path == declaration)
                        || index.traits.iter().any(|item| item.path == declaration)
                        || index.aliases.iter().any(|item| item.path == declaration)
                });
                if let Some(declaration) = declaration.filter(|_| carried_at_declaration) {
                    index.reexports.push(busty_meta::MetaReexport { path: path.clone(), target: declaration });
                    continue;
                }
                // Not reachable by its own path, so the re-export path is the one
                // the item has to answer to.
                // A signature may name a type the **compiler ships** — the floor's
                // `TypeId`, `Formatter`, `Result` — and a `pub use` out of a private
                // module publishes an item like any other: the question a row's
                // signature asks is the same one the declared walks ask, so it is
                // answered the same way here.
                let published_name = |def: busty_store::DefId| -> Option<String> {
                    carried
                        .iter()
                        .find(|(id, _)| *id == def)
                        .map(|(_, path)| path.clone())
                        .or_else(|| published.iter().find(|(id, _)| *id == def).map(|(_, path)| path.clone()))
                        .or_else(|| shipped_paths.iter().find(|(id, _)| *id == def).map(|(_, path)| path.clone()))
                };
                // A supertrait is spelled by the path a dependent resolves: the
                // one this image carries it under, or — for a trait the floor
                // declares — the shipped crate's own.
                let bound_path = |bound: busty_store::DefId| -> Option<String> {
                    published_name(bound).or_else(|| match shipped_def(store, preludes, bound) {
                        true => res.item_path_of(store, bound),
                        false => None,
                    })
                };
                match kind {
                    busty_store::def_kind::TRAIT => {
                        publish_declared_trait_methods(index, res, store, &prefix, &path, *def, &published_name);
                        new_traits.push(meta_trait(
                            path.clone(),
                            *def,
                            res.trait_of(*def),
                            res,
                            &published_name,
                            &bound_path,
                            store,
                        ));
                        published.push((*def, path));
                    }
                    busty_store::def_kind::STRUCT
                    | busty_store::def_kind::ENUM
                    | busty_store::def_kind::UNION => match carried.iter().find(|(id, _)| id == def) {
                        // The type walk already wrote this type's record — under its
                        // own module when that module is public, and under this very
                        // re-export path when it is not. An alias is the only record
                        // left to write, and the same path twice is not one.
                        Some((_, at)) => {
                            if *at != path {
                                index.reexports.push(busty_meta::MetaReexport { path, target: at.clone() });
                            }
                        }
                        None => match meta_struct_of(res, *def, &path, &published_name, store) {
                            Some(mut structure) => {
                                // The type's own symbol, exactly as a type declared
                                // in a public module carries it: `TypeId::of::<T>()`
                                // folds a type's identity from this string in both
                                // crates, and a type published through a `pub use`
                                // out of a private module is the same type.
                                structure.symbol = busty_codegen::item_symbol(prefix, *def);
                                published.push((*def, path));
                                new_structs.push(structure);
                            }
                            None => index
                                .opaque
                                .push(busty_meta::MetaOpaque { path, shape: withheld_shape(res, *def) }),
                        },
                    },
                    busty_store::def_kind::ALIAS => {
                        match meta_alias(&*res, store, *def, &path, &published_name) {
                            Some(alias) => index.aliases.push(alias),
                            None => index.opaque.push(busty_meta::MetaOpaque {
                                path,
                                shape: busty_meta::MetaShape::TypeAlias,
                            }),
                        }
                    }
                    busty_store::def_kind::FN => match res.sig(*def).cloned() {
                        Some(sig) => {
                            let params = sig
                                .params
                                .iter()
                                .map(|ty| signature_ty(res, store, *ty, &published_name))
                                .collect::<Option<Vec<_>>>();
                            let ret = signature_ty(res, store, sig.ret, &published_name);
                            match (params, ret) {
                                (Some(params), Some(ret)) => {
                                    let defaults: Vec<Option<Ty>> = res.params(*def).iter().map(|param| param.default).collect();
                                    let mut type_params: Vec<Option<busty_meta::MetaTy>> = Vec::with_capacity(defaults.len());
                                    for default in defaults {
                                        type_params.push(match default {
                                            Some(ty) => signature_ty(res, store, ty, &published_name),
                                            None => None,
                                        });
                                    }
                                    let const_params: Vec<bool> = res.params(*def).iter().map(|param| param.is_const).collect();
                                    new_fns.push(busty_meta::MetaFn {
                                        path,
                                        symbol: busty_codegen::item_symbol(prefix, *def),
                                        type_params,
                                        const_params,
                                        params,
                                        ret,
                                        unsafety: unsafe_def(store, *def),
                                    });
                                }
                                _ => index.opaque.push(busty_meta::MetaOpaque {
                                    path,
                                    shape: withheld_shape(res, *def),
                                }),
                            }
                        }
                        None => index.opaque.push(busty_meta::MetaOpaque { path, shape: withheld_shape(res, *def) }),
                    },
                    busty_store::def_kind::CONST => match res.value_item(*def).cloned() {
                        Some(item) if !item.is_static => {
                            let ty = ty_to_meta(item.ty, &published_name, store);
                            let value = busty_resolve::const_scalar_value(store, res, item.module, &item.value);
                            match (ty, value) {
                                (Some(ty), busty_resolve::ScalarFold::Int(value)) => {
                                    new_consts.push(busty_meta::MetaConst {
                                        path,
                                        ty,
                                        value: busty_meta::MetaConstVal::Int(value),
                                    });
                                }
                                (Some(ty), busty_resolve::ScalarFold::Bool(value)) => {
                                    new_consts.push(busty_meta::MetaConst {
                                        path,
                                        ty,
                                        value: busty_meta::MetaConstVal::Bool(value),
                                    });
                                }
                                (Some(ty), busty_resolve::ScalarFold::Unit) => {
                                    new_consts.push(busty_meta::MetaConst {
                                        path,
                                        ty,
                                        value: busty_meta::MetaConstVal::Unit,
                                    });
                                }
                                _ => index
                                    .opaque
                                    .push(busty_meta::MetaOpaque { path, shape: busty_meta::MetaShape::Unspellable }),
                            }
                        }
                        Some(_) => index.opaque.push(busty_meta::MetaOpaque { path, shape: busty_meta::MetaShape::Static }),
                        None => index.opaque.push(busty_meta::MetaOpaque { path, shape: withheld_shape(res, *def) }),
                    },
                    _ => index.opaque.push(busty_meta::MetaOpaque { path, shape: busty_meta::MetaShape::Unspellable }),
                }
            }
        }
    }
    index.structs.extend(new_structs);
    index.traits.extend(new_traits);
    index.fns.extend(new_fns);
    index.consts.extend(new_consts);
    published
}

/// One carried type's associated constants, inherent and through a carried trait.
///
/// A constant is a value, not a symbol: nothing links it, so the record carries the
/// scalar the dependency folded and a dependent reads it where it names it — in an
/// expression, as a length, in a pattern. Every shape that is not a scalar is
/// withheld **by name** (`unspellable` for a type this image cannot spell,
/// `initialiser` for a value it cannot carry), because the alternative is what a
/// dependent met until now: `E0599 cannot find variant `BOLD` in struct `Effects``,
/// which names a variant the program never had and leaves the reader looking for a
/// misspelling rather than for a feature this build does not have.
fn publish_assoc_consts(
    index: &mut busty_meta::MetaIndex,
    store: &Store,
    res: &busty_resolve::Resolution,
    types: &[(DefId, String)],
    spelled_traits: &[SpelledImpl],
    shipped_paths: &[(DefId, String)],
    diags: &mut Diags,
) {
    for (def, type_path) in types {
        for constant in res.consts.iter() {
            if constant.trait_def.is_some() || !constant.public || constant.self_ty != Ty::Adt(*def) {
                continue;
            }
            let at = format!("{type_path}::{}", constant.name);
            if !constant.impl_params.is_empty() {
                index.opaque.push(busty_meta::MetaOpaque { path: at.clone(), shape: busty_meta::MetaShape::Generic });
                diags.push(busty_diag::Diagnostic::warning(
                    None,
                    Span::DUMMY,
                    format!("the public constant `{at}` is not in this crate's metadata image: its `impl` declares type parameters, and this image carries no generics, so a dependent cannot name it"),
                ));
                continue;
            }
            publish_assoc_const(index, store, types, shipped_paths, &at, type_path, None, constant, diags);
        }
    }
    // A constant an `impl Trait for T` writes is reached through the type with the
    // trait in scope, and it is carried only where both halves of that are: the
    // trait's path (from the same table the method rows use) and the self type's
    // token.
    for SpelledImpl { trait_def, self_ty, trait_path, self_name, .. } in spelled_traits {
        for constant in res.consts.iter() {
            if constant.trait_def != Some(*trait_def) || constant.self_ty != *self_ty || !constant.public {
                continue;
            }
            let at = format!("{self_name}::{}", constant.name);
            if !constant.impl_params.is_empty() {
                index.opaque.push(busty_meta::MetaOpaque { path: at.clone(), shape: busty_meta::MetaShape::Generic });
                continue;
            }
            publish_assoc_const(index, store, types, shipped_paths, &at, self_name, Some(trait_path.clone()), constant, diags);
        }
    }
}

/// One associated constant's record, or the shape that withheld it.
fn publish_assoc_const(
    index: &mut busty_meta::MetaIndex,
    store: &Store,
    types: &[(DefId, String)],
    shipped_paths: &[(DefId, String)],
    at: &str,
    on: &str,
    trait_path: Option<String>,
    constant: &busty_resolve::ConstDef,
    diags: &mut Diags,
) {
    let named = |def: DefId| {
        types
            .iter()
            .find(|(id, _)| *id == def)
            .map(|(_, path)| path.clone())
            .or_else(|| shipped_paths.iter().find(|(id, _)| *id == def).map(|(_, path)| path.clone()))
    };
    let Some(value_ty) = ty_to_meta(constant.ty, &named, store) else {
        index.opaque.push(busty_meta::MetaOpaque { path: at.to_owned(), shape: busty_meta::MetaShape::Unspellable });
        diags.push(busty_diag::Diagnostic::warning(
            None,
            Span::DUMMY,
            format!("the public constant `{at}` is not in this crate's metadata image: its type is not a type this image can spell, so a dependent cannot name it"),
        ));
        return;
    };
    let value = match constant.init {
        busty_resolve::ConstInit::Scalar(busty_resolve::ConstVal::Int(value)) => busty_meta::MetaConstVal::Int(value),
        busty_resolve::ConstInit::Scalar(busty_resolve::ConstVal::Bool(value)) => busty_meta::MetaConstVal::Bool(value),
        // A float and an aggregate have no spelling here: the record carries a
        // scalar value, and a value the reader would have to build is a shape this
        // format does not have. Named, never guessed.
        _ => {
            index.opaque.push(busty_meta::MetaOpaque { path: at.to_owned(), shape: busty_meta::MetaShape::Initialiser });
            diags.push(busty_diag::Diagnostic::warning(
                None,
                Span::DUMMY,
                format!("the public constant `{at}` is not in this crate's metadata image: its initialiser is not a scalar this build folds, and this image carries a value only as a scalar"),
            ));
            return;
        }
    };
    index.assoc_consts.push(busty_meta::MetaAssocConst {
        ty: on.to_owned(),
        trait_path,
        name: constant.name.clone(),
        value_ty,
        value,
    });
}

/// One carried type's inherent methods and associated functions.
///
/// A type is reached through its own name rather than through a module:
/// `Buffer::new` is no entry in any module's value namespace, so the function
/// walk cannot see it however public it is. Each row names the type it hangs from
/// and the symbol this crate emitted for it, and its signature is written
/// receiver-first, the way a call lowers the receiver into argument zero.
///
/// A method that declares type parameters **of its own** is carried with them, the
/// way a free function is: its signature spells each as `param:<pos>`, and the
/// method's own list is what a dependent substitutes into. One shape is left out
/// and said out loud — a method that sits in an `impl` declaring parameters, whose
/// `param:<pos>` would name two lists at once — and one whose signature names a
/// type the image cannot spell.
fn publish_methods(
    index: &mut busty_meta::MetaIndex,
    store: &mut Store,
    res: &mut busty_resolve::Resolution,
    prefix: &str,
    shipped_paths: &[(DefId, String)],
    types: &[(DefId, String)],
    carried: &busty_meta::BodyFile,
    carried_private_methods: &[DefId],
    diags: &mut Diags,
) {
    let template_paths: Vec<(DefId, String)> = types
        .iter()
        .filter_map(|(id, path)| res.instance(*id).map(|row| (row.template, path.clone())))
        .collect();
    let published_name = |def: DefId| {
        types
            .iter()
            .find(|(id, _)| *id == def)
            .map(|(_, path)| path.clone())
            .or_else(|| template_paths.iter().find(|(id, _)| *id == def).map(|(_, path)| path.clone()))
            .or_else(|| shipped_paths.iter().find(|(id, _)| *id == def).map(|(_, path)| path.clone()))
    };
    let mut published_types: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for (def, type_path) in types {
        // One method table per braced path: a template and its instantiation are
        // two defs spelling the same unnameable path, and repeating its rows under
        // both names the wrong def on the dependent's side.
        if !published_types.insert(type_path.as_str()) {
            continue;
        }
        let self_ty = Ty::Adt(*def);
        let private_type = type_path.contains('{');
        // Collected before they are spelled: a signature's spelling borrows the
        // resolver mutably, and the method table is a borrow of it.
        let mut rows: Vec<busty_resolve::Method> = res
            .methods
            .with_head(self_ty)
            .filter(|method| method.trait_def.is_none() && (private_type || matches!(method.vis, busty_syntax::Vis::Public)))
            .cloned()
            .collect();
        // A method declared in a generic inherent `impl` (`impl<R> Deserializer<R>`)
        // is keyed by the impl's open self type, not the template head, so the
        // head lookup above misses it. Its impl parameters become the method's
        // carried type parameters.
        for method in res.methods.iter() {
            if method.trait_def.is_none()
                && (private_type || matches!(method.vis, busty_syntax::Vis::Public))
                && !res.params(method.impl_def).is_empty()
                && !rows.iter().any(|seen| seen.def == method.def)
                && match method.self_ty {
                    Ty::Adt(head) => res.template_of(head) == *def,
                    Ty::Ref { def: head, .. } => res.template_of(head) == *def,
                    Ty::App(id) => res.apps.get(id as usize).is_some_and(|(head, _)| res.template_of(*head) == *def),
                    Ty::RefTo { pointee, .. } => store.pointee_of(pointee).is_some_and(|inner| match inner {
                        Ty::Adt(head) => res.template_of(head) == *def,
                        Ty::App(id) => res.apps.get(id as usize).is_some_and(|(head, _)| res.template_of(*head) == *def),
                        _ => false,
                    }),
                    _ => false,
                }
            {
                rows.push(method.clone());
            }
        }
        if private_type {
            let self_name = store.def_name(*def).map(str::to_owned);
            for method in res.methods.iter() {
                if method.trait_def.is_some() || rows.iter().any(|seen| seen.def == method.def) {
                    continue;
                }
                let Ty::Adt(head_def) = method.self_ty else { continue };
                if store.def_name(head_def).map(str::to_owned) == self_name {
                    rows.push(method.clone());
                }
            }
        }
        for extra in carried_private_methods {
            if rows.iter().any(|seen| seen.def == *extra) {
                continue;
            }
            if let Some(method) = res.methods.by_def(*extra).filter(|method| method.trait_def.is_none()) {
                let head = match method.self_ty {
                    Ty::Adt(def) | Ty::Ref { def, .. } => res.template_of(def),
                    _ => *extra,
                };
                if head == *def {
                    rows.push(method.clone());
                }
            }
        }
        for method in rows {
            // A method in an `impl` that declares its own parameters stays out: its
            // signature names both lists as `param:<pos>`, and one argument list
            // cannot fill two. A method that declares parameters *itself* is
            // published with them, the way a free function is.
            let impl_params = res.params(method.impl_def).len();
            if impl_params > 0 && res.params(method.def).len() > impl_params && !private_type {
                let item_path = format!("{type_path}::{}", method.name);
                diags.push(busty_diag::Diagnostic::warning(
                    None,
                    Span::DUMMY,
                    format!(
                        "the public method `{item_path}` is not in this crate's metadata image: its `impl` and the method itself both declare type parameters, and this image spells one list, so a dependent cannot call it"
                    ),
                ));
                index.opaque.push(busty_meta::MetaOpaque { path: item_path, shape: busty_meta::MetaShape::GenericImpl });
                continue;
            }
            let item_path = format!("{type_path}::{}", method.name);
            let declared = match res.params(method.def).len() <= impl_params {
                true => res.params(method.impl_def),
                false => res.params(method.def),
            };
            let own_params: Vec<Option<busty_meta::MetaTy>> = vec![None; declared.len()];
            let own_bounds: Vec<Vec<busty_meta::MetaBound>> = declared
                .iter()
                .map(|param| {
                    let mut list: Vec<busty_meta::MetaBound> = param
                        .bounds
                        .iter()
                        .filter_map(|&trait_def| {
                            let path = published_name(trait_def).or_else(|| res.item_path_of(store, trait_def))?;
                            let args = param
                                .applied
                                .iter()
                                .find(|(def, _)| *def == trait_def)
                                .map(|(_, args)| args.iter().filter_map(|ty| ty_to_meta(*ty, &published_name, store)).collect::<Vec<_>>());
                            let bindings = param
                                .assoc
                                .iter()
                                .filter(|bound| bound.trait_def == trait_def)
                                .filter_map(|bound| ty_to_meta(bound.ty, &published_name, store).map(|ty| (bound.name.clone(), ty)))
                                .collect::<Vec<_>>();
                            let args = match bindings.is_empty() {
                                true => args,
                                false => args.or(Some(Vec::new())),
                            };
                            Some(busty_meta::MetaBound { path, args, bindings })
                        })
                        .collect();
                    if param.markers.iter().any(|marker| marker == "?Sized") {
                        list.push(busty_meta::MetaBound { path: "?Sized".to_owned(), args: None, bindings: Vec::new() });
                    }
                    list
                })
                .collect();
            let own_calls: Vec<Option<busty_meta::MetaCall>> = declared
                .iter()
                .map(|param| {
                    param.call.as_ref().and_then(|call| {
                        let params = call
                            .sig
                            .params
                            .iter()
                            .map(|ty| stored_ty_to_meta(res, store, *ty, &published_name))
                            .collect::<Option<Vec<_>>>()?;
                        let ret = stored_ty_to_meta(res, store, call.sig.ret, &published_name)?;
                        let kind = match call.kind {
                            busty_store::CallKind::Fn => "Fn",
                            busty_store::CallKind::FnMut => "FnMut",
                            busty_store::CallKind::FnOnce => "FnOnce",
                        };
                        Some(busty_meta::MetaCall { kind: kind.to_owned(), params, ret })
                    })
                })
                .collect();
            // A generic method is published only when its body crossed: a row
            // without a body would let a dependent write the call and fail at the
            // instantiation, which is a refusal about the wrong layer. Withheld by
            // name instead, with the writer's own reason — `a body that ends in a
            // branch` is the statement that stopped it, and `generic` is not.
            let symbol = busty_codegen::item_symbol(&prefix, method.def);
            let mut key = busty_resolve::carried_key(&item_path, &symbol);
            if !own_params.is_empty() && carried.body(&key).is_none() {
                // An instance type's path is the braced one the body spells; the
                // body was filed under the template's own path, which shares the
                // method symbol. Find it by that symbol when the two paths differ.
                if let Some(found) = carried
                    .bodies
                    .iter()
                    .find(|body| body.path.rsplit_once('#').is_some_and(|(_, seen)| seen == symbol))
                {
                    key = found.path.clone();
                }
            }
            if !own_params.is_empty() && carried.body(&key).is_none() {
                withhold_generic_method(index, carried, &item_path, &key, diags);
                continue;
            }
            let written = method.sig.params.iter().map(|ty| signature_ty(res, store, *ty, &published_name)).collect::<Option<Vec<_>>>();
            let (Some(params), Some(ret)) = (written, signature_ty(res, store, method.sig.ret, &published_name)) else {
                index.opaque.push(busty_meta::MetaOpaque {
                    path: item_path.clone(),
                    shape: busty_meta::MetaShape::Unspellable,
                });
                diags.push(busty_diag::Diagnostic::warning(
                    None,
                    Span::DUMMY,
                    format!(
                        "the public method `{item_path}` is not in this crate's metadata image: a parameter's or the return type is not a type this image can spell, so a dependent cannot call it"
                    ),
                ));
                continue;
            };
            index.methods.push(busty_meta::MetaMethod {
                ty: type_path.clone(),
                name: method.name.clone(),
                symbol: busty_codegen::item_symbol(prefix, method.def),
                type_params: own_params,
                bounds: own_bounds,
                calls: own_calls,
                receiver: match method.receiver {
                    Some(busty_syntax::ReceiverKind::Value) => busty_meta::MetaReceiver::Value,
                    Some(busty_syntax::ReceiverKind::Ref) => busty_meta::MetaReceiver::Ref,
                    Some(busty_syntax::ReceiverKind::MutRef) => busty_meta::MetaReceiver::MutRef,
                    None => busty_meta::MetaReceiver::None,
                },
                params,
                ret,
                unsafety: unsafe_def(store, method.def),
            });
        }
    }
}

/// One struct or enum as the image spells it, under `path`. `None` is a type with
/// a field the image cannot spell: the caller withholds it by name rather than
/// writing down a shape the reader could not build.
fn meta_struct_of<F: Fn(DefId) -> Option<String>>(
    res: &busty_resolve::Resolution,
    def: DefId,
    path: &str,
    adt_name: &F,
    store: &Store,
) -> Option<busty_meta::MetaStruct> {
    meta_struct_beneath(res, def, path, adt_name, store, false)
}

/// Whether a spelled field type names an architecture vector type that a
/// dependent without `core::arch` spliced cannot resolve. A private field of
/// one is carried by its layout instead, like every other unspellable private
/// field.
fn meta_names_arch(ty: &busty_meta::MetaTy) -> bool {
    use busty_meta::MetaTy;
    match ty {
        MetaTy::Adt(path) => path.starts_with("core::arch::") || path.starts_with("std::arch::"),
        MetaTy::App { path, args } => {
            path.starts_with("core::arch::") || path.starts_with("std::arch::") || args.iter().any(meta_names_arch)
        }
        MetaTy::Ref { path, .. } => path.starts_with("core::arch::") || path.starts_with("std::arch::"),
        MetaTy::Option { elem } | MetaTy::Vec { elem } | MetaTy::Slice { elem, .. } | MetaTy::Array { elem, .. } | MetaTy::ArrayParam { elem, .. } | MetaTy::Ptr { pointee: elem, .. } => meta_names_arch(elem),
        MetaTy::Result { ok, err } => meta_names_arch(ok) || meta_names_arch(err),
        MetaTy::Tuple { elems } => elems.iter().any(meta_names_arch),
        _ => false,
    }
}

/// The same record, for a type the image publishes **for dispatch only** — the
/// braced path a carried body names.
///
/// Such a type is unnameable in source, so no dependent can read a field of it, and
/// a payload this image cannot spell is carried as its layout instead of refusing
/// the record. That is what an **enum variant's** payload needs: a variant field
/// inherits the enum's visibility, so the public-surface rule above would refuse
/// `proc_macro2`'s `wrapper::TokenStream` — `enum { Compiler(proc_macro::TokenStream),
/// Fallback(fallback::TokenStream) }` — and a body that dispatches on it then had no
/// record to dispatch through.
fn meta_struct_beneath<F: Fn(DefId) -> Option<String>>(
    res: &busty_resolve::Resolution,
    def: DefId,
    path: &str,
    adt_name: &F,
    store: &Store,
    dispatch_only: bool,
) -> Option<busty_meta::MetaStruct> {
    let adt = res.adt(def)?;
    let template = res.instance(def).map(|row| row.template).unwrap_or(def);
    let mut structure = busty_meta::MetaStruct {
        path: path.to_owned(),
        symbol: String::new(),
        // The parameters the declaration writes, in order — a lifetime is an
        // entry like any other because it occupies an argument position, and a
        // default the image cannot spell is written as none so that a use omitting
        // it is `E0107` rather than a substitution of a type the image invented.
        // An instantiation clone has no parameter row of its own: it inherits the
        // declaration's from the template it was made from.
        params: res
            .params(template)
            .iter()
            .map(|param| busty_meta::MetaParam {
                default: param.default.and_then(|ty| ty_to_meta(ty, adt_name, store)),
                is_const: param.is_const,
            })
            .collect(),
        kind: match adt.kind {
            busty_store::AdtKind::Struct => busty_meta::MetaKind::Struct,
            busty_store::AdtKind::Enum => busty_meta::MetaKind::Enum,
            // A union crosses as its own record kind. It was dropped for the
            // reason it has to be carried: its readers need "every field at
            // offset 0" and the rule that reading one is unsafe, and a dependent
            // that read it as a struct would do neither. The kind is what says
            // both — `AdtKind` carries them on this build's side already — and a
            // record that was written for no kind at all left a dependent with
            // `cannot find type` about a type the crate exports.
            busty_store::AdtKind::Union => busty_meta::MetaKind::Union,
        },
        // The layout attributes the declaration wrote, which a dependent's
        // `layout_of` reads before it places a single field: without them a
        // `#[repr(align(16))]` type was refused outright and a `#[repr(C)]` one
        // was reordered by its dependent.
        repr: busty_meta::MetaRepr { c_order: adt.c_order, transparent: adt.transparent, align: adt.align },
        non_exhaustive: adt.non_exhaustive,
        variants: Vec::new(),
    };
    for variant in &adt.variants {
        let mut fields: Vec<busty_meta::MetaField> = Vec::new();
        for field in &variant.fields {
            let public = matches!(field.vis, busty_store::FieldVis::Public);
            // A private field's *type* is not something a dependent may write —
            // it may not read the field, nor construct one — so a type this image
            // cannot spell is carried as the layout it gives the struct. A public
            // field is a different question and still withholds the type: a
            // dependent could have written that name, and answering it with a
            // shape that has no name would be an answer to something else.
            let spelled = ty_to_meta(field.ty, adt_name, store)
                .or_else(|| stored_ty_to_meta(res, store, field.ty, adt_name));
            let ty = match spelled {
                Some(ty) if !public && meta_names_arch(&ty) => busty_meta::MetaTy::Opaque {
                    size: busty_store::size_of(field.ty, &res.layouts, &store.tuples, &store.pointees),
                    align: busty_store::align_of(field.ty, &res.layouts, &store.tuples, &store.pointees),
                },
                Some(ty) => ty,
                None if !public || dispatch_only => busty_meta::MetaTy::Opaque {
                    size: busty_store::size_of(field.ty, &res.layouts, &store.tuples, &store.pointees),
                    align: busty_store::align_of(field.ty, &res.layouts, &store.tuples, &store.pointees),
                },
                None => return None,
            };
            fields.push(busty_meta::MetaField { name: field.name.clone().unwrap_or_default(), ty, public });
        }
        structure.variants.push(busty_meta::MetaVariant {
            name: variant.name.clone(),
            tuple: variant.tuple,
            named: variant.named,
            fields,
            // The tag value the declaration gives this variant — written or
            // implied. A dependent that reads `E::B as i64` reads this number, and
            // one that counts from its own order is right only until a preceding
            // variant is written explicitly.
            discriminant: variant.value,
        });
    }
    Some(structure)
}

/// One type as this compiler's metadata image spells it. `None` is a type the
/// image has no spelling for — a closure, a generic, a function pointer — which
/// is a function kept out of the public surface rather than written down wrong.
/// Spell one type a public signature names.
///
/// Two spellings [`ty_to_meta`] cannot give on its own, and both sit on the same
/// path — a trait method's answer:
///
/// - an **associated type** — `fn to_kebab_case(&self) -> Self::Owned` — is the
///   impl's own binding where the floor answers it: `<str as ToOwned>::Owned` is
///   `String`. A projection nothing answers keeps the method out of the image
///   rather than writing a type it guessed.
/// - the floor's **`Result<A, B>`**: the one generic application this image
///   names, and it has to be written with its arguments. As an `Adt` path it
///   would lose them (a bare `Result` is a type that takes two), and every
///   dependency's `impl FromStr` returns one — `FromStr::from_str` is
///   `Result<Self, Self::Err>` — so without this spelling the row is dropped and
///   a dependent's `"4".parse()` silently takes the *integer* parse instead.
fn signature_ty(
    res: &mut busty_resolve::Resolution,
    store: &mut Store,
    ty: Ty,
    adt_name: &impl Fn(DefId) -> Option<String>,
) -> Option<busty_meta::MetaTy> {
    spell_signature_ty(res, store, ty, adt_name, 0)
}

/// A trait declaration's method signature, read without normalising projections:
/// a declaration's `Self::Error` has no impl to bind it and crosses as the
/// projection itself so a dependent can resolve it at each implementing type.
fn declaration_ty(
    res: &busty_resolve::Resolution,
    store: &Store,
    ty: Ty,
    adt_name: &impl Fn(DefId) -> Option<String>,
    depth: u32,
) -> Option<busty_meta::MetaTy> {
    if depth > 8 {
        return None;
    }
    if let Ty::Assoc(id) = ty {
        let row = res.projection_row(id)?;
        let name = store.get_str(row.name)?.to_owned();
        let trait_path = res.public_trait_path(store, row.trait_def)?;
        let self_ty = declaration_ty(res, store, row.self_ty, adt_name, depth + 1)?;
        return Some(busty_meta::MetaTy::Assoc { self_ty: Box::new(self_ty), trait_path, name });
    }
    match result_operands(res, store, ty) {
        Some((ok, err)) => Some(busty_meta::MetaTy::Result {
            ok: Box::new(declaration_ty(res, store, ok, adt_name, depth + 1)?),
            err: Box::new(declaration_ty(res, store, err, adt_name, depth + 1)?),
        }),
        None => match ty {
            Ty::OptRef { elem, mutable, raw } => Some(busty_meta::MetaTy::Option {
                elem: Box::new(declaration_ty(res, store, Ty::optref_payload(elem, mutable, raw), adt_name, depth + 1)?),
            }),
            Ty::Option { elem } => Some(busty_meta::MetaTy::Option {
                elem: Box::new(declaration_ty(res, store, elem.ty(store), adt_name, depth + 1)?),
            }),
            Ty::Tuple(index) => {
                let elems = store.tuples.get(index as usize)?;
                let elems = elems
                    .iter()
                    .map(|member| declaration_ty(res, store, *member, adt_name, depth + 1))
                    .collect::<Option<Vec<_>>>()?;
                Some(busty_meta::MetaTy::Tuple { elems })
            }
            Ty::Vec { elem } => Some(busty_meta::MetaTy::Vec {
                elem: Box::new(declaration_ty(res, store, elem.ty(store), adt_name, depth + 1)?),
            }),
            Ty::Slice { elem, mutable, raw: false } => Some(busty_meta::MetaTy::Slice {
                elem: Box::new(declaration_ty(res, store, elem.ty(store), adt_name, depth + 1)?),
                mutable,
            }),
            Ty::Array { elem, len } => Some(busty_meta::MetaTy::Array {
                elem: Box::new(declaration_ty(res, store, elem.ty(store), adt_name, depth + 1)?),
                len,
            }),
            Ty::RawPtr { elem, mutable } => Some(busty_meta::MetaTy::Ptr {
                mutable,
                pointee: Box::new(declaration_ty(res, store, elem.ty(store), adt_name, depth + 1)?),
            }),
            Ty::ParamRef { index, mutable } => Some(busty_meta::MetaTy::Ref { path: format!("param:{index}"), mutable }),
            Ty::RefTo { pointee, mutable } => {
                let inner = *store.pointees.get(pointee as usize)?;
                let spelled = declaration_ty(res, store, inner, adt_name, depth + 1)?;
                match spelled {
                    busty_meta::MetaTy::Adt(_) => None,
                    other => Some(busty_meta::MetaTy::Ref { path: other.encode(), mutable }),
                }
            }
            _ => stored_ty_to_meta(res, store, ty, adt_name),
        },
    }
}

/// A **stored** type as the image spells it: the type an alias's right-hand side
/// names, and a parameter's default, both of which the declaration settled
/// before the image is written.
///
/// [`ty_to_meta`] plus the one generic application the image names — the floor's
/// `Result<A, B>`, whose instantiation is a def `drop_pass_tables` freed, which
/// is why the operands come from `result_instances`. It is the spelling
/// [`signature_ty`] gives a signature without its associated-type arm, which is
/// a *signature* rule: a right-hand side was written by the declaration, and
/// nothing projects into it.
#[inline(never)]
fn stored_ty_to_meta(
    res: &busty_resolve::Resolution,
    store: &Store,
    ty: Ty,
    adt_name: &dyn Fn(DefId) -> Option<String>,
) -> Option<busty_meta::MetaTy> {
    match result_operands(res, store, ty) {
        Some((ok, err)) => Some(busty_meta::MetaTy::Result {
            ok: Box::new(stored_ty_to_meta(res, store, ok, adt_name)?),
            err: Box::new(stored_ty_to_meta(res, store, err, adt_name)?),
        }),
        // The same spelling one container down: `Option<Result<char, &OsStr>>`
        // is `ShortFlags::next_flag`'s return, and the old leaf path asked
        // `ty_to_meta` for the element, which has no spelling for a Result.
        None => match ty {
            Ty::OptRef { elem, mutable, raw } => Some(busty_meta::MetaTy::Option {
                elem: Box::new(stored_ty_to_meta(res, store, Ty::optref_payload(elem, mutable, raw), adt_name)?),
            }),
            Ty::Option { elem } => Some(busty_meta::MetaTy::Option {
                elem: Box::new(stored_ty_to_meta(res, store, elem.ty(store), adt_name)?),
            }),
            Ty::Tuple(index) => {
                let elems = store.tuples.get(index as usize)?;
                let elems = elems
                    .iter()
                    .map(|member| stored_ty_to_meta(res, store, *member, adt_name))
                    .collect::<Option<Vec<_>>>()?;
                Some(busty_meta::MetaTy::Tuple { elems })
            }
            Ty::Vec { elem } => Some(busty_meta::MetaTy::Vec {
                elem: Box::new(stored_ty_to_meta(res, store, elem.ty(store), adt_name)?),
            }),
            Ty::Slice { elem, mutable, raw: false } => Some(busty_meta::MetaTy::Slice {
                elem: Box::new(stored_ty_to_meta(res, store, elem.ty(store), adt_name)?),
                mutable,
            }),
            Ty::Array { elem, len } => Some(busty_meta::MetaTy::Array {
                elem: Box::new(stored_ty_to_meta(res, store, elem.ty(store), adt_name)?),
                len,
            }),
            Ty::ArrayParam { elem, param } => Some(busty_meta::MetaTy::ArrayParam {
                elem: Box::new(stored_ty_to_meta(res, store, elem.ty(store), adt_name)?),
                param,
            }),
            Ty::RawPtr { elem, mutable } => Some(busty_meta::MetaTy::Ptr {
                mutable,
                pointee: Box::new(stored_ty_to_meta(res, store, elem.ty(store), adt_name)?),
            }),
            Ty::Ref { def, mutable } => {
                let inner = match adt_name(def) {
                    Some(path) if res.params(def).is_empty() && res.instance(def).is_none() => busty_meta::MetaTy::Adt(path),
                    _ => stored_ty_to_meta(res, store, Ty::Adt(def), adt_name)?,
                };
                Some(busty_meta::MetaTy::Ref { path: inner.encode(), mutable })
            }
            Ty::AppRef { app, mutable } => {
                let (def, args) = res.apps.get(app as usize)?.clone();
                let path = adt_name(def)?;
                let args = args
                    .iter()
                    .map(|arg| stored_ty_to_meta(res, store, *arg, adt_name))
                    .collect::<Option<Vec<_>>>()?;
                let inner = busty_meta::MetaTy::App { path, args };
                Some(busty_meta::MetaTy::Ref { path: inner.encode(), mutable })
            }
            Ty::RefTo { pointee, mutable } => {
                let inner = store.pointee_of(pointee)?;
                let inner = stored_ty_to_meta(res, store, inner, adt_name)?;
                Some(busty_meta::MetaTy::Ref { path: inner.encode(), mutable })
            }
            Ty::Assoc(id) => {
                let row = res.projection_row(id)?;
                let name = store.get_str(row.name)?.to_owned();
                let trait_path = res.public_trait_path(store, row.trait_def)?;
                let self_ty = stored_ty_to_meta(res, store, row.self_ty, adt_name)?;
                Some(busty_meta::MetaTy::Assoc { self_ty: Box::new(self_ty), trait_path, name })
            }
            Ty::App(app) => {
                let (def, args) = res.apps.get(app as usize)?.clone();
                let path = adt_name(def)?;
                let args = args
                    .iter()
                    .map(|arg| stored_ty_to_meta(res, store, *arg, adt_name))
                    .collect::<Option<Vec<_>>>()?;
                Some(busty_meta::MetaTy::App { path, args })
            }
            Ty::Adt(def) => {
                let template_params = res.params(def).len();
                if res.instance(def).is_none() && res.floor_instance(def).is_none() && template_params > 0 {
                    let path = adt_name(def).or_else(|| res.item_path_of(store, def))?;
                    let args = (0..template_params as u32).map(busty_meta::MetaTy::Param).collect();
                    return Some(busty_meta::MetaTy::App { path, args });
                }
                match adt_name(def) {
                    Some(path) => Some(busty_meta::MetaTy::Adt(path)),
                    None => {
                        let (template, args) = match res.instance(def) {
                            Some(row) => (row.template, row.args.to_vec()),
                            None => res.floor_instance(def)?,
                        };
                        let path = adt_name(template)?;
                        let args = args
                            .iter()
                            .map(|arg| stored_ty_to_meta(res, store, *arg, adt_name))
                            .collect::<Option<Vec<_>>>()?;
                        Some(busty_meta::MetaTy::App { path, args })
                    }
                }
            }
            _ => ty_to_meta(ty, adt_name, store),
        },
    }
}

/// One public `type` alias as the record a dependent expands, or `None` when the
/// image cannot spell its right-hand side — the caller withholds the name, the
/// policy a type whose field the image cannot spell already gets.
fn meta_alias(
    res: &busty_resolve::Resolution,
    store: &Store,
    def: DefId,
    path: &str,
    adt_name: &impl Fn(DefId) -> Option<String>,
) -> Option<busty_meta::MetaAlias> {
    let rhs = stored_ty_to_meta(res, store, res.aliases.get(def)?.rhs, adt_name)?;
    // A default the image cannot spell is written as none, as it is on a
    // `struct`: a use that omits the argument is then `E0107` rather than a
    // substitution of a type the image invented.
    let params = res
        .params(def)
        .iter()
        .map(|param| param.default.and_then(|ty| ty_to_meta(ty, adt_name, store)))
        .collect();
    Some(busty_meta::MetaAlias { path: path.to_owned(), params, rhs })
}

/// [`signature_ty`]'s recursion. The bound is not a type's depth but an
/// associated type's: `type Item = Self::Item` written in an impl is a binding
/// that answers itself, and a walk without a stop would not return.
fn spell_signature_ty(
    res: &mut busty_resolve::Resolution,
    store: &mut Store,
    ty: Ty,
    adt_name: &impl Fn(DefId) -> Option<String>,
    depth: u32,
) -> Option<busty_meta::MetaTy> {
    if depth > 8 {
        return None;
    }
    let ty = res.opaque_resolved(ty);
    if matches!(ty, Ty::Adt(def) if res.is_cow_str_instance(def)) {
        return Some(busty_meta::MetaTy::CowStr);
    }
    if let Some(cow) = res.builtins.cow {
        if let Some((template, args)) = res.decompose(ty) {
            if template == cow && args.len() == 1 && args[0].is_text() {
                return Some(busty_meta::MetaTy::CowStr);
            }
        }
    }
    match ty {
        Ty::Assoc(id) => {
            let row = res.projection_row(id)?;
            let name = store.get_str(row.name)?.to_owned();
            let bound = res.assoc_bindings(store, row.self_ty, Some(row.trait_def), &name);
            match bound.as_slice() {
                [one] => spell_signature_ty(res, store, *one, adt_name, depth + 1),
                _ => {
                    // An unbound projection — `D::Error` for a method's own `D:
                    // Deserializer<'de>` — crosses as the projection itself.
                    let trait_path = res.public_trait_path(store, row.trait_def)?;
                    let self_ty = spell_signature_ty(res, store, row.self_ty, adt_name, depth + 1)?;
                    Some(busty_meta::MetaTy::Assoc { self_ty: Box::new(self_ty), trait_path, name })
                }
            }
        }
        // `&mut Self::Buffer` is a borrowed projection: normalise the projection
        // to the binding type before spelling the reference.
        Ty::AssocRef { .. } => {
            let resolved = res.subst_ty(store, ty, &[]).filter(|resolved| *resolved != ty)?;
            spell_signature_ty(res, store, resolved, adt_name, depth + 1)
        }
        Ty::Ref { def, mutable } => {
            let inner = spell_signature_ty(res, store, Ty::Adt(def), adt_name, depth + 1)?;
            Some(busty_meta::MetaTy::Ref { path: inner.encode(), mutable })
        }
        ty => match result_operands(res, store, ty) {
            Some((ok, err)) => Some(busty_meta::MetaTy::Result {
                ok: Box::new(spell_signature_ty(res, store, ok, adt_name, depth + 1)?),
                err: Box::new(spell_signature_ty(res, store, err, adt_name, depth + 1)?),
            }),
            None => match ty {
                Ty::OptRef { elem, mutable, raw } => Some(busty_meta::MetaTy::Option {
                    elem: Box::new(spell_signature_ty(res, store, Ty::optref_payload(elem, mutable, raw), adt_name, depth + 1)?),
                }),
                Ty::Option { elem } => Some(busty_meta::MetaTy::Option {
                    elem: Box::new(spell_signature_ty(res, store, elem.ty(store), adt_name, depth + 1)?),
                }),
                Ty::Tuple(index) => {
                    let members: Vec<Ty> = store.tuples.get(index as usize)?.to_vec();
                    let elems = members
                        .iter()
                        .map(|member| spell_signature_ty(res, store, *member, adt_name, depth + 1))
                        .collect::<Option<Vec<_>>>()?;
                    Some(busty_meta::MetaTy::Tuple { elems })
                }
                Ty::Vec { elem } => Some(busty_meta::MetaTy::Vec {
                    elem: Box::new(spell_signature_ty(res, store, elem.ty(store), adt_name, depth + 1)?),
                }),
                Ty::Slice { elem, mutable, raw: false } => Some(busty_meta::MetaTy::Slice {
                    elem: Box::new(spell_signature_ty(res, store, elem.ty(store), adt_name, depth + 1)?),
                    mutable,
                }),
                Ty::Array { elem, len } => Some(busty_meta::MetaTy::Array {
                    elem: Box::new(spell_signature_ty(res, store, elem.ty(store), adt_name, depth + 1)?),
                    len,
                }),
                Ty::ArrayParam { elem, param } => Some(busty_meta::MetaTy::ArrayParam {
                    elem: Box::new(spell_signature_ty(res, store, elem.ty(store), adt_name, depth + 1)?),
                    param,
                }),
                Ty::RawPtr { elem, mutable } => Some(busty_meta::MetaTy::Ptr {
                    mutable,
                    pointee: Box::new(spell_signature_ty(res, store, elem.ty(store), adt_name, depth + 1)?),
                }),
                Ty::Adt(def) => match adt_name(def) {
                    Some(path) => Some(busty_meta::MetaTy::Adt(path)),
                    None => {
                        if let Some(path) = res.publishable_path(store, def).filter(|path| path.contains('{')) {
                            return Some(busty_meta::MetaTy::Adt(path));
                        }
                        let (template, args) = match res.instance(def) {
                            Some(row) => (row.template, row.args.to_vec()),
                            None => res.floor_instance(def)?,
                        };
                        let path = adt_name(template)?;
                        let args = args
                            .iter()
                            .map(|arg| spell_signature_ty(res, store, *arg, adt_name, depth + 1))
                            .collect::<Option<Vec<_>>>()?;
                        Some(busty_meta::MetaTy::App { path, args })
                    }
                },
                Ty::RefTo { pointee, mutable } => {
                    let inner = *store.pointees.get(pointee as usize)?;
                    let spelled = spell_signature_ty(res, store, inner, adt_name, depth + 1)?;
                    Some(busty_meta::MetaTy::Ref { path: spelled.encode(), mutable })
                }
                Ty::App(app) => {
                    let (def, args) = res.apps.get(app as usize)?.clone();
                    let path = adt_name(def)?;
                    let args = args.iter().map(|arg| spell_signature_ty(res, store, *arg, adt_name, depth + 1)).collect::<Option<Vec<_>>>()?;
                    Some(busty_meta::MetaTy::App { path, args })
                }
                Ty::FnPtr(row) => {
                    let sig = store.fn_ptrs.get(row as usize)?.clone();
                    let params = sig.params.iter().map(|param| spell_signature_ty(res, store, *param, adt_name, depth + 1)).collect::<Option<Vec<_>>>()?;
                    let ret = spell_signature_ty(res, store, sig.ret, adt_name, depth + 1)?;
                    Some(busty_meta::MetaTy::FnPtr { params, ret: Box::new(ret), unsafety: sig.unsafety })
                }
                _ => ty_to_meta(ty, adt_name, store),
            },
        },
    }
}

/// The two arguments of a `Result<A, B>` this crate instantiated, and nothing for
/// any other type.
///
/// Two spellings ask the same question, because the answer moves: an open
/// application still decomposes (`Pair<u8>` written in a signature the checker
/// has not finished), while a *concrete* instantiation is a def whose row the
/// item pass freed by the time this writer runs — `result_instances` is what
/// survives it.
fn result_operands(res: &busty_resolve::Resolution, store: &Store, ty: Ty) -> Option<(Ty, Ty)> {
    let result = store.prelude?.result;
    if let Some((template, args)) = res.decompose(ty) {
        if template == result && args.len() == 2 {
            return Some((args[0], args[1]));
        }
    }
    match ty {
        Ty::Adt(def) => res.result_instance(def).filter(|(template, ..)| *template == result).map(|(_, ok, err)| (ok, err)),
        _ => None,
    }
}

pub(crate) fn ty_to_meta_public(
    ty: Ty,
    adt_name: &dyn Fn(DefId) -> Option<String>,
    store: &Store,
) -> Option<busty_meta::MetaTy> {
    ty_to_meta(ty, adt_name, store)
}

pub(crate) fn ty_to_meta_with_res(
    ty: Ty,
    res: &busty_resolve::Resolution,
    adt_name: &dyn Fn(DefId) -> Option<String>,
    store: &Store,
) -> Option<busty_meta::MetaTy> {
    if let Some((ok, err)) = result_operands(res, store, ty) {
        let ok = ty_to_meta_with_res(ok, res, adt_name, store)?;
        let err = ty_to_meta_with_res(err, res, adt_name, store)?;
        return Some(busty_meta::MetaTy::Result { ok: Box::new(ok), err: Box::new(err) });
    }
    match ty {
        Ty::App(app) => {
            let (def, args) = res.apps.get(app as usize)?;
            let path = adt_name(*def)?;
            let args = args
                .iter()
                .map(|arg| ty_to_meta_with_res(*arg, res, adt_name, store))
                .collect::<Option<Vec<_>>>()?;
            Some(busty_meta::MetaTy::App { path, args })
        }
        Ty::FnPtr(row) => {
            let sig = store.fn_ptrs.get(row as usize)?.clone();
            let params = sig
                .params
                .iter()
                .map(|param| ty_to_meta_with_res(*param, res, adt_name, store))
                .collect::<Option<Vec<_>>>()?;
            let ret = ty_to_meta_with_res(sig.ret, res, adt_name, store)?;
            Some(busty_meta::MetaTy::FnPtr { params, ret: Box::new(ret), unsafety: sig.unsafety })
        }
        Ty::RefTo { pointee, mutable } => {
            let inner = *store.pointees.get(pointee as usize)?;
            let spelled = ty_to_meta_with_res(inner, res, adt_name, store)?;
            Some(busty_meta::MetaTy::Ref { path: spelled.encode(), mutable })
        }
        Ty::Adt(def) => match adt_name(def) {
            Some(path) => Some(busty_meta::MetaTy::Adt(path)),
            None => {
                let (template, args) = match res.instance(def) {
                    Some(row) => (row.template, row.args.to_vec()),
                    None => res.floor_instance(def)?,
                };
                let path = adt_name(template)?;
                let args = args
                    .iter()
                    .map(|arg| ty_to_meta_with_res(*arg, res, adt_name, store))
                    .collect::<Option<Vec<_>>>()?;
                Some(busty_meta::MetaTy::App { path, args })
            }
        },
        other => ty_to_meta_public(other, adt_name, store),
    }
}

fn ty_to_meta(
    ty: Ty,
    adt_name: &dyn Fn(DefId) -> Option<String>,
    store: &Store,
) -> Option<busty_meta::MetaTy> {
    use busty_meta::MetaTy;
    let elem = |ty: ElemTy| -> Option<MetaTy> {
        match ty {
            ElemTy::Bool => Some(MetaTy::Bool),
            ElemTy::Char => Some(MetaTy::Char),
            // `()` has the image's spelling for it, the same one the type has.
            ElemTy::Unit => Some(MetaTy::Unit),
            ElemTy::Int(int) => Some(MetaTy::Primitive(int.name().to_owned())),
            ElemTy::Float(float) => Some(MetaTy::Primitive(float.name().to_owned())),
            ElemTy::Adt(def) => adt_name(def).map(MetaTy::Adt),
            ElemTy::Ref { def, mutable } => adt_name(def).map(|path| MetaTy::Ref { path, mutable }),
            ElemTy::Str => Some(MetaTy::Str),
            ElemTy::String => Some(MetaTy::String),
            // A byte-slice payload is written as the slice it is, so a cross-crate
            // `Option<&[u8]>` records as one rather than as an `Option<&str>`.
            ElemTy::Bytes => Some(MetaTy::Slice {
                elem: Box::new(MetaTy::Primitive("u8".to_owned())),
                mutable: false,
            }),
            // A slice payload of any other element is the slice type its row
            // names, so `Option<&[Str]>` crosses as the slice it is.
            ElemTy::Slice(id) => ty_to_meta(*store.pointees.get(id as usize)?, adt_name, store),
            // A boxed payload spells the container path and its argument, the
            // same spelling `Ty::Box` already writes for a signature.
            ElemTy::Box(row) => ty_to_meta(Ty::Box(row), adt_name, store),
            ElemTy::IntVar(_) | ElemTy::FloatVar(_) | ElemTy::GenVar(_) => None,
            // The image has no spelling for a tuple; a signature that names one is
            // kept out of the public surface rather than written down wrong.
            ElemTy::Tuple(index) => {
                let elems = store.tuples.get(index as usize)?;
                let mut spelled = Vec::with_capacity(elems.len());
                for member in elems {
                    spelled.push(ty_to_meta(*member, adt_name, store)?);
                }
                Some(MetaTy::Tuple { elems: spelled })
            }
            // Nor for an associated type or a parameter: a declaration that names
            // one in an option is a template, and templates are not spelled here.
            ElemTy::Param(index) => Some(MetaTy::Param(index)),
            ElemTy::Assoc(_) => None,
            // A container element is its row in the store's table, which this
            // writer does not hold: a signature that names one is kept out of the
            // image rather than written down wrong.
            ElemTy::Vec(_) => None,
            // A raw pointer crosses a boundary as itself: the image spells the
            // pointee and the mood, and the row is the `Ty::RawPtr` the writer can
            // already spell.
            ElemTy::RawPtr { pointee, .. } => ty_to_meta(*store.pointees.get(pointee as usize)?, adt_name, store),
            // A nested option's row *is* a type this writer can spell, and a
            // `Option<Option<T>>` in a signature is one a dependent has to
            // recognise, so it is written down rather than dropped.
            ElemTy::Option(id) => ty_to_meta(*store.pointees.get(id as usize)?, adt_name, store),
            // A fixed array as an element is the array type the row names, so
            // `[[u8; 2]; 3]` is written as the nested array it is.
            ElemTy::Array(id) => ty_to_meta(*store.pointees.get(id as usize)?, adt_name, store),
            // `Option<Box<T>>` carries the box and its pointee rather than
            // dropping it down to `Option<T>`.
            ElemTy::Box(row) => ty_to_meta(Ty::Box(row), adt_name, store),
            // A reference whose pointee is not a struct: `Ty::PrimRef` and
            // `Ty::RefTo` have no spelling in this image either, and writing the
            // pointee alone would record `Vec<&u8>` as `Vec<u8>` — a dependent
            // that then hands the crate a value it never asked for. Kept out of
            // the public surface for that reason.
            ElemTy::RefTo(_) => None,
            // A trait object names the method table a dependent cannot read and a
            // private field of one is carried by its size and alignment like every
            // other opaque field.
            ElemTy::Dyn { .. } => None,
            // Nor does the image spell a function pointer — the same gap a
            // `fn(..)` in a signature has — so a signature holding one as an
            // element stays out of the public surface.
            ElemTy::FnPtr(_) => None,
        }
    };
    match ty {
        Ty::Unit => Some(MetaTy::Unit),
        Ty::Bool => Some(MetaTy::Bool),
        Ty::Char => Some(MetaTy::Char),
        Ty::Int(int) => Some(MetaTy::Primitive(int.name().to_owned())),
        Ty::Float(float) => Some(MetaTy::Primitive(float.name().to_owned())),
        Ty::Str | Ty::StrPointee => Some(MetaTy::Str),
        Ty::String => Some(MetaTy::String),
        Ty::Adt(def) => adt_name(def).map(MetaTy::Adt),
        Ty::Ref { def, mutable } => adt_name(def).map(|path| MetaTy::Ref { path, mutable }),
        // The image has one spelling for a fat pointer over a slice, and it is the
        // reference's: a raw one is kept out of the public surface for the reason a
        // tuple is, rather than recorded as `&[T]` — a dependent that read it as a
        // reference could hand the crate a borrow where the signature asked for a
        // raw pointer, which is the same silent accept this store's `raw` flag was
        // added to end.
        Ty::Slice { elem: element, mutable, raw: false } => {
            Some(MetaTy::Slice { elem: Box::new(elem(element)?), mutable })
        }
        Ty::Array { elem: element, len } => Some(MetaTy::Array { elem: Box::new(elem(element)?), len }),
        // `[T; N]` with `N` a const parameter of the declaration: there is no
        // number to write down, and the parameter's position is what a dependent's
        // instantiation fills. Written as such rather than as the layout the one
        // instantiation this crate happened to monomorphise has.
        Ty::ArrayParam { elem: element, param } => {
            Some(MetaTy::ArrayParam { elem: Box::new(elem(element)?), param })
        }
        Ty::Tuple(index) => {
            let elems = store.tuples.get(index as usize)?;
            let mut spelled = Vec::with_capacity(elems.len());
            for member in elems {
                spelled.push(ty_to_meta(*member, adt_name, store)?);
            }
            Some(MetaTy::Tuple { elems: spelled })
        }
        Ty::Vec { elem: element } => Some(MetaTy::Vec { elem: Box::new(elem(element)?) }),
        Ty::Option { elem: element } => Some(MetaTy::Option { elem: Box::new(elem(element)?) }),
        // `*mut T` / `*const T`: carried because a pointer's representation is its
        // own and the pointee never crosses. `ryu::raw::format64(f, result: *mut u8)`
        // is the signature this exists for — without it a dependent can construct a
        // `Buffer` and never format anything into it.
        Ty::RawPtr { elem: element, mutable } => {
            Some(MetaTy::Ptr { mutable, pointee: Box::new(elem(element)?) })
        }
        // A generic parameter of the declaration being written, by its position:
        // a `struct Impossible<T, E> { t: T, e: E }` crosses as its two positions,
        // so a dependent's instantiation is that shape's size and not eight bytes
        // per parameter. A parameter *bound* (`T: Clone`) does not cross: a
        // dependent's instantiation is held to the arguments it writes, and a
        // bound this image cannot judge would be a promise nothing keeps.
        Ty::Param(at) => Some(MetaTy::Param(at)),
        Ty::Const(value) => Some(MetaTy::Const(value)),
        Ty::FnPtr(row) => {
            let sig = store.fn_ptrs.get(row as usize)?;
            let params = sig.params.iter().map(|ty| ty_to_meta(*ty, adt_name, store)).collect::<Option<Vec<_>>>()?;
            let ret = ty_to_meta(sig.ret, adt_name, store)?;
            Some(MetaTy::FnPtr { params, ret: Box::new(ret), unsafety: sig.unsafety })
        }
        // `Box<T>`: the container spelling is its own path with the argument list,
        // so an impl keyed on `Box<T>` and a signature naming one cross.
        Ty::Box(row) => {
            let inner = *store.pointees.get(row as usize)?;
            Some(MetaTy::App { path: "Box".to_owned(), args: vec![ty_to_meta(inner, adt_name, store)?] })
        }
        // `&(&T)` is a `PrimRef` over the reference it points at; the row's
        // pointee is the inner type, spelled as a reference to it.
        Ty::PrimRef { elem: ElemTy::RefTo(row), mutable } => {
            let inner = *store.pointees.get(row as usize)?;
            let inner_meta = ty_to_meta(inner, adt_name, store)?;
            Some(MetaTy::Ref { path: inner_meta.encode(), mutable })
        }
        // A reference to a scalar, tuple or container (`&u32`, `&Vec<T>` in a
        // carried `Serialize` impl's body): the image spells the pointee and its
        // mood like any other reference.
        Ty::PrimRef { elem: element, mutable } => {
            let inner = match element {
                ElemTy::Vec(id) | ElemTy::Option(id) | ElemTy::Array(id) | ElemTy::Slice(id) => {
                    ty_to_meta(*store.pointees.get(id as usize)?, adt_name, store)?
                }
                other => elem(other)?,
            };
            Some(MetaTy::Ref { path: inner.encode(), mutable })
        }
        // `&T` for a declaration's parameter: a carried generic body's borrow of
        // its parameter (`&self` on `impl<T> Trait for Option<T>`) is a local of
        // this shape, so the reference has to cross like any other type. The path
        // is `param:<pos>` and the reader resolves it back to the same row.
        Ty::ParamRef { index, mutable } => Some(MetaTy::Ref { path: format!("param:{index}"), mutable }),
        // A reference to a builtin container is one of the types a carried body
        // holds: `&self` on `impl<T> Trait for Option<T>` is a `RefTo` over
        // `Option<param:0>`. The image spells references as `&<path>`, so the
        // pointee's own spelling goes there and the reader rebuilds the `RefTo`.
        Ty::RefTo { pointee, mutable } => {
            let inner = *store.pointees.get(pointee as usize)?;
            let spelled = ty_to_meta(inner, adt_name, store)?;
            Some(MetaTy::Ref { path: spelled.encode(), mutable })
        }
        _ => None,
    }
}

/// The prefix every item symbol of this crate shares: the crate's own artifact
/// stem, so two crates linked into one binary never collide on `busty_0`, and
/// nothing but `[A-Za-z0-9_]` so it is a legal LLVM identifier. `main` is the one
/// exception, and it is the symbol the linker looks for.
fn builtin_kind_of_template(resolution: &busty_resolve::Resolution, template: DefId) -> Option<busty_store::BuiltinKind> {
    resolution
        .builtins
        .templates()
        .iter()
        .find(|(id, _)| *id == Some(template))
        .map(|(_, kind)| *kind)
}

fn symbol_prefix(inv: &Invocation) -> String {
    let mut prefix = String::from("busty_");
    for ch in format!("{}{}", inv.crate_name, inv.codegen.extra_filename).chars() {
        prefix.push(match ch.is_ascii_alphanumeric() {
            true => ch,
            false => '_',
        });
    }
    prefix
}

fn bodies_without_objects(
    store: &Store,
    res: &busty_resolve::Resolution,
    emitted: &[DefId],
    preludes: &[busty_span::FileId],
    scheduled: &std::collections::HashSet<DefId>,
    abandoned: &std::collections::HashSet<DefId>,
    crate_bodies: u32,
) -> bool {
    (0..crate_bodies as DefId).any(|body| {
        store
            .bodies
            .get(body as usize)
            .map(|row| {
                // A standard library body nothing in this crate reaches is never
                // scheduled, and that is the point: the check asks about the bodies
                // a crate asked for. A prelude body the work list did reach is not
                // exempt — that is the case this check exists to catch. A `core::fmt`
                // leaf is lowered by the compiler and has no body of its own.
                let from_prelude =
                    store.defs.get(row.owner as usize).map(|def| preludes.contains(&def.file)).unwrap_or(false);
                if from_prelude && !scheduled.contains(&row.owner) {
                    return false;
                }
                if abandoned.contains(&row.owner) {
                    return false;
                }
                res.params(row.owner).is_empty()
                    && !res.builtins.methods.contains_key(&row.owner)
                    && !emitted.contains(&row.owner)
            })
            .unwrap_or(false)
    })
}

/// One item the item pass still has to check: the def its object is emitted for,
/// the template its body came from, and the arguments it is instantiated with.
struct Job {
    instance: DefId,
    template: DefId,
    /// The crate's own tree for this body, or `None` for a template whose body
    /// crossed in a dependency's side file: there is no tree here to check, and the
    /// body is substituted into the instance instead.
    body: Option<busty_store::BodyId>,
    args: Vec<busty_store::Ty>,
    /// The templates this instantiation's chain came through, which is what bounds
    /// a generic that instantiates itself.
    chain: Vec<DefId>,
}

/// The statement tree a generic body is checked with, read back out of the source
/// when the item pass deferred it.
///
/// `Err` is the reason the body cannot be checked at all, in the words a side
/// file's withheld record keeps. A deferred body is re-parsed and expanded under
/// the scope its item was lowered in; an eager one is already a tree.
fn generic_body_ast(
    s: &mut Session,
    body_id: u32,
    deferred: Option<busty_syntax::BodySpan>,
    scope: Option<busty_syntax::MacroScope>,
    body_cache: &mut BodyCache,
) -> Result<BodyTree, &'static str> {
    let Some(span) = deferred else {
        return match s.bodies.get(body_id as usize).and_then(|slot| slot.as_ref()) {
            Some(lowered) => Ok(lowered.ast.clone()),
            None => Err("it has no statement tree"),
        };
    };
    if body_cache.get(body_id).is_none() {
        let Some(src) = s.sources.get(span.file).map(|file| file.src[span.lo as usize..span.hi as usize].to_owned()) else {
            return Err("its text is not in this session");
        };
        let Some(parsed) = parse_deferred_body(span.file, &src, span.lo, &s.cfgs, &mut s.diags) else {
            // The parser already said what it met at the byte it failed.
            return Err("its text does not parse");
        };
        body_cache.insert(body_id, parsed);
    }
    let body = body_cache.get(body_id).expect("the body was parsed above");
    s.expansion.set_scope(scope);
    s.expansion.set_item_dir(None);
    match s.expansion.expand_body(body, &mut s.diags) {
        Some(expanded) => Ok(expanded),
        None => Err("a macro in it did not expand"),
    }
}

/// Carry every public generic function's body into the side file a dependent reads
/// when it instantiates one.
///
/// Three things have to be true before a body is carried, and each is checked here
/// rather than at the dependent:
///
/// * **It checks with its own parameters in place of the arguments.** The item pass
///   checks a generic body at each of its instantiations, and the walk at the end of
///   this pass checks it once more with the declaration's parameters standing in for
///   the arguments — that check is what a carried body is, and it is also the only
///   place a bound the body needs and the signature does not promise is asked, so it
///   is the same check `Checker::record_missing_bound` answers from. The check runs in a
///   scratch diagnostic bag: a body that does not pass is *withheld* by name and
///   reason, never carried unchecked — the library builds either way, which is the
///   point. (A missing bound is the one answer that is not a scratch one: it refuses
///   the crate, as it refuses rustc's.)
/// * **The borrow checker accepts it** for the same reason: a carried body is one
///   a dependent will emit, so a template this build cannot borrow-check is not one
///   it can hand over.
/// * **Every statement and local type is in the format's vocabulary**
///   ([`crate::carry::encode_body`]). Anything else is withheld, because a body
///   that lost a statement would compile a shorter function than the library wrote.
/// The MIR of every closure the body being carried builds, by its row in the
/// store. A closure is a body of its own and is lowered and checked here exactly
/// as the local emission path lowers one — this crate carries the shim's body, so
/// the dependent can emit the same function under its own symbol.
fn build_closure_mirs(
    s: &mut Session,
    resolution: &busty_resolve::Resolution,
    body: &busty_typeck::CheckedBody,
    out: &mut std::collections::HashMap<u32, busty_mir::MirBody>,
    diags: &mut Diags,
) -> bool {
    for closure in &body.closures {
        let Some(id) = closure.closure else { return false };
        let Some(mut mir) = busty_mir::build(&s.store, resolution, closure, closure.body, diags) else {
            return false;
        };
        if !busty_mir::borrow_check(&mut mir, diags) {
            return false;
        }
        s.resolve_panic_sites(&mut mir);
        out.insert(id, mir);
        if !build_closure_mirs(s, resolution, closure, out, diags) {
            return false;
        }
    }
    true
}

/// The public path a trait is reachable by in this crate's image, seeded before
/// the carried bodies are encoded: a `pub use` of a trait declared in a private
/// module is the one name the impl rows and a carried bound call can agree on.
fn seed_published_traits(store: &Store, res: &mut busty_resolve::Resolution) {
    let mut found: Vec<(DefId, String)> = Vec::new();
    for id in 0..res.modules.modules.len() {
        let mut parts: Vec<String> = Vec::new();
        let mut cursor = Some(id as busty_resolve::ModuleId);
        let mut public = true;
        while let Some(module) = cursor {
            if module == busty_resolve::CRATE_ROOT {
                break;
            }
            let Some(row) = res.modules.modules.get(module as usize) else {
                public = false;
                break;
            };
            let parent_public = row.parent.and_then(|parent| res.modules.modules.get(parent as usize)).is_some_and(|parent| {
                parent.children.iter().any(|child| {
                    child.module == module && store.get_str(child.name) == Some(row.name.as_str()) && matches!(child.vis, busty_syntax::Vis::Public)
                })
            });
            if !parent_public {
                public = false;
                break;
            }
            parts.push(row.name.clone());
            cursor = row.parent;
        }
        if !public {
            continue;
        }
        parts.reverse();
        for reexport in res.public_reexports(store, id as busty_resolve::ModuleId) {
            let mut path = parts.clone();
            path.push(reexport.name.clone());
            let joined = path.join("::");
            for def in &reexport.defs {
                if res.trait_of(*def).is_some() {
                    found.push((*def, joined.clone()));
                }
            }
        }
    }
    for (def, path) in found {
        res.published_traits.entry(def).or_insert(path);
    }
}

fn carry_generic_bodies(
    s: &mut Session,
    resolution: &mut busty_resolve::Resolution,
    body_of: &std::collections::HashMap<DefId, u32>,
    body_cache: &mut BodyCache,
    lints: busty_diag::Lints,
    refused_consts: &[DefId],
    crate_bodies: u32,
    prefix: &str,
) -> busty_meta::BodyFile {
    // The caller read this store's body count **before** calling, and hands it to the
    // emission check as the end of the crate's own bodies. Checking a generic body
    // lowers it, and a closure inside one lands in the store as a body this crate
    // never emits — so a count read *after* this walk makes the self-check accuse a
    // correct crate of `BUSTY001 a body was lowered and never emitted`, which is
    // exactly what this mechanism did once (`proc-macro2`, census 12 → 11). The order
    // is an assertion rather than a comment because tests run in debug.
    debug_assert_eq!(
        s.store.counts().bodies,
        crate_bodies,
        "the crate's own body count must be read before the carry walk, not after it"
    );
    let mut file = busty_meta::BodyFile::default();
    // Closure shims this walk has lowered, kept across bodies: a generic body may
    // hold a closure returned by another generic function in this crate, and its
    // MIR was built while that callee's body was checked.
    let mut closure_mirs: std::collections::HashMap<u32, busty_mir::MirBody> = std::collections::HashMap::new();
    // The private types a carried body names — a struct behind a private module,
    // which a body has to dispatch on and no source can write. Published with the
    // body that named it, under a path whose private segments are `{name}`, so the
    // identity crosses and the name does not. Demand-driven on purpose: a crate
    // whose bodies need none of them pays no byte for the table.
    let mut private_types: Vec<(DefId, String)> = Vec::new();
    let mut private_fns: Vec<(DefId, String)> = Vec::new();
    let mut private_methods: Vec<DefId> = Vec::new();
    // What the open checks below found a declaration does not promise. One
    // vector, drained per body, because a record is about a *parameter* and the
    // def it belongs to is the body being checked.
    let mut missing: Vec<busty_typeck::MissingBound> = Vec::new();
    let preludes: Vec<busty_span::FileId> = [s.prelude_file, s.core_file].into_iter().flatten().collect();
    // The path a local's type is spelled by: this crate's own published path for a
    // declared item, and nothing for a type the image does not publish — a body
    // naming one is withheld rather than written with a path no dependent resolves.
    // The floor's own generic functions are the compiler's surface, not this
    // crate's: every dependent splices them itself, so carrying one would file a
    // body under a path the image does not publish as this crate's — and pay for it
    // in every crate's side file.
    let floor: Vec<busty_span::FileId> = preludes.clone();
    // The `Self` of a generic method: the check below hands it the body so a
    // method's `&self` binds, and a free function answers `None`.
    let mut candidates: Vec<(DefId, String, Option<Ty>)> = resolution
        .public_generic_fns(&s.store)
        .into_iter()
        .map(|(def, path)| (def, path, None))
        .filter(|(def, _, _)| {
            s.store.defs.get(*def as usize).map(|row| !floor.contains(&row.file)).unwrap_or(false)
        })
        // A generic **method** carries its body the same way and is filed under
        // `<Self>::<name>` — the string the image spells the record's `self_ty`
        // and `name` with, and therefore the string a dependent derives the path
        // from. Its `self` is the impl's own type, which the check below hands the
        // body so a method's `&self` binds.
        .chain(
            resolution
                .public_generic_methods(&s.store)
                .into_iter()
                .filter(|(def, _, _)| {
                    s.store.defs.get(*def as usize).map(|row| !floor.contains(&row.file)).unwrap_or(false)
                })
                .map(|(def, path, self_ty)| (def, path, Some(self_ty))),
        )
        .chain(
            resolution
                .public_generic_trait_defaults(&s.store)
                .into_iter()
                .filter(|(def, _)| {
                    s.store.defs.get(*def as usize).map(|row| !floor.contains(&row.file)).unwrap_or(false)
                })
                .map(|(def, path)| (def, path, Some(Ty::Param(0)))),
        )
        .collect();
    let mut published: Vec<DefId> = candidates.iter().map(|(def, _, _)| *def).collect();
    let mut next = 0;
    while next < candidates.len() {
        let (def, path, self_ty) = candidates[next].clone();
        next += 1;
        if file.bodies.len() >= crate::carry::BODY_COUNT_CAP {
            file.withheld.push(busty_meta::WithheldBody {
                path,
                why: format!("this crate carries more than {} generic bodies", crate::carry::BODY_COUNT_CAP),
            });
            continue;
        }
        let withhold = |file: &mut busty_meta::BodyFile, why: &str, path: &str| {
            file.withheld.push(busty_meta::WithheldBody { path: path.to_owned(), why: why.to_owned() });
        };
        // The key this body is filed under, and the path a sentence names it by. A
        // path alone is not unique: one type may have six `fn extend`, one per
        // `impl Extend<_> for` it, and a file keyed by path answers a dependent with
        // whichever impl was walked first — the wrong reason today, and the wrong
        // **body** the day two of them carry. The symbol is the one field the image
        // carries that is unique per def, so the reader builds the same key from the
        // record and neither side has to agree on a spelling.
        //
        // A free function is keyed by its path alone: its path is already unique, and
        // the image writes a *carried* function's symbol empty — the dependent emits
        // that object itself, so there is no symbol to link and none to key by.
        let display = path.clone();
        let path = match self_ty {
            Some(_) => busty_resolve::carried_key(&display, &busty_codegen::item_symbol(prefix, def)),
            None => display.clone(),
        };
        let Some(&body_id) = body_of.get(&def) else {
            withhold(&mut file, "it has no body this build lowered", &path);
            continue;
        };
        let Some((params, deferred, scope)) = s
            .bodies
            .get(body_id as usize)
            .and_then(|slot| slot.as_ref())
            .map(|lowered| (lowered.params.clone(), lowered.span, lowered.scope.clone()))
        else {
            withhold(&mut file, "it has no statement tree", &path);
            continue;
        };
        let ast = match generic_body_ast(s, body_id, deferred, scope, body_cache) {
            Ok(ast) => ast,
            Err(why) => {
                withhold(&mut file, why, &path);
                continue;
            }
        };
        // The declaration's own parameters stand in for the arguments: a body is
        // checked here once, against the abstract shape its library declared.
        let args: Vec<Ty> = resolution
            .params(def)
            .iter()
            .enumerate()
            .map(|(index, param)| match param.is_const {
                true => Ty::ConstParam(index as u32),
                false => Ty::Param(index as u32),
            })
            .collect();
        let mut scratch = Diags::new();
        let checked = check_body(
            &mut s.store,
            resolution,
            &ast,
            &params,
            body_id,
            &args,
            self_ty,
            &mut scratch,
            lints,
            refused_consts,
            &preludes,
            &mut missing,
                true,
        );
        report_missing_bounds(s, resolution, def, std::mem::take(&mut missing));
        // The abstract check's own first sentence is the reason, not a summary of
        // it: a dependent reads this text as "the statement that stopped it", and
        // "it does not check" sends its reader to look at the whole body.
        let unchecked = || match scratch.items().iter().find(|item| matches!(item.level, busty_diag::Level::Error)) {
            Some(first) => format!("it does not check with its own parameters in place of the arguments: {}", first.message),
            None => "it does not check with its own parameters in place of the arguments".to_owned(),
        };
        let Some(checked) = checked else {
            let why = unchecked();
            withhold(&mut file, &why, &path);
            continue;
        };
        if scratch.errors() > 0 {
            let why = unchecked();
            withhold(&mut file, &why, &path);
            continue;
        }
        let mut mir_diags = Diags::new();
        let Some(mut mir) = busty_mir::build(&s.store, resolution, &checked, body_id, &mut mir_diags) else {
            withhold(&mut file, "it cannot be lowered to MIR with its parameters open", &path);
            continue;
        };
        if mir_diags.errors() > 0 || !busty_mir::borrow_check(&mut mir, &mut mir_diags) || mir_diags.errors() > 0 {
            withhold(&mut file, "the borrow checker refuses it with its parameters open", &path);
            continue;
        }
        // A run-time check's place is `<file>:<line>:<col>`, which only this phase
        // can spell: the library's own line map is here and gone everywhere else.
        s.resolve_panic_sites(&mut mir);
        if !build_closure_mirs(s, resolution, &checked, &mut closure_mirs, &mut mir_diags) {
            let why = match mir_diags.items().iter().find(|item| matches!(item.level, busty_diag::Level::Error)) {
                Some(first) => {
                    format!("its closure's body cannot be lowered to MIR with its parameters open: {}", first.message)
                }
                None => "its closure's body cannot be lowered to MIR with its parameters open".to_owned(),
            };
            withhold(&mut file, &why, &path);
            continue;
        }
        let spell = |def: DefId| resolution.carried_path(&s.store, def);
        // A **type** may also be named by a path whose private segments are
        // `{name}`, which is how a struct behind a private module crosses: the body
        // has to dispatch on the type itself, and braces make the identity
        // publishable and unnameable at once — the same spelling a sealed trait
        // already crosses by. Whatever is spelled that way is collected here,
        // because the image only publishes a private type a carried body names.
        let named_types: std::cell::RefCell<Vec<(DefId, String)>> = std::cell::RefCell::new(Vec::new());
        let spell_type = |def: DefId| -> Option<String> {
            let file = s.store.defs.get(def as usize).map(|row| row.file)?;
            if preludes.contains(&file) {
                return None;
            }
            let path = resolution.body_path(&s.store, def)?;
            if path.contains('{') {
                named_types.borrow_mut().push((def, path.clone()));
            }
            Some(path)
        };
        // An associated-type local is spelled as its projection, and the dependent
        // normalises it at each instantiation: the iterator a `for` loop over a
        // type parameter walks, the loop's binding and the `Option<Item>` its
        // `next` answers all cross that way.
        let assoc_locals: Vec<bool> = vec![true; mir.locals.len()];
        let named_fns = std::cell::RefCell::new(Vec::new());
        let named_methods = std::cell::RefCell::new(Vec::new());
        let encoded = crate::carry::encode_body(&mir, &path, &spell, &spell_type, &s.store, resolution, &|id| closure_mirs.get(&id), &assoc_locals, &named_fns, &named_methods);
        let body = match encoded {
            Ok(body) => body,
            Err(why) => {
                withhold(&mut file, &why, &path);
                continue;
            }
        };
        for def in named_methods.borrow().iter().copied() {
            if !private_methods.contains(&def) {
                private_methods.push(def);
            }
        }
        for def in named_fns.borrow().iter().copied() {
            if private_fns.iter().any(|(seen, _)| *seen == def) {
                continue;
            }
            let Some(private_path) = resolution.body_path(&s.store, def) else { continue };
            if !private_path.contains('{') {
                continue;
            }
            private_fns.push((def, private_path.clone()));
                        // A private generic function a carried body calls has no object a
            // dependent can link: its body must cross in this file too, under the
            // same path the call names.
            if !resolution.params(def).is_empty() && !published.contains(&def) && body_of.contains_key(&def) {
                published.push(def);
                candidates.push((def, private_path, None));
            }
        }
        // A private type a body names is published with the body or not at all: a
        // record naming a path the image does not carry fails the *whole* side
        // file at the dependent, which would cost every other body in it.
        let mut published_here: Vec<(DefId, String)> = Vec::new();
        let mut unrepresentable = None;
        for (def, private_path) in named_types.borrow_mut().drain(..) {
            if private_types.iter().any(|(seen, _)| *seen == def)
                || published_here.iter().any(|(seen, _): &(DefId, String)| *seen == def)
            {
                continue;
            }
            if meta_struct_beneath(resolution, def, &private_path, &spell, &s.store, true).is_none() {
                unrepresentable = Some(format!(
                    "a type it dispatches on (`{private_path}`) whose fields this image cannot spell"
                ));
                break;
            }
            published_here.push((def, private_path));
        }
        if let Some(why) = unrepresentable {
            withhold(&mut file, &why, &path);
            continue;
        }
        match crate::carry::fits_cap(&body) {
            Ok(_) => {
                private_types.extend(published_here);
                file.bodies.push(body);
            }
            Err(why) => withhold(&mut file, &why, &path),
        }
    }
    // Every generic body rustc checks once, checked once. rustc asks the question
    // whether or not anything instantiates the item — `fn dup<T>(o: Option<&T>)`
    // is `E0277` in a crate that never calls it — and the open check is the only
    // place a bound the body needs and the signature does not promise is asked at
    // all: an instantiation answers every bound from its argument, so the question
    // never comes up there. The published items above ran the check already; every
    // other free generic function runs it here, and its diagnostics are dropped.
    //
    // Dropping them is the point. With a parameter open this build's vocabulary is
    // not rustc's — a method on a parameter resolves differently, a shape it cannot
    // name refuses by name — so a body the open check cannot *decide* is left to
    // its instantiations, which still check it exactly as they did. The one answer
    // that is not a vocabulary gap is a bound recorded by `record_missing_bound`,
    // and that one becomes `E0277`.
    for id in 0..s.store.defs.len() {
        let def = id as DefId;
        let Some(row) = s.store.defs.get(id) else { continue };
        if row.kind != def_kind::FN || preludes.contains(&row.file) || published.contains(&def) {
            continue;
        }
        // A method is left alone: its parameters are the `impl`'s as much as its
        // own, and a bound reached through the impl's list is not one the
        // declaration's rows alone can answer. Abstaining keeps a shape this check
        // does not model from becoming a refusal.
        if resolution.self_ty_of_method(def).is_some() {
            continue;
        }
        let param_count = resolution.params(def).len() as u32;
        if param_count == 0 {
            continue;
        }
        let Some(&body_id) = body_of.get(&def) else { continue };
        let Some((params, deferred, scope)) = s
            .bodies
            .get(body_id as usize)
            .and_then(|slot| slot.as_ref())
            .map(|lowered| (lowered.params.clone(), lowered.span, lowered.scope.clone()))
        else {
            continue;
        };
        let Ok(ast) = generic_body_ast(s, body_id, deferred, scope, body_cache) else { continue };
        let args: Vec<Ty> = resolution
            .params(def)
            .iter()
            .enumerate()
            .map(|(index, param)| match param.is_const {
                true => Ty::ConstParam(index as u32),
                false => Ty::Param(index as u32),
            })
            .collect();
        let mut scratch = Diags::new();
        let _ = check_body(
            &mut s.store,
            resolution,
            &ast,
            &params,
            body_id,
            &args,
            None,
            &mut scratch,
            lints,
            refused_consts,
            &preludes,
            &mut missing,
                true,
        );
        report_missing_bounds(s, resolution, def, std::mem::take(&mut missing));
    }
    // The instantiations the abstract checks asked for have no object in this
    // crate and no dependent to ask for one: a template's clone is the *dependent's*
    // to build.
    resolution.pending.clear();
    s.carried_private_types = private_types;
    s.carried_private_fns = private_fns;
    s.carried_private_methods = private_methods;
    file
}

/// Turn the open check's records into rustc's `E0277`: `the trait bound `T: Clone`
/// is not satisfied`.
///
/// One diagnostic per (parameter, trait) pair — two statements needing the same
/// missing bound are one error in rustc too — at the span of the first statement
/// that needed it, which is where rustc points.
fn report_missing_bounds(
    s: &mut Session,
    resolution: &busty_resolve::Resolution,
    def: DefId,
    found: Vec<busty_typeck::MissingBound>,
) {
    let mut reported: Vec<(u32, DefId)> = Vec::new();
    for record in found {
        if reported.contains(&(record.param, record.trait_def)) {
            continue;
        }
        reported.push((record.param, record.trait_def));
        let name = resolution
            .params(def)
            .get(record.param as usize)
            .map(|param| param.name.clone())
            .unwrap_or_else(|| format!("T{}", record.param));
        let trait_name = resolution.trait_name(&s.store, record.trait_def);
        // A conversion's obligation is about the type the parameter converts to
        // (`S: From<T>`), which the record carries as it was written; every other
        // one is the parameter's own (`T: Clone`).
        let subject = record.subject.unwrap_or_else(|| format!("{name}: {trait_name}"));
        s.diags.error(
            Code::TRAIT_NOT_IMPLEMENTED,
            record.span,
            format!("the trait bound `{subject}` is not satisfied"),
        );
    }
}

/// The instantiations a checked body asked for join the work list: the checker
/// created one clone def per (template, arguments) tuple and left its body for
/// this pass, so a call from a call is monomorphised the same way. `false` when
/// an instantiation's template has no body at all, which is this build's own
/// defect and is reported here.
fn operand_mir_ty(locals: &[Ty], operand: &busty_mir::Operand) -> Option<Ty> {
    match operand {
        busty_mir::Operand::Copy(local) => locals.get(local.0 as usize).copied(),
        busty_mir::Operand::Int(_, ty) | busty_mir::Operand::Float(_, ty) => Some(*ty),
        busty_mir::Operand::Bool(_) => Some(Ty::Bool),
        busty_mir::Operand::Unit => Some(Ty::Unit),
        _ => None,
    }
}

fn infer_shape_into(res: &busty_resolve::Resolution, formal: Ty, actual: Ty, vars: &mut [Option<Ty>]) {
    match formal {
        Ty::Param(index) => {
            if let Some(slot) = vars.get_mut(index as usize) {
                if slot.is_none() {
                    *slot = Some(actual);
                }
            }
        }
        Ty::ParamRef { index, .. } => {
            if let Some(slot) = vars.get_mut(index as usize) {
                if slot.is_none() {
                    *slot = Some(actual);
                }
            }
        }
        _ => {
            if let (Some((fdef, fargs)), Some((adef, aargs))) = (res.decompose(formal), res.decompose(actual)) {
                if fdef == adef && fargs.len() == aargs.len() {
                    for (f, a) in fargs.into_iter().zip(aargs) {
                        infer_shape_into(res, f, a, vars);
                    }
                }
            }
        }
    }
}

fn instantiate_mir_calls(mir: &mut busty_mir::MirBody, store: &mut Store, res: &mut busty_resolve::Resolution) {
    let locals = mir.locals.clone();
    for block in &mut mir.blocks {
        for statement in &mut block.statements {
            let busty_mir::Statement::Assign(_, busty_mir::Rvalue::Call { callee, args }) = statement else { continue };
            let busty_mir::Callee::Func(def) = callee else { continue };
            if res.instance(*def).is_some() || res.params(*def).is_empty() {
                continue;
            }
            let Some(sig) = res.sig(*def).cloned() else { continue };
            let mut vars = vec![None; res.params(*def).len()];
            for (formal, arg) in sig.params.iter().zip(args.iter()) {
                let Some(actual) = operand_mir_ty(&locals, arg) else { continue };
                infer_shape_into(res, *formal, actual, &mut vars);
            }
            if vars.iter().all(|slot| slot.as_ref().is_some_and(|ty| res.is_closed(*ty))) {
                let concrete: Vec<Ty> = vars.into_iter().flatten().collect();
                if let Some(clone) = res.instantiate(store, *def, &concrete) {
                    *def = clone;
                }
            }
        }
    }
}

fn queue_instances(
    s: &mut Session,
    resolution: &mut busty_resolve::Resolution,
    body_of: &std::collections::HashMap<DefId, u32>,
    work: &mut std::collections::VecDeque<Job>,
) -> bool {
    for instance in std::mem::take(&mut resolution.pending) {
        // `resolution.pending` is drained to empty here; its capacity is
        // retained for the next body. That is intentional (the same scratch is
        // reused), and at link it reads 0 rows.
        let template = instance.template;
        // `body_of` is the one row per def this pass already built at seeding
        // time. The flat scan it replaces read every body in the crate for
        // every instantiation a template asked for, which is quadratic on a
        // crate that instantiates much — `tier:100k` instantiates thousands.
        // A carried body is read the first time an instantiation needs it, and once
        // per dependency however many of its items are instantiated: the side file
        // is opened here and nowhere else, so a crate that never calls a generic item
        // of a dependency never reads that dependency's body file.
        if !resolution.foreign_bodies.contains_key(&template) {
            if let Some((krate, path, display)) = resolution.carried_sources.get(&template).cloned() {
                if !resolution.loaded_bodies.contains_key(&krate) {
                    if let Some(file) = resolution.body_files.get(&krate).cloned() {
                        if let Ok(bytes) = std::fs::read(&file) {
                            match busty_meta::read_bodies(&bytes) {
                                Ok(bodies) => {
                                    resolution.loaded_bodies.insert(krate.clone(), bodies);
                                }
                                // One record this reader cannot place refuses the
                                // whole *file*, not one body — so every item of the
                                // crate would refuse with the same bare sentence.
                                // Naming the file and the record is the difference
                                // between a minute and a day: a body written by a
                                // newer compiler and a body this build misreads look
                                // identical from the dependent's side.
                                Err(why) => {
                                    s.diags.error(
                                        Code::UNSUPPORTED,
                                        Span::DUMMY,
                                        format!(
                                            "`{krate}`'s side body file `{}` cannot be read, so none of its generic items is carried: {why}",
                                            file.display(),
                                        ),
                                    );
                                    return false;
                                }
                            }
                        }
                    }
                }
                let carried = resolution.loaded_bodies.get(&krate).and_then(|file| {
                    file.body(&path).cloned().or_else(|| {
                        let symbol = path.rsplit_once('#').map(|(_, symbol)| symbol.to_owned())?;
                        file.bodies.iter().find(|body| body.path.rsplit_once('#').is_some_and(|(_, seen)| seen == symbol)).cloned()
                    })
                });

                match carried {
                    Some(body) => {
                        if !resolution.install_carried(&mut s.store, template, &body, &krate) {
                            s.diags.error(
                                Code::UNSUPPORTED,
                                Span::DUMMY,
                                format!(
                                    "`{}` carries a body for `{display}` whose local types this build cannot resolve here, so this instantiation is not implemented",
                                    s.store.def_name(template).unwrap_or("?"),
                                ),
                            );
                            return false;
                        }
                    }
                    None => {
                        s.diags.error(
                            Code::UNSUPPORTED,
                            Span::DUMMY,
                            format!(
                                "`{krate}::{display}` is a generic item whose side body file carries no body for it, so this instantiation is not implemented",
                            ),
                        );
                        return false;
                    }
                }
            }
        }
        let body = match body_of.get(&template).copied() {
            Some(body) => Some(body),
            // A template whose body is not this crate's: the declaring crate
            // carried it in its side file, so the job is the instance's, with no tree
            // to check. An instantiation with neither is this build's own defect and
            // is reported as one.
            None => match resolution.foreign_bodies.contains_key(&template) {
                true => None,
                false => {
                    s.diags.error(
                        Code::NOT_BUILT,
                        Span::DUMMY,
                        format!(
                            "the instantiation of def {template} (`{}`) has no body: registration and lowering disagree",
                            s.store.def_name(template).unwrap_or("?")
                        ),
                    );
                    return false;
                }
            },
        };
        work.push_back(Job {
            instance: instance.def,
            template,
            body,
            args: instance.args,
            chain: instance.chain,
        });
    }
    true
}

/// Push items into the module at `path` — the empty path is the crate root.
fn insert_items(items: &mut Vec<ItemTree>, path: &[String], new_items: Vec<ItemTree>) -> bool {
    let Some((first, rest)) = path.split_first() else {
        items.extend(new_items);
        return true;
    };
    for item in items.iter_mut() {
        if let ItemData::Mod(module) = &mut item.data {
            if &module.name == first {
                let Some(nested) = &mut module.items else { return false };
                return insert_items(nested, rest, new_items);
            }
        }
    }
    false
}

/// The `#[test]` functions a crate declares, as the path the harness calls and
/// the name it prints. Walks the tree the same way registration does; the
/// attributes are still on the items, because `#[test]` is accepted and ignored
/// by the item pass and this is the build that uses it.
fn collect_tests(items: &[ItemTree], prefix: &mut Vec<String>, out: &mut Vec<(String, String, bool)>) {
    for item in items {
        match &item.data {
            ItemData::Mod(module) => {
                if let Some(nested) = &module.items {
                    prefix.push(module.name.clone());
                    collect_tests(nested, prefix, out);
                    prefix.pop();
                }
            }
            ItemData::Fn(function) => {
                if item.attrs.has("test") || function.attrs.has("test") {
                    let mut path = prefix.clone();
                    path.push(function.name.clone());
                    let ignored = item.attrs.has("ignore") || function.attrs.has("ignore");
                    out.push((path.join("::"), function.name.clone(), ignored));
                }
            }
            _ => {}
        }
    }
}

/// Give a `--test` build its `main`: one call per `#[test]`, in the order the
/// crate declares them, printing the lines libtest prints so `cargo test` reads
/// the run the way it reads any other.
///
/// This is the harness, not libtest: a test that fails ends the process through
/// `assert!`'s panic (exit 101) and no later test runs, a filter argument is
/// ignored, and there is no `--list`. Three passing tests — the shape a crate
/// with unit tests has — run and report exactly as they would under rustc.
/// The registration a `--crate-type proc-macro` crate carries: one function that
/// hands the crate's declaration table back as text, and the table itself.
///
/// A proc-macro dylib is loaded, not linked: something outside this compiler has
/// to open it and learn what it declares before it can ask for an expansion, and
/// rustc's own channel for that is a declaration symbol whose entries speak the
/// `proc_macro` bridge's client ABI. This build has no bridge — its host speaks
/// source text to both sides (`docs/proc-macro-hosting.md`) — so the table is
/// text: a marker line, one line per macro (`name|kind|helper,helper`), and an
/// end marker. `docs/proc-macro-hosting.md` is the contract, and
/// `busty-macro-host`'s loader is the only reader.
///
/// The table lives in the crate as a string literal a `pub fn` reads, because a
/// `static` is emitted only when something reaches it: a literal nothing reads is
/// a table the loader would scan for and not find.
///
/// ## The expander a loader calls
///
/// The table says *what* this crate declares; a loader also has to be able to ask
/// for an expansion, and a `bustc` dylib speaks no `proc_macro` bridge. So this
/// also writes the two functions `busty-macro-host` calls by name
/// (`crate::prelude::{PROC_MACRO_EXPAND_SYMBOL, PROC_MACRO_ANSWER_SYMBOL}`): one
/// takes the derive's name and the item's tokens as `(pointer, length)` pairs,
/// dispatches on the name to the function that expands it, and leaves the answer
/// in a static buffer; the other hands that buffer back one byte at a time. The
/// signatures are all `usize` because `extern "C"` functions are refused by this
/// build, so the ABI is this compiler's own and is stated rather than inherited.
///
/// One `pub` wrapper per derive goes into that derive's own module, because a
/// `#[proc_macro_derive]` function is private as often as not and a root-level
/// dispatcher could not name it. That is the same crossing the test harness makes.
fn append_proc_macro_registration(s: &mut Session, items: &mut Vec<ItemTree>, inv: &Invocation) -> bool {
    if !inv.crate_types.iter().any(|kind| matches!(kind, crate::cli::CrateType::ProcMacro)) {
        return true;
    }
    let mut declared: Vec<ProcMacroDecl> = Vec::new();
    collect_proc_macro_derives(items, &mut Vec::new(), &mut declared);
    if declared.is_empty() {
        return true;
    }
    let mut table = String::from(crate::prelude::PROC_MACRO_DECLS_MARKER);
    table.push('\n');
    for decl in &declared {
        table.push_str(&decl.name);
        table.push_str("|derive|");
        table.push_str(&decl.helpers.join(","));
        table.push('\n');
    }
    table.push_str(crate::prelude::PROC_MACRO_DECLS_END);
    table.push('\n');
    // The literal is escaped for a Rust string, because the table holds newlines
    // and `|` and the crate must read it back byte for byte.
    let mut escaped = String::new();
    for ch in table.chars() {
        match ch {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '\n' => escaped.push_str("\\n"),
            other => escaped.push(other),
        }
    }
    let mut source = format!(
        "/// The declaration table this crate's loader reads (see `busty-macro-host`).\n\
         /// `index` is a byte offset; the answer is that byte, so the table is emitted\n\
         /// whether or not a loader ever asks.\n\
         pub fn __busty_proc_macro_decls(index: usize) -> usize {{\n    \
             crate::__busty_proc_macro_crate::table_byte(\"{escaped}\".as_bytes(), index)\n}}\n"
    );
    source.push_str(&proc_macro_expander_source(&declared));
    let Some(file) = s.sources.add("<proc-macro-registration>".to_owned(), source.clone()) else {
        s.diags.error(Code::UNSUPPORTED, Span::DUMMY, "more than 65,535 source files");
        return false;
    };
    busty_syntax::census::pause();
    let parsed = s.frontend.parse_file(file, &source, &mut s.diags);
    busty_syntax::census::resume();
    let Some(parsed) = parsed else { return false };
    items.extend(parsed.items);
    // The wrappers go into the module each derive lives in, after the crate root
    // has its dispatcher: a wrapper is `pub`, so the dispatcher's call is legal
    // across the privacy boundary the derive's own module draws.
    for (index, decl) in declared.iter().enumerate() {
        let source = format!(
            "pub fn busty_proc_macro_invoke_{index}(input: crate::__busty_proc_macro_crate::TokenStream) \
             -> crate::__busty_proc_macro_crate::TokenStream {{\n    {}(input)\n}}\n",
            decl.function
        );
        let Some(file) = s.sources.add(format!("<proc-macro-invoke-{index}>"), source.clone()) else {
            s.diags.error(Code::UNSUPPORTED, Span::DUMMY, "more than 65,535 source files");
            return false;
        };
        busty_syntax::census::pause();
        let parsed = s.frontend.parse_file(file, &source, &mut s.diags);
        busty_syntax::census::resume();
        let Some(parsed) = parsed else { return false };
        if !insert_items(items, &decl.module, parsed.items) {
            s.diags.error(
                Code::NOT_BUILT,
                Span::DUMMY,
                format!("the module of the derive `{}` was not found", decl.name),
            );
            return false;
        }
    }
    true
}

/// The crate-root half of a proc-macro build's expander: the request and answer
/// buffers, the three functions a loader calls, and the dispatcher that calls one
/// wrapper per declared derive.
///
/// The request arrives a byte at a time ([`PROC_MACRO_PUT_SYMBOL`]) rather than as
/// a pointer: this build hands no pointer to a caller, and a buffer inside the
/// dylib is one allocator's memory on both ends of the call. The answer leaves the
/// same way, through [`PROC_MACRO_ANSWER_SYMBOL`].
fn proc_macro_expander_source(declared: &[ProcMacroDecl]) -> String {
    let capacity = crate::prelude::PROC_MACRO_ANSWER_CAPACITY;
    let mut source = format!(
        "/// The pending request: the derive's name followed by the item's tokens. A\n\
         /// `static` because the loader writes it a byte at a time and nothing here\n\
         /// hands it a pointer into the caller's memory.\n\
         static mut BUSTY_PROC_MACRO_REQUEST: [u8; {capacity}] = [0; {capacity}];\n\
         \n\
         /// The last expansion's output. Read back the same way, a byte a call.\n\
         static mut BUSTY_PROC_MACRO_ANSWER: [u8; {capacity}] = [0; {capacity}];\n\
         \n\
         /// Store one byte of the pending request at `index`\n\
         /// (`crate::prelude::PROC_MACRO_PUT_SYMBOL`); `0` past the buffer.\n\
         pub fn busty_proc_macro_put_v1(index: usize, byte: usize) -> usize {{\n    \
             unsafe {{\n        \
                 if index < {capacity} {{\n            \
                     BUSTY_PROC_MACRO_REQUEST[index] = byte as u8;\n            \
                     return 1;\n        \
                 }}\n    \
             }}\n    \
             0\n\
         }}\n\
         \n\
         /// The byte at `index` of the last expansion's answer, or `0` past its end\n\
         /// (`crate::prelude::PROC_MACRO_ANSWER_SYMBOL`).\n\
         pub fn busty_proc_macro_answer_v1(index: usize) -> usize {{\n    \
             unsafe {{\n        \
                 if index < {capacity} {{\n            \
                     BUSTY_PROC_MACRO_ANSWER[index] as usize\n        \
                 }} else {{\n            \
                     0\n        \
                 }}\n    \
             }}\n\
         }}\n\
         \n\
         /// Copy `text` into the answer buffer and answer its length, or the\n\
         /// too-large sentinel when it does not fit.\n\
         fn busty_proc_macro_stow(text: &String) -> usize {{\n    \
             let bytes = text.as_bytes();\n    \
             unsafe {{\n        \
                 if bytes.len() >= {capacity} {{\n            \
                     return {too_large};\n        \
                 }}\n        \
                 let mut i = 0;\n        \
                 while i < bytes.len() {{\n            \
                     BUSTY_PROC_MACRO_ANSWER[i] = bytes[i];\n            \
                     i += 1;\n        \
                 }}\n    \
             }}\n    \
             bytes.len()\n\
         }}\n\
         \n\
         /// Whether the request's name is the one a dispatcher arm is for.\n\
         fn busty_proc_macro_named(name_len: usize, wanted: &[u8]) -> bool {{\n    \
             if name_len != wanted.len() {{\n        \
                 return false;\n    \
             }}\n    \
             let mut i = 0;\n    \
             while i < name_len {{\n        \
                 if unsafe {{ BUSTY_PROC_MACRO_REQUEST[i] }} != wanted[i] {{\n            \
                     return false;\n        \
                 }}\n        \
                 i += 1;\n    \
             }}\n    \
             true\n\
         }}\n\
         \n\
         unsafe extern \"C\" {{\n    \
             fn busty_proc_macro_active_enter() -> i32;\n    \
             fn busty_proc_macro_active_leave(was: i32);\n\
         }}\n\
         /// Expand one derive of this crate (`crate::prelude::PROC_MACRO_EXPAND_SYMBOL`):\n\
         /// the request holds the name's `name_len` bytes first, then the item's\n\
         /// `input_len` bytes. The answer is the length of the output token text, or\n\
         /// one of the sentinels in `crate::prelude`. Every position is `usize`\n\
         /// because this build refuses `extern \"C\"` functions.\n\
         pub fn busty_proc_macro_expand_v1(name_len: usize, input_len: usize) -> usize {{\n    \
             let was = unsafe {{ busty_proc_macro_active_enter() }};\n    \
             let answer = busty_proc_macro_expand_inner(name_len, input_len);\n    \
             unsafe {{ busty_proc_macro_active_leave(was) }};\n    \
             answer\n\
         }}\n\
         fn busty_proc_macro_expand_inner(name_len: usize, input_len: usize) -> usize {{\n    \
             let bytes: &[u8] = unsafe {{ &BUSTY_PROC_MACRO_REQUEST[name_len..name_len + input_len] }};\n    \
             let text = match core::str::from_utf8(bytes) {{\n        \
                 Ok(text) => text,\n        \
                 Err(_) => return {bad_input},\n    \
             }};\n    \
             let stream = match crate::__busty_proc_macro_crate::TokenStream::from_str_checked(text) {{\n        \
                 Ok(stream) => stream,\n        \
                 Err(_) => return {bad_input},\n    \
             }};\n",
        too_large = crate::prelude::PROC_MACRO_TOO_LARGE,
        bad_input = crate::prelude::PROC_MACRO_BAD_INPUT,
    );
    for (index, decl) in declared.iter().enumerate() {
        // The wrapper is in the derive's own module, so the call is written with the
        // same path the wrapper was inserted at.
        let mut invoke = String::from("crate");
        for segment in &decl.module {
            invoke.push_str("::");
            invoke.push_str(segment);
        }
        invoke.push_str(&format!("::busty_proc_macro_invoke_{index}"));
        source.push_str(&format!(
            "    if busty_proc_macro_named(name_len, b\"{}\") {{\n        \
                 let answer = format!(\"{{}}\", {invoke}(stream));\n        \
                 return busty_proc_macro_stow(&answer);\n    \
             }}\n",
            decl.name
        ));
    }
    source.push_str(&format!("    {}\n}}\n", crate::prelude::PROC_MACRO_NO_SUCH_MACRO));
    source
}

/// One `#[proc_macro_derive]` a crate declares: the name it is invoked by, its
/// helper attributes, and where the function that expands it lives.
struct ProcMacroDecl {
    name: String,
    helpers: Vec<String>,
    /// The module path to the function, empty at the crate root.
    module: Vec<String>,
    /// The expanding function's own name, which the wrapper in its module calls.
    function: String,
}

/// Every `#[proc_macro_derive(Name, attributes(…))]` a crate declares, in item
/// order. The payload is read by the one function that knows the grammar
/// (`busty_resolve::proc_macro_derive_spec`), and a malformed one is skipped here
/// because [`busty_resolve`] reports it when the item is registered: a diagnostic
/// written twice for one mistake is a mistake reported twice.
fn collect_proc_macro_derives(items: &[ItemTree], prefix: &mut Vec<String>, out: &mut Vec<ProcMacroDecl>) {
    for item in items {
        match &item.data {
            ItemData::Fn(function) => {
                for attr in &function.attrs.list {
                    if attr.path != "proc_macro_derive" {
                        continue;
                    }
                    if let Ok((name, helpers)) = busty_resolve::proc_macro_derive_spec(attr) {
                        out.push(ProcMacroDecl {
                            name,
                            helpers,
                            module: prefix.clone(),
                            function: function.name.clone(),
                        });
                    }
                }
            }
            ItemData::Mod(module) => {
                if let Some(inner) = &module.items {
                    prefix.push(module.name.clone());
                    collect_proc_macro_derives(inner, prefix, out);
                    prefix.pop();
                }
            }
            _ => {}
        }
    }
}

fn append_test_harness(s: &mut Session, items: &mut Vec<ItemTree>) -> bool {
    let mut tests: Vec<(String, String, bool)> = Vec::new();
    let mut prefix = Vec::new();
    collect_tests(items, &mut prefix, &mut tests);
    // Every test is called through a wrapper written in the test's *own* module:
    // a `#[test] fn` is private, and a compiler-generated `main` in the crate root
    // is not the module that may name it. The wrapper is `pub`, so the same call
    // is legal from the harness.
    // A chain of `pub` wrappers, one per module from the test's own up to the
    // root: the deepest calls the test, and each one above it calls the child
    // below, so no call crosses a privacy boundary the crate would not let a
    // parent module read.
    let mut calls: Vec<String> = Vec::new();
    for (index, (call, _, ignored)) in tests.iter().enumerate() {
        if *ignored {
            // `#[ignore]`: libtest does not run it and reports it in the same
            // summary line; a wrapper that called it would be a test the crate
            // asked not to run.
            calls.push(String::new());
            continue;
        }
        let mut segments: Vec<String> = call.split("::").map(str::to_owned).collect();
        let name = segments.pop().unwrap_or_else(|| call.clone());
        for depth in (0..=segments.len()).rev() {
            let body = match depth == segments.len() {
                true => format!("{name}();"),
                false => format!("{}::busty_test_harness_{index}_{}();", segments[depth], depth + 1),
            };
            let source = format!("pub fn busty_test_harness_{index}_{depth}() {{\n    {body}\n}}\n");
            let Some(file) = s.sources.add(format!("<test-wrapper-{index}-{depth}>"), source.clone()) else {
                s.diags.error(Code::UNSUPPORTED, Span::DUMMY, "more than 65,535 source files");
                return false;
            };
            let Some(parsed) = s.frontend.parse_file(file, &source, &mut s.diags) else {
                return false;
            };
            if !insert_items(items, &segments[..depth], parsed.items) {
                s.diags.error(Code::NOT_BUILT, Span::DUMMY, format!("the module of test `{call}` was not found"));
                return false;
            }
            if depth == 0 {
                calls.push(format!("busty_test_harness_{index}_0"));
            }
        }
    }
    // The harness has a name of its own and is made the entry point after
    // registration: a binary's `main` stays an ordinary function (rustc keeps it
    // too, so a test may call it), and only the entry differs.
    let mut source = String::from("fn busty_test_harness_main() {\n");
    source.push_str(&format!("    println!(\"running {} tests\");\n", tests.len()));
    let mut ignored = 0usize;
    for ((_, name, skip), wrapper) in tests.iter().zip(calls.iter()) {
        if *skip {
            ignored += 1;
            source.push_str(&format!("    println!(\"test {name} ... ignored\");\n"));
            continue;
        }
        source.push_str(&format!("    print!(\"test {name} ... \");\n"));
        source.push_str(&format!("    {wrapper}();\n"));
        source.push_str("    println!(\"ok\");\n");
    }
    source.push_str(&format!(
        "    println!(\"\\ntest result: ok. {} passed; 0 failed; {ignored} ignored; 0 measured; 0 filtered out; finished in 0.00s\");\n",
        tests.len() - ignored
    ));
    source.push_str("}\n");
    let Some(file) = s.sources.add("<test-harness>".to_owned(), source.clone()) else {
        s.diags.error(Code::UNSUPPORTED, Span::DUMMY, "more than 65,535 source files");
        return false;
    };
    let Some(mut parsed) = s.frontend.parse_file(file, &source, &mut s.diags) else {
        return false;
    };
    // The harness is parsed after the crate has been expanded, so its own
    // `println!`s would once have been expanded here. They are deferred bodies
    // now (stripped parses), so the item pass expands them like any other body
    // under their (empty) scope; this call expands only eager bodies among
    // them, of which there are none, and stays as the refusal check for a
    // harness shape that arrives eager.
    if !expand_bodies(&mut parsed.items, &mut *s.expansion, &mut s.diags) {
        return false;
    }
    items.extend(parsed.items);
    true
}

/// How deep a chain of derives may nest before its fixpoint is treated as
/// non-terminating. A derive that emits a struct carrying the same derive is legal
/// and expands to a fixpoint; one that does it forever is refused here rather than
/// expanded unrolled. This is a *depth*, not a budget: a file with a hundred structs
/// that each derive something is ordinary code, and every one of those chains is
/// one level deep.
const DERIVE_DEPTH_BOUND: usize = 64;

/// How many expansions one compilation may run in total. Generous, and refused
/// under its own message: a derive that emits several deriving items multiplies per
/// level, so a depth bound alone would let one crate ask for an unbounded amount of
/// work before it was reached.
const DERIVE_EXPANSION_LIMIT: usize = 4096;

/// One queued expansion: the derives on one item, the item itself — its tokens for
/// a proc macro and its shape for a builtin derive — and how many levels of
/// expansion produced it.
struct Pending {
    derives: Vec<Derive>,
    /// The item's tokens with its `#[derive]` attributes removed: what rustc hands
    /// a derive macro. Absent for an enum, which no proc-macro derive handles here.
    input: Option<String>,
    shape: PendingShape,
    depth: usize,
}

/// The item a derive is written from. A builtin derive reads the shape the
/// parser already read; a proc-macro derive reads the tokens.
enum PendingShape {
    Struct(Box<busty_syntax::StructTree>),
    Enum(Box<busty_syntax::EnumTree>),
    Union(Box<busty_syntax::StructTree>),
}

impl PendingShape {
    fn view(&self) -> crate::derive::Shape<'_> {
        match self {
            PendingShape::Struct(structure) => crate::derive::Shape::Struct(structure),
            PendingShape::Enum(enumeration) => crate::derive::Shape::Enum(enumeration),
            PendingShape::Union(structure) => crate::derive::Shape::Union(structure),
        }
    }
}

/// Expand every `#[derive(…)]` in the item list, appending the items the derives
/// produce — and expanding those too, because a derive may return an item that
/// itself carries a derive. Each produced item that carries derives joins the
/// worklist one level deeper, so the pass runs to a fixpoint rather than reading
/// the source once; `DERIVE_DEPTH_BOUND` caps one chain and
/// `DERIVE_EXPANSION_LIMIT` caps the whole crate, each refused under its own
/// message (`BUSTY004`, naming the macro and its crate) instead of expanding
/// unrolled.
///
/// A name the compiler declares itself is a **builtin derive**: it is written from
/// the item's own shape by [`crate::derive`] and appended as ordinary items, so
/// nothing downstream sees the attribute at all. A name the registry does not know
/// goes to the proc-macro path, and a name the registry refuses is refused here by
/// that name and reason rather than called undeclared.
///
/// Returns whether the phase finished. A refusal — the bound, a derive that
/// failed — is a diagnostic and a `false`: the caller stops the phase, so the run
/// does not lower the items that were produced up to the moment of the refusal and
/// bury the cause under the errors that follow from compiling them.
/// The proc-macro dylibs a direct dependency re-exported: an image records a
/// macro of a proc-macro crate under the path this crate's surface gave it,
/// with the dylib file the declaring crate linked it from, and a crate handed
/// only that dependency opens the file beside the archive that named it.
fn reexported_proc_macros(inv: &Invocation) -> Vec<(String, std::path::PathBuf)> {
    let mut out: Vec<(String, std::path::PathBuf)> = Vec::new();
    for extern_crate in &inv.externs {
        if extern_crate.is_proc_macro() {
            continue;
        }
        let Ok(bytes) = std::fs::read(meta_path(&extern_crate.path)) else { continue };
        let Ok(index) = busty_meta::read_meta(&bytes) else { continue };
        for item in &index.proc_macro_reexports {
            if out.iter().any(|(name, _)| name == &item.krate) {
                continue;
            }
            let candidate = inv
                .codegen
                .link_search
                .iter()
                .map(|dir| std::path::Path::new(dir).join(&item.dylib))
                .chain(extern_crate.path.parent().map(|dir| dir.join(&item.dylib)))
                .find(|path| path.is_file());
            if let Some(path) = candidate {
                out.push((item.krate.clone(), path));
            }
        }
    }
    out
}

fn expand_derives(items: &mut Vec<ItemTree>, inv: &Invocation, diags: &mut Diags) -> bool {
    let carried = |item: &ItemTree| -> Option<Pending> {
        match &item.data {
            ItemData::Struct(structure) if !structure.derives.is_empty() => Some(Pending {
                derives: structure.derives.clone(),
                input: Some(structure.input.clone()),
                shape: PendingShape::Struct(Box::new(structure.clone())),
                depth: 0,
            }),
            // A union carries derives like a struct, and its `Clone`/`Copy` pair
            // is what memchr's `SearcherKind` writes. `input` is left empty so a
            // proc-macro derive on a union is refused by name: this build's own
            // derives read the shape, and a foreign expander is handed a struct's
            // tokens only.
            ItemData::Union(structure) if !structure.derives.is_empty() => Some(Pending {
                derives: structure.derives.clone(),
                input: None,
                shape: PendingShape::Union(Box::new(structure.clone())),
                depth: 0,
            }),
            ItemData::Enum(enumeration) if !enumeration.derives.is_empty() => Some(Pending {
                derives: enumeration.derives.clone(),
                input: None,
                shape: PendingShape::Enum(Box::new(enumeration.clone())),
                depth: 0,
            }),
            _ => None,
        }
    };
    let mut worklist: std::collections::VecDeque<Pending> = items.iter().filter_map(carried).collect();
    if worklist.is_empty() {
        return true;
    }
    let errors_before = diags.errors();
    // The proc-macro crates this compilation has no `--extern` for but a
    // dependency re-exported: `clap::Parser` is `clap_derive::Parser`, and the
    // dylib its image named is opened beside the archive that carried it.
    let reexported = reexported_proc_macros(inv);
    let links_proc_macro = inv.externs.iter().any(|extern_crate| extern_crate.is_proc_macro()) || !reexported.is_empty();
    let mut host: Option<crate::macros::ProcMacros> = None;
    let mut helpers_by_derive: std::collections::HashMap<String, Vec<String>> = std::collections::HashMap::new();
    let cfg = busty_syntax::CfgSet::for_target(&inv.cfgs);
    let mut expanded = 0usize;
    while let Some(Pending { derives, input, shape, depth }) = worklist.pop_front() {
        let mut made: Vec<ItemTree> = Vec::new();
        let mut builtin: Vec<&Derive> = Vec::new();
        for derive in &derives {
            match crate::derive::registry(&derive.name) {
                crate::derive::Registered::Builtin(_) => builtin.push(derive),
                crate::derive::Registered::Foreign => {
                    // A derive with no proc-macro crate linked is a missing
                    // dependency, not a macro that answered nothing: refused by
                    // name rather than dropped.
                    if !links_proc_macro || input.is_none() {
                        let reason = match links_proc_macro {
                            false => "is not declared by any proc-macro crate this compilation links (none is linked)",
                            true => "is not declared by any proc-macro crate this compilation links, and this build expands a proc-macro derive on a struct only",
                        };
                        diags.error(
                            Code::UNSUPPORTED,
                            derive.span,
                            format!("the derive `{}` {reason}", derive.path),
                        );
                        continue;
                    }
                    if host.is_none() {
                        match crate::macros::ProcMacros::open_with(inv, &reexported, diags) {
                            Some(opened) => host = Some(opened),
                            None => return false,
                        }
                    }
                    if depth >= DERIVE_DEPTH_BOUND || expanded == DERIVE_EXPANSION_LIMIT {
                        let macros = host.as_mut().expect("the host was opened above");
                        let why = match depth >= DERIVE_DEPTH_BOUND {
                            true => format!(
                                "produced an item that carries a derive {DERIVE_DEPTH_BOUND} levels deep: refusing rather than expanding without a bound"
                            ),
                            false => format!(
                                "ran {DERIVE_EXPANSION_LIMIT} expansions in one crate and was still producing items that carry derives: refusing rather than expanding without a bound"
                            ),
                        };
                        diags.error(
                            Code::MACRO_FAILED,
                            derive.span,
                            format!("the derive `{}` from crate `{}` {why}", derive.path, deriver_crate(macros, derive)),
                        );
                        return false;
                    }
                    let macros = host.as_mut().expect("the host was opened above");
                    expanded += 1;
                    let helpers = macros.helper_attributes(derive);
                    if !helpers.is_empty() {
                        helpers_by_derive.insert(derive.name.clone(), helpers);
                    }
                    let tokens = input.as_deref().unwrap_or("");
                    if let Some(mut written) = expand_one(macros, derive, tokens, &cfg, diags) {
                        for item in &written {
                            if let Some(inner) = carried(item) {
                                worklist.push_back(Pending { depth: depth + 1, ..inner });
                            }
                        }
                        made.append(&mut written);
                    }
                }
            }
        }
        // The builtin derives on this item, all at once: a derive is written from
        // the shape the item has, and the shapes rustc's derives refuse by a code
        // (`E0204`, `E0277`) are refused with that code here.
        if !builtin.is_empty() {
            let span = builtin[0].span;
            match crate::derive::expand(&shape.view(), &derives) {
                Ok(source) => match busty_syntax::parse_items(&source, span, &cfg) {
                    Ok(mut written) => {
                        let origin = format!("`#[derive({})]`", builtin.iter().map(|derive| derive.name.as_str()).collect::<Vec<_>>().join(", "));
                        for item in &mut written {
                            item.origin = Some(Box::new(origin.clone()));
                        }
                        made.append(&mut written);
                    }
                    Err(error) => {
                        diags.error(
                            Code::NOT_BUILT,
                            span,
                            format!("the impl a builtin derive wrote does not parse as items: {error}"),
                        );
                        return false;
                    }
                },
                Err((builtin, refusal)) => {
                    // The diagnostic points at the *name the source wrote*, not at
                    // the first derive in the list: `#[derive(Clone, Copy)]` that
                    // fails on `Copy` must underline `Copy`.
                    let at = derives.iter().find(|derive| derive.name == builtin.name()).map(|derive| derive.span).unwrap_or(span);
                    diags.error(refusal.code, at, refusal.message);
                }
            }
        }
        if !made.is_empty() {
            // A derive's items land in this module where the item that named the
            // derive stood, so they take that item's place: a body a derive writes
            // resolves in its module against the definitions that item could see,
            // and not against a `macro_rules!` written below it.
            let scope = items
                .iter()
                .filter(|item| item.span.lo <= derives[0].span.lo)
                .filter_map(|item| item.scope.clone().map(|scope| (item.span.lo, scope)))
                .max_by_key(|(lo, _)| *lo)
                .map(|(_, scope)| scope);
            if let Some(scope) = scope {
                for item in &mut made {
                    stamp_scope(item, &scope);
                }
            }
            items.extend(made);
        }
    }
    strip_helper_attributes(items, &helpers_by_derive);
    diags.errors() == errors_before
}

/// A derive's helper attributes are inert marks its own expansion reads: leaving
/// them on the item makes the resolver judge them as unclassified attributes.
/// Removing them after the derive ran is what rustc's expansion leaves behind.
fn strip_helper_attributes(items: &mut [ItemTree], helpers: &std::collections::HashMap<String, Vec<String>>) {
    if helpers.is_empty() {
        return;
    }
    for item in items {
        let derives: Vec<String> = match &item.data {
            ItemData::Struct(structure) | ItemData::Union(structure) => {
                structure.derives.iter().map(|derive| derive.name.clone()).collect()
            }
            ItemData::Enum(enumeration) => enumeration.derives.iter().map(|derive| derive.name.clone()).collect(),
            _ => continue,
        };
        let mut names: Vec<String> = Vec::new();
        for derive in &derives {
            if let Some(helpers) = helpers.get(derive) {
                for helper in helpers {
                    if !names.contains(helper) {
                        names.push(helper.clone());
                    }
                }
            }
        }
        if names.is_empty() {
            continue;
        }
        let keep = |attr: &busty_syntax::Attr| !names.iter().any(|name| name == &attr.path);
        item.attrs.list.retain(keep);
        match &mut item.data {
            ItemData::Struct(structure) | ItemData::Union(structure) => structure.attrs.list.retain(keep),
            ItemData::Enum(enumeration) => enumeration.attrs.list.retain(keep),
            _ => {}
        }
    }
}

/// Stamp the items a derive wrote with the scope of the module they landed in, and
/// their module's own items with the module they wrote: a body is expanded in its
/// own pass, and an unstamped item would let a call resolve in any module.
fn stamp_scope(item: &mut ItemTree, scope: &busty_syntax::MacroScope) {
    item.scope.get_or_insert_with(|| scope.clone());
    let outer = item.scope.clone().unwrap_or_else(|| scope.clone());
    match &mut item.data {
        ItemData::Mod(tree) => {
            if let Some(nested) = &mut tree.items {
                let inner = busty_syntax::MacroScope { modules: {
                    let mut modules = (*outer.modules).clone();
                    modules.push(tree.name.clone());
                    std::sync::Arc::new(modules)
                }, seq: outer.seq };
                for item in nested.iter_mut() {
                    stamp_scope(item, &inner);
                }
            }
        }
        _ => {}
    }
}

/// The crate that declares `derive`, for a diagnostic that must name it even
/// though no expansion happened.
fn deriver_crate(macros: &mut crate::macros::ProcMacros, derive: &Derive) -> String {
    macros.resolve(derive).map(|resolved| resolved.krate).unwrap_or_else(|_| "unknown".to_owned())
}

/// One derive: resolve it to its crate, ask the host, parse the tokens.
fn expand_one(
    macros: &mut crate::macros::ProcMacros,
    derive: &Derive,
    input: &str,
    cfg: &busty_syntax::CfgSet,
    diags: &mut Diags,
) -> Option<Vec<ItemTree>> {
    let resolved = match macros.resolve(derive) {
        Ok(resolved) => resolved,
        Err(error) => {
            crate::macros::report(diags, &error, derive.span);
            return None;
        }
    };
    let tokens = match macros.expand(&resolved, input) {
        Ok(tokens) => tokens,
        Err(error) => {
            crate::macros::report(diags, &error, derive.span);
            return None;
        }
    };
    match busty_syntax::parse_items(&tokens, derive.span, cfg) {
        Ok(mut items) => {
            let origin = format!("`#[derive({})]` from crate `{}`", derive.path, resolved.krate);
            for item in &mut items {
                item.origin = Some(Box::new(origin.clone()));
            }
            Some(items)
        }
        Err(error) => {
            diags.error(
                Code::MACRO_FAILED,
                derive.span,
                format!(
                    "the tokens `#[derive({})]` from crate `{}` produced do not parse as items: {error}",
                    derive.path, resolved.krate
                ),
            );
            None
        }
    }
}

/// Why an item is refused, in the sentence the diagnostic carries: the item's
/// kind, and the macro that produced it when a macro did.
fn refuse_item(item: &ItemTree) -> Option<(Span, String)> {
    // The kinds this layer compiles: a function, a struct or enum in the shapes
    // registration accepts, an inherent `impl`, and the macro items expansion has
    // already answered for.
    match item.kind {
        busty_syntax::ItemKind::Fn
        | busty_syntax::ItemKind::Struct
        | busty_syntax::ItemKind::Union
        | busty_syntax::ItemKind::Enum
        | busty_syntax::ItemKind::Trait
        | busty_syntax::ItemKind::Impl
        | busty_syntax::ItemKind::Mod
        | busty_syntax::ItemKind::Use
        | busty_syntax::ItemKind::MacroDef
        | busty_syntax::ItemKind::MacroCall
        | busty_syntax::ItemKind::Const
        | busty_syntax::ItemKind::Static
        | busty_syntax::ItemKind::Type
        | busty_syntax::ItemKind::ExternCrate => return None,
        _ => {}
    }
    let what = item.kind.describe();
    let refused = match &item.origin {
        Some(origin) => format!(
            "{origin} produced {what}, which this build does not implement; a crate here holds functions, structs, unions, enums, traits, impl blocks, modules, imports, constants, statics, type aliases, macro definitions and invocations, and `extern crate` items"
        ),
        None => format!(
            "{what} is not implemented in this build; a crate here holds functions, structs, unions, enums, traits, impl blocks, modules, imports, constants, statics, type aliases, macro definitions and invocations, and `extern crate` items"
        ),
    };
    Some((item.span, refused))
}

/// Lower one list of items into the store, modules and all. Every item is a def;
/// a function is also a body, whose HIR rows are its statements and whose statement
/// tree the item pass reads and drops.
///
/// The store keeps one row per item and one per statement — the spans, the kinds
/// and the counts the budget and the diagnostics are written in — while the
/// statement *tree* (the expressions, their types and their control flow) is
/// per-item state held between lowering and codegen. That is the residency rule
/// the measured 201.1 kB per body is a statement about: a body's tree exists for
/// one item, and is dropped when that item's object does.
///
/// **The tree is moved, not copied.** A body's tree is taken out of the parsed
/// item list here and put in [`Session::bodies`], where the item pass takes it in
/// turn; a lowering that cloned it instead left the whole AST resident twice,
/// once in the parsed list and once in the body table, for every item that had not
/// been checked yet. Nothing after this point reads a body out of the parsed tree
/// — registration reads signatures, the `const fn` table was taken from the trees
/// before this step, and the item pass reads the body table — so an empty tree left
/// behind is the invariant rather than a loss. A body that is
/// still in the parsed list when the compile ends is what
/// `scripts/retention_probe.py`'s `ast` row measures.
///
/// The order is registration's: a module's own row, then its items. Registration
/// pairs a signature with the def this walk wrote, so the two must agree.
fn lower(s: &mut Session, items: &mut [ItemTree]) {
    // A prelude's bodies are lowered like any other item's, because some of them
    // are real programs: `std::sync`'s `Arc::clone` is an atomic add, and
    // `Option::is_none` is a `match`. What keeps a stub out of the output is the
    // work list, not this step: a body no crate reaches is never checked, never
    // emitted, and is exempt from the "lowered and never emitted" check by the same
    // schedule.
    for item in items.iter_mut() {
        match &mut item.data {
            ItemData::Fn(f) => {
                let name = s.store.intern_str(&f.name);
                let def = s.store.add_def(DefRow {
                    span_lo: item.span.lo,
                    file: item.span.file,
                    name,
                    kind: def_kind::FN,
                    sig: sig_bits(f),
                    parent: 0,
                });
                s.store.push_hir(HirNode { kind: hir_kind::FN_ITEM, span: item.span, def });
                // A declaration in an `extern` block names another object's
                // symbol and has no body: its def row is all there is to write, and
                // a body row for it would be a body nothing ever checks or emits.
                if f.foreign {
                    continue;
                }
                let params: Vec<ParamName> = f
                    .params
                    .iter()
                    .map(|param| ParamName {
                        name: param.name.clone(),
                        mutable: param.mutable,
                        span: param.span,
                    })
                    .collect();
                let scope = item.scope.clone();
                lower_body(s, def, f, params, scope);
            }
            ItemData::Trait(tree) => {
                // A trait declares names and promises bodies it has none of: the
                // def row carries its span, and registration reads the tree. A
                // method the declaration *did* give a body is an item like any
                // other — a def of its own and a body the item pass checks per
                // instantiation, exactly as a generic function's — because an
                // impl may leave it out and the call then runs this body.
                let name = s.store.intern_str(&tree.name);
                let def = s.store.add_def(DefRow {
                    span_lo: item.span.lo,
                    file: item.span.file,
                    name,
                    kind: def_kind::TRAIT,
                    sig: 0,
                    parent: 0,
                });
                s.store.push_hir(HirNode { kind: hir_kind::OTHER_ITEM, span: item.span, def });
                for method in &mut tree.methods {
                    if !method.has_default {
                        continue;
                    }
                    let name = s.store.intern_str(&method.f.name);
                    let method_def = s.store.add_def(DefRow {
                        span_lo: method.f.name_span.lo,
                        file: method.f.name_span.file,
                        name,
                        kind: def_kind::METHOD,
                        sig: sig_bits(&method.f),
                        parent: def,
                    });
                    s.store.push_hir(HirNode { kind: hir_kind::FN_ITEM, span: item.span, def: method_def });
                    let mut params = Vec::with_capacity(method.f.params.len() + 1);
                    if method.f.receiver.is_some() {
                        params.push(ParamName {
                            name: "self".to_owned(),
                            mutable: true,
                            span: method.f.receiver.map(|receiver| receiver.span).unwrap_or(item.span),
                        });
                    }
                    params.extend(method.f.params.iter().map(|param| ParamName {
                        name: param.name.clone(),
                        mutable: param.mutable,
                        span: param.span,
                    }));
                    let scope = item.scope.clone();
                    lower_body(s, method_def, &mut method.f, params, scope);
                }
            }
            ItemData::Impl(tree) => {
                // One row for the block, then one def and one body per method:
                // a method is a function whose first parameter is its receiver,
                // and the item pass checks and emits it like any other.
                let def = s.store.add_def(DefRow {
                    span_lo: item.span.lo,
                    file: item.span.file,
                    name: 0,
                    kind: def_kind::IMPL,
                    sig: 0,
                    parent: 0,
                });
                s.store.push_hir(HirNode { kind: hir_kind::OTHER_ITEM, span: item.span, def });
                for method in &mut tree.methods {
                    let name = s.store.intern_str(&method.name);
                    let method_def = s.store.add_def(DefRow {
                        span_lo: method.name_span.lo,
                        file: method.name_span.file,
                        name,
                        kind: def_kind::METHOD,
                        sig: sig_bits(method),
                        parent: def,
                    });
                    s.store.push_hir(HirNode { kind: hir_kind::FN_ITEM, span: item.span, def: method_def });
                    // `self` is binding 0, so a method body names it like a
                    // parameter. It is declared assignable: a write goes through
                    // the receiver's `&mut`, not through this binding.
                    let mut params = Vec::with_capacity(method.params.len() + 1);
                    if method.receiver.is_some() {
                        params.push(ParamName {
                            name: "self".to_owned(),
                            mutable: true,
                            span: method.receiver.map(|receiver| receiver.span).unwrap_or(item.span),
                        });
                    }
                    params.extend(method.params.iter().map(|param| ParamName {
                        name: param.name.clone(),
                        mutable: param.mutable,
                        span: param.span,
                    }));
                    let scope = item.scope.clone();
                    lower_body(s, method_def, method, params, scope);
                }
            }
            ItemData::Struct(structure) => {
                let name = s.store.intern_str(&structure.name);
                let def = s.store.add_def(DefRow {
                    span_lo: item.span.lo,
                    file: item.span.file,
                    name,
                    kind: def_kind::STRUCT,
                    sig: 0,
                    parent: 0,
                });
                s.store.push_hir(HirNode { kind: hir_kind::STRUCT_ITEM, span: item.span, def });
            }
            // A union's row is a struct's: registration pairs the two walks by the
            // item's span, and its def kind is what says the fields share offset 0.
            ItemData::Union(structure) => {
                let name = s.store.intern_str(&structure.name);
                let def = s.store.add_def(DefRow {
                    span_lo: item.span.lo,
                    file: item.span.file,
                    name,
                    kind: def_kind::UNION,
                    sig: 0,
                    parent: 0,
                });
                s.store.push_hir(HirNode { kind: hir_kind::STRUCT_ITEM, span: item.span, def });
            }
            ItemData::Enum(enumeration) => {
                let name = s.store.intern_str(&enumeration.name);
                let def = s.store.add_def(DefRow {
                    span_lo: item.span.lo,
                    file: item.span.file,
                    name,
                    kind: def_kind::ENUM,
                    sig: 0,
                    parent: 0,
                });
                s.store.push_hir(HirNode { kind: hir_kind::OTHER_ITEM, span: item.span, def });
            }
            ItemData::Mod(tree) => {
                // A module is a def of its own — the row registration names it by —
                // and its items are defs of the module inside it.
                let name = s.store.intern_str(&tree.name);
                let def = s.store.add_def(DefRow {
                    span_lo: item.span.lo,
                    file: item.span.file,
                    name,
                    kind: def_kind::MOD,
                    sig: 0,
                    parent: 0,
                });
                s.store.push_hir(HirNode { kind: hir_kind::OTHER_ITEM, span: item.span, def });
                if let Some(nested) = &mut tree.items {
                    lower(s, nested);
                }
            }
            ItemData::Const(constant) => {
                let name = s.store.intern_str(&constant.name);
                let def = s.store.add_def(DefRow {
                    span_lo: item.span.lo,
                    file: item.span.file,
                    name,
                    kind: def_kind::CONST,
                    sig: 0,
                    parent: 0,
                });
                s.store.push_hir(HirNode { kind: hir_kind::OTHER_ITEM, span: item.span, def });
            }
            // A type alias has no body: it is a name in the store whose right-hand
            // side the resolver expands at every use. The def row is `ALIAS` so the
            // resolver's def index finds it by its span and reads it as one.
            ItemData::TypeAlias(a) => {
                let name = s.store.intern_str(&a.name);
                let def = s.store.add_def(DefRow {
                    span_lo: item.span.lo,
                    file: item.span.file,
                    name,
                    kind: def_kind::ALIAS,
                    sig: 0,
                    parent: 0,
                });
                s.store.push_hir(HirNode { kind: hir_kind::OTHER_ITEM, span: item.span, def });
            }
            ItemData::Use(_) | ItemData::Other | ItemData::Macro(_) | ItemData::ExternCrate { .. } => {
                let def = s.store.add_def(DefRow {
                    span_lo: item.span.lo,
                    file: item.span.file,
                    name: 0,
                    kind: item_kind(item.kind),
                    sig: 0,
                    parent: 0,
                });
                s.store.push_hir(HirNode { kind: item_hir_kind(item.kind), span: item.span, def });
            }
        }
    }
}

/// Pack the parsed tree to its live length, and give back the two fields that only
/// a macro expansion reads.
///
/// The tree this phase registers from is not a payload of that size: it is a
/// `Vec` per module grown one item at a time, a `Vec` per `impl` grown one method
/// at a time, and a `String` per name grown one byte at a time, each of which
/// keeps up to twice what it holds. At `tier:100k` the tree is 31.5 MB of the 57 MB
/// live at the resolve boundary — more than half of it, and the boundary a
/// `--emit=metadata` build (`cargo check`) peaks at — and about 13 MB of that is
/// slack. The tree is resident until registration is over, so packing it here
/// costs one copy of each row and gives that slack back before the passes that
/// read it. It changes no value: the same rows are read by the same passes below.
///
/// `derives` and `input` are the other half of the same argument: they are what
/// expansion hands a derive macro — the list of derives, and the item's own source
/// text with them removed — and expansion is finished by the time this runs. Both
/// go back here for every struct and enum, whether or not the crate derived
/// anything.
///
/// This is a capacity change and nothing else. Every field keeps its contents, and
/// the walk visits exactly the nodes [`walk_items`] does.
fn compact_tree(items: &mut Vec<ItemTree>) {
    items.shrink_to_fit();
    for item in items.iter_mut() {
        compact_attrs(&mut item.attrs);
        if let Some(origin) = &mut item.origin {
            origin.shrink_to_fit();
        }
        if let Some(scope) = &mut item.scope {
            // The path is shared with every item in its module, so it is only this
            // walk's to trim where nothing else still points at it.
            if let Some(modules) = std::sync::Arc::get_mut(&mut scope.modules) {
                modules.shrink_to_fit();
                for module in modules.iter_mut() {
                    module.shrink_to_fit();
                }
            }
        }
        match &mut item.data {
            ItemData::Fn(f) => compact_fn(f),
            ItemData::Struct(structure) => {
                structure.name.shrink_to_fit();
                structure.fields.shrink_to_fit();
                for field in &mut structure.fields {
                    compact_field(field);
                }
                compact_generics(&mut structure.generics);
                compact_attrs(&mut structure.attrs);
                // What a derive macro was handed, and which derives asked for it:
                // expansion has already produced their items.
                structure.derives = Vec::new();
                structure.input = String::new();
            }
            ItemData::Union(structure) => {
                structure.name.shrink_to_fit();
                structure.fields.shrink_to_fit();
                for field in &mut structure.fields {
                    compact_field(field);
                }
                compact_generics(&mut structure.generics);
                compact_attrs(&mut structure.attrs);
                structure.derives = Vec::new();
                structure.input = String::new();
            }
            ItemData::Enum(enumeration) => {
                enumeration.name.shrink_to_fit();
                enumeration.variants.shrink_to_fit();
                for variant in &mut enumeration.variants {
                    variant.name.shrink_to_fit();
                    variant.fields.shrink_to_fit();
                    for field in &mut variant.fields {
                        compact_field(field);
                    }
                }
                compact_generics(&mut enumeration.generics);
                compact_attrs(&mut enumeration.attrs);
                enumeration.derives = Vec::new();
            }
            ItemData::Trait(tree) => {
                tree.name.shrink_to_fit();
                compact_generics(&mut tree.generics);
                compact_bounds(&mut tree.supertraits);
                tree.methods.shrink_to_fit();
                for method in &mut tree.methods {
                    compact_fn(&mut method.f);
                }
                tree.consts.shrink_to_fit();
                for constant in &mut tree.consts {
                    compact_const(constant);
                }
                tree.assoc_types.shrink_to_fit();
                for assoc in &mut tree.assoc_types {
                    assoc.name.shrink_to_fit();
                    compact_bounds(&mut assoc.bounds);
                    if let Some(reason) = &mut assoc.unsupported {
                        reason.shrink_to_fit();
                    }
                }
                compact_attrs(&mut tree.attrs);
            }
            ItemData::Impl(tree) => {
                compact_ty(&mut tree.self_ty);
                if let Some(path) = &mut tree.trait_path {
                    path.shrink_to_fit();
                }
                tree.trait_args.shrink_to_fit();
                for argument in &mut tree.trait_args {
                    compact_ty(argument);
                }
                if let Some(reason) = &mut tree.trait_args_unsupported {
                    reason.shrink_to_fit();
                }
                tree.methods.shrink_to_fit();
                for method in &mut tree.methods {
                    compact_fn(method);
                }
                tree.consts.shrink_to_fit();
                for constant in &mut tree.consts {
                    compact_const(constant);
                }
                tree.assoc_types.shrink_to_fit();
                for assoc in &mut tree.assoc_types {
                    assoc.name.shrink_to_fit();
                    compact_ty(&mut assoc.ty);
                }
                compact_generics(&mut tree.generics);
                compact_attrs(&mut tree.attrs);
            }
            ItemData::Mod(tree) => {
                tree.name.shrink_to_fit();
                if let Some(inner) = &mut tree.items {
                    compact_tree(inner);
                }
            }
            ItemData::Use(tree) => {
                compact_attrs(&mut tree.attrs);
                tree.leaves.shrink_to_fit();
                for leaf in &mut tree.leaves {
                    leaf.segments.shrink_to_fit();
                    for segment in &mut leaf.segments {
                        segment.shrink_to_fit();
                    }
                    if let Some(alias) = &mut leaf.alias {
                        alias.shrink_to_fit();
                    }
                }
            }
            ItemData::TypeAlias(alias) => {
                alias.name.shrink_to_fit();
                compact_generics(&mut alias.generics);
            }
            ItemData::Const(constant) => compact_const(constant),
            ItemData::Macro(path) => path.shrink_to_fit(),
            ItemData::ExternCrate { krate, bind, .. } => {
                krate.shrink_to_fit();
                bind.shrink_to_fit();
            }
            ItemData::Other => {}
        }
    }
}

fn compact_fn(f: &mut busty_syntax::FnTree) {
    f.name.shrink_to_fit();
    f.params.shrink_to_fit();
    for param in &mut f.params {
        param.name.shrink_to_fit();
        compact_ty(&mut param.ty);
    }
    compact_ty(&mut f.ret);
    compact_generics(&mut f.generics);
    compact_attrs(&mut f.attrs);
}

fn compact_field(field: &mut busty_syntax::FieldTree) {
    if let Some(name) = &mut field.name {
        name.shrink_to_fit();
    }
    compact_ty(&mut field.ty);
}

fn compact_const(constant: &mut busty_syntax::ConstTree) {
    constant.name.shrink_to_fit();
    compact_attrs(&mut constant.attrs);
    compact_ty(&mut constant.ty);
}

fn compact_attrs(attrs: &mut busty_syntax::Attrs) {
    if attrs.is_empty() {
        return;
    }
    attrs.list.shrink_to_fit();
    for attr in &mut attrs.list {
        attr.path.shrink_to_fit();
        attr.args.shrink_to_fit();
    }
}

fn compact_generics(generics: &mut busty_syntax::GenericsTree) {
    if generics.is_empty() {
        return;
    }
    generics.params.shrink_to_fit();
    for param in &mut generics.params {
        param.name.shrink_to_fit();
        compact_bounds(&mut param.bounds);
        if let Some(ty) = &mut param.const_ty {
            compact_ty(ty);
        }
    }
    if let Some(reason) = &mut generics.unsupported {
        reason.shrink_to_fit();
    }
    generics.where_preds.shrink_to_fit();
    for predicate in &mut generics.where_preds {
        match &mut predicate.target {
            busty_syntax::WhereTarget::Param(name) | busty_syntax::WhereTarget::Other(name) => {
                name.shrink_to_fit();
            }
            busty_syntax::WhereTarget::SelfType => {}
        }
        compact_bounds(&mut predicate.bounds);
    }
}

fn compact_bounds(bounds: &mut Vec<busty_syntax::BoundTree>) {
    bounds.shrink_to_fit();
    for bound in bounds.iter_mut() {
        match bound {
            busty_syntax::BoundTree::Trait(name)
            | busty_syntax::BoundTree::Lifetime(name)
            | busty_syntax::BoundTree::Maybe(name) => {
                name.shrink_to_fit();
            }
            busty_syntax::BoundTree::Call { name, params, ret } => {
                name.shrink_to_fit();
                params.shrink_to_fit();
                for param in params.iter_mut() {
                    compact_ty(param);
                }
                compact_ty(ret);
            }
            busty_syntax::BoundTree::Assoc { name, bindings } => {
                name.shrink_to_fit();
                bindings.shrink_to_fit();
                for (bound_name, ty) in bindings.iter_mut() {
                    bound_name.shrink_to_fit();
                    compact_ty(ty);
                }
            }
            busty_syntax::BoundTree::Applied { name, args, bindings }
            | busty_syntax::BoundTree::HigherRanked { name, args, bindings } => {
                name.shrink_to_fit();
                args.shrink_to_fit();
                for argument in args.iter_mut() {
                    compact_ty(argument);
                }
                bindings.shrink_to_fit();
                for (bound_name, ty) in bindings.iter_mut() {
                    bound_name.shrink_to_fit();
                    compact_ty(ty);
                }
            }
            busty_syntax::BoundTree::Unsupported(text) => text.shrink_to_fit(),
            busty_syntax::BoundTree::Static => {}
        }
    }
}

fn compact_ty(ty: &mut busty_syntax::TySrc) {
    use busty_syntax::{TySrc, ArrayLen};
    match ty {
        TySrc::Named(name) | TySrc::ConstParam(name) | TySrc::Unsupported(name) => name.shrink_to_fit(),
        TySrc::Path(segments) => {
            segments.shrink_to_fit();
            for segment in segments.iter_mut() {
                segment.shrink_to_fit();
            }
        }
        TySrc::App { name, args } => {
            name.shrink_to_fit();
            args.shrink_to_fit();
            for argument in args.iter_mut() {
                compact_ty(argument);
            }
        }
        TySrc::Ref { of, .. } | TySrc::Slice { of, .. } | TySrc::Ptr { of, .. } => compact_ty(of),
        TySrc::Array { elem, len } => {
            compact_ty(elem);
            match len {
                ArrayLen::Param(name) => name.shrink_to_fit(),
                ArrayLen::Assoc(a) => {
                    let busty_syntax::ArrayAssoc { self_ty, trait_path, name } = &mut **a;
                    compact_ty(self_ty);
                    if let Some(path) = trait_path {
                        path.shrink_to_fit();
                        for segment in path.iter_mut() {
                            segment.shrink_to_fit();
                        }
                    }
                    name.shrink_to_fit();
                }
                ArrayLen::Lit(_) | ArrayLen::Expr(_) => {}
            }
        }
        TySrc::Fn { params, ret, .. } => {
            params.shrink_to_fit();
            for param in params.iter_mut() {
                compact_ty(param);
            }
            compact_ty(ret);
        }
        TySrc::Qualified(q) => {
            let busty_syntax::QualifiedTy { self_ty, trait_path, trait_args, name } = &mut **q;
            compact_ty(self_ty);
            trait_path.shrink_to_fit();
            for segment in trait_path.iter_mut() {
                segment.shrink_to_fit();
            }
            trait_args.shrink_to_fit();
            for arg in trait_args.iter_mut() {
                compact_ty(arg);
            }
            name.shrink_to_fit();
        }
        TySrc::Dyn(d) => {
            let busty_syntax::DynTy { path, args, bounds, bindings } = &mut **d;
            path.shrink_to_fit();
            args.shrink_to_fit();
            for arg in args.iter_mut() {
                compact_ty(arg);
            }
            bindings.shrink_to_fit();
            for (name, ty) in bindings.iter_mut() {
                name.shrink_to_fit();
                compact_ty(ty);
            }
            for segment in path.iter_mut() {
                segment.shrink_to_fit();
            }
            bounds.shrink_to_fit();
            for bound in bounds.iter_mut() {
                match bound {
                    busty_syntax::DynBound::Lifetime(name) => name.shrink_to_fit(),
                    busty_syntax::DynBound::Trait(segments) => {
                        segments.shrink_to_fit();
                        for segment in segments.iter_mut() {
                            segment.shrink_to_fit();
                        }
                    }
                }
            }
        }
        TySrc::Tuple(elements) => {
            elements.shrink_to_fit();
            for element in elements.iter_mut() {
                compact_ty(element);
            }
        }
        TySrc::ConstExpr(expr) => compact_const_arg(expr),
        _ => {}
    }
}

fn compact_const_arg(expr: &mut busty_syntax::ConstArgExpr) {
    match expr {
        busty_syntax::ConstArgExpr::Path(segments) => {
            segments.shrink_to_fit();
            for segment in segments.iter_mut() {
                segment.shrink_to_fit();
            }
        }
        busty_syntax::ConstArgExpr::Unary(_, inner) => compact_const_arg(inner),
        busty_syntax::ConstArgExpr::Binary(_, left, right) => {
            compact_const_arg(left);
            compact_const_arg(right);
        }
        busty_syntax::ConstArgExpr::Cast(value, ty) => {
            compact_const_arg(value);
            compact_ty(ty);
        }
        busty_syntax::ConstArgExpr::Int(_) => {}
    }
}

/// Visit every item in a tree, a module's own items included, in the order
/// lowering and registration share.
fn walk_items<'a>(items: &'a [ItemTree], visit: &mut impl FnMut(&'a ItemTree)) {
    for item in items {
        visit(item);
        if let ItemData::Mod(tree) = &item.data {
            if let Some(nested) = &tree.items {
                walk_items(nested, visit);
            }
        }
    }
}

/// Expand every body in the crate, writing each back where it was read.
fn expand_bodies(items: &mut [ItemTree], expansion: &mut dyn Expand, diags: &mut Diags) -> bool {
    let mut ok = true;
    for item in items.iter_mut() {
        // The item's place is the scope its body's calls resolve in, and the
        // directory it was read from is where its own relative paths resolve: an
        // item spliced out of another file by `include!` carries that file's
        // directory, because the spliced text keeps the invocation's span.
        expansion.set_scope(item.scope.clone());
        expansion.set_item_dir(item.dir.as_deref().map(|dir| dir.as_path()));
        match &mut item.data {
            // A deferred body has no tree to expand yet: the item pass
            // re-reads it and expands it there, under this item's scope.
            // Expanding an empty tree here would expand nothing and claim
            // the work was done.
            ItemData::Fn(f) if f.body_span.is_none() => match expansion.expand_body(&f.body, diags) {
                Some(body) => f.body = body,
                None => ok = false,
            },
            ItemData::Impl(tree) => {
                for method in &mut tree.methods {
                    if method.body_span.is_some() {
                        continue;
                    }
                    match expansion.expand_body(&method.body, diags) {
                        Some(body) => method.body = body,
                        None => ok = false,
                    }
                }
            }
            // A constant's initialiser is a body in everything but shape
            // (`const _: () = { assert!(…); }`): its macros expand under the
            // item's scope exactly as a function's do, or the checker meets an
            // unexpanded invocation it must refuse by name. The initialiser
            // rides in as a block tail and comes back out the same way.
            ItemData::Const(constant) => {
                if let Some(value) = &constant.value {
                    let wrap = busty_syntax::BodyTree::new(busty_syntax::BodyInner { stmts: Vec::new(), tail: Some(Box::new((**value).clone())) });
                    match expansion.expand_body(&wrap, diags) {
                        Some(mut expanded) => {
                            if let Some(tail) = expanded.tail.take() {
                                constant.value = Some(std::rc::Rc::new(*tail));
                            } else {
                                ok = false;
                            }
                        }
                        None => ok = false,
                    }
                }
            }
            ItemData::Mod(tree) => {
                if let Some(nested) = &mut tree.items {
                    ok &= expand_bodies(nested, expansion, diags);
                }
            }
            _ => {}
        }
    }
    ok
}

/// Expand derives in every module, not only the crate root's items.
fn expand_all_derives(items: &mut Vec<ItemTree>, inv: &Invocation, diags: &mut Diags) -> bool {
    if !expand_derives(items, inv, diags) {
        return false;
    }
    for item in items.iter_mut() {
        if let ItemData::Mod(tree) = &mut item.data {
            if let Some(nested) = &mut tree.items {
                if !expand_all_derives(nested, inv, diags) {
                    return false;
                }
            }
        }
    }
    true
}

/// The directory a *module file*'s `mod name;` declarations are looked up in:
/// `mod.rs` uses its own directory and any other file a directory named after its
/// stem — which is what makes `src/a.rs`'s children `src/a/*.rs` and `src/a/mod.rs`'s
/// `src/a/*.rs` the same place, as rustc has it. The crate root is not a module and
/// uses its own directory instead.
pub fn module_dir_of(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?;
    let parent = path.parent()?;
    if name == "mod.rs" {
        return Some(parent.to_path_buf());
    }
    let stem = path.file_stem()?.to_str()?;
    Some(parent.join(stem))
}

/// How deep a `mod` may nest before this build refuses it: a bound keeps a crate
/// from being one file's directory tree read without end. The crate root is level
/// 0, every file a `mod` loads adds a level, and every inline `mod` adds one too —
/// so a chain of 65 files builds and a 66th is refused, a crate with seventy
/// modules beside its root builds, and a chain wrapped in one inline `mod` per file
/// builds at 33 files and is refused at 34.
/// `tests/module_depth.rs` builds each of those four facts.
const MAX_MODULE_DEPTH: usize = 64;

/// How many rounds of "hoist what these expansions declared, expand those bodies"
/// the driver runs. Each round reaches one nesting level of a macro that writes a
/// body writing another item — `m!()` → `fn f() { n!() }` → `static X` — and a
/// macro that recurses spends expansions, not rounds, so a bound this small is
/// reached only by a program no compiler would finish.
const EXPANSION_HOIST_ROUNDS: usize = 8;

/// What this build does with one inner attribute (`#![…]`) of a file's header.
enum InnerAttr {
    /// It decides diagnostics or a resource limit and nothing about what the
    /// program means, so it is accepted and said out loud rather than dropped.
    Ignored(&'static str),
    /// It decides which items exist, what a path means, or where the program
    /// starts.
    Refused,
}

fn classify_inner_attr(path: &str) -> InnerAttr {
    match path {
        // Not honoured, and not silent either: this build has one prelude and it is
        // present in every crate — `Vec`, `String` and `println!` are builtins here,
        // not `std` items — so there is nothing for `#![no_std]` to remove. A
        // `no_std` program that never reaches for one compiles the same as it does
        // under rustc, and one that does reach for one compiles *here* where rustc
        // answers E0433. That is a divergence, so it is said out loud.
        "no_std" => InnerAttr::Ignored(
            "this build's prelude is present in every crate, so there is no `std` for it to remove: a `no_std` \
             crate that reaches for `Vec`, `String` or `println!` compiles here where rustc refuses it",
        ),
        "allow" | "warn" | "expect" => InnerAttr::Ignored("this build does not implement lint levels"),
        "deny" | "forbid" => InnerAttr::Ignored("this build's lints never fail the build"),
        "feature" => InnerAttr::Ignored("this build does not gate on feature flags"),
        "recursion_limit" | "type_length_limit" => InnerAttr::Ignored("this build enforces its own limits instead"),
        "windows_subsystem" => InnerAttr::Ignored("it decides nothing on a non-Windows host"),
        // `register_tool` makes `#[clippy::…]` legal and `macro_use` is a scoping
        // hint; neither changes what the program does. The other crate-level
        // plumbing (`stable`, `unstable`, `automatically_derived`,
        // `allow_internal_unstable`, `register_attr`) is a hard error or a nightly
        // gate in rustc, so accepting it here would compile a crate rustc rejects:
        // those fall through to `Refused` by name.
        "register_tool" | "macro_use" => InnerAttr::Ignored("it decides nothing about what the program does"),
        _ => InnerAttr::Refused,
    }
}

/// Decide a file's inner attributes one at a time, before anything is lowered.
///
/// Returns false when one of them is refused: `#![cfg(…)]` decides which items
/// exist and `#![no_main]` decides where the program starts, so a build that
/// ignored one would compile a file whose own header it never honoured. `site`
/// says which file the header belongs to, and is empty for the crate root.
fn apply_inner_attrs(s: &mut Session, file: FileId, attrs: &[String], site: &str) -> bool {
    let mut accepted = true;
    for path in attrs {
        let subject = if site.is_empty() {
            format!("the crate-level `#![{path}]`")
        } else {
            format!("`#![{path}]`{site}")
        };
        match classify_inner_attr(path) {
            InnerAttr::Ignored(why) => s.diags.push(busty_diag::Diagnostic::warning(
                None,
                Span::DUMMY,
                format!("{subject} is accepted and not emitted: {why}"),
            )),
            InnerAttr::Refused => {
                s.diags.error(
                    Code::UNSUPPORTED,
                    Span::new(file, 0, 0),
                    format!("{subject} is not implemented in this build: it decides what the file means"),
                );
                accepted = false;
            }
        }
    }
    accepted
}

/// Decide a body's inner attributes, one at a time.
///
/// The same table a file's header is judged by, because rustc's rule is the same
/// rule one scope in: a lint level is accepted and said out loud — this build has no
/// lint levels to move — and an attribute that decides what the code means is refused
/// by name. `#![cfg(…)]` is in the second group: at block scope rustc answers it by
/// removing the enclosing item, so accepting it here would compile a function the
/// program does not have.
fn apply_block_inner_attrs(diags: &mut Diags, attrs: &[busty_syntax::BlockAttr]) -> bool {
    let mut accepted = true;
    for attr in attrs {
        let subject = format!("the `#![{}]` in a block", attr.path);
        match classify_inner_attr(&attr.path) {
            // No span on the warning, as its crate-level twin has none: a
            // successful build frees every crate file's text before diagnostics are
            // emitted (`SourceMap::drop_text`), so a span here would resolve to line
            // 1 column 1 — a wrong place, which is worse than none. The refusal below
            // keeps its span because an error stops the build before that point.
            InnerAttr::Ignored(why) => diags.push(busty_diag::Diagnostic::warning(
                None,
                Span::DUMMY,
                format!("{subject} is accepted and not emitted: {why}"),
            )),
            InnerAttr::Refused => {
                diags.error(
                    Code::UNSUPPORTED,
                    attr.span,
                    format!("{subject} is not implemented in this build: it decides what the code means"),
                );
                accepted = false;
            }
        }
    }
    accepted
}

/// Whether this crate can name anything the two synthesised preludes declare.
///
/// The preludes are 84 kB of Rust read through the same front end as the crate,
/// and on an empty crate that read is the whole front-end peak: about 4 MB, nearly
/// all of it the parse's own transient tree, which the program then keeps none of.
/// So a crate that cannot reach a prelude item does not pay for it.
///
/// The question is asked of the crate's own text, which is conservative in the one
/// direction that matters: the answer is `true` when a word either prelude declares
/// appears, and when a shape whose *resolution* reads the prelude appears — a
/// method call, a macro, `?`, `for`, `impl`, `trait`, `dyn`, `as` and a closure. A
/// crate the answer is `false` for names no prelude item in any way, and every
/// phase that would need one refuses by name (`Store::prelude` is `None`), so a
/// missing shape can be a wrong refusal but never a program compiled unchecked.
/// The crate's own files, by text: the root and every `mod` file a walk pulled in,
/// which is what `crate_files` names. Asked of the session rather than of the source
/// map, because the map holds `sources` no crate wrote — and because a crate has no
/// name to filter by: the stdin root is `<stdin>`.
///
/// `None` when one of those texts is no longer held: a question about what the
/// crate wrote cannot be answered from a subset of it, and every caller that asks
/// one takes the superset answer rather than a refusal.
fn crate_texts(s: &Session) -> Option<Vec<&str>> {
    s.crate_files
        .iter()
        .map(|file| s.sources.get(*file).filter(|_| !s.sources.text_dropped(*file)).map(|file| file.src.as_str()))
        .collect()
}

/// Release every crate file's text around the resolve peak: registration reads
/// the lowered tree and the store, never the source map, so the source text is
/// dead weight while the resolver tables are built. The item pass and the
/// diagnostics renderer are the next readers, and both run after the text is
/// restored from the file the name points at.
fn release_crate_sources(s: &mut Session) {
    for file in s.crate_files.clone() {
        if let Some(held) = s.sources.get(file) {
            if !held.name.starts_with('<') && std::path::Path::new(&held.name).is_file() {
                s.sources.drop_text(file);
            }
        }
    }
}

fn restore_crate_sources(s: &mut Session) {
    for file in s.crate_files.clone() {
        if let Some(held) = s.sources.get(file) {
            if held.dropped {
                let name = held.name.clone();
                if let Ok(text) = std::fs::read_to_string(&name) {
                    s.sources.set_text(file, text);
                }
            }
        }
    }
}

fn names_the_prelude(s: &Session) -> bool {
    let Some(files) = crate_texts(s) else { return true };
    // The shapes are asked first because they cost nothing and the word list is a
    // few hundred kB of its own: a crate that writes a method call or a macro is
    // answered without building it.
    if files.iter().any(|text| writes_a_shape(text)) {
        return true;
    }
    let (types, members) = prelude_declared_names();
    files.iter().any(|text| names_a_prelude_reference(text, types, members))
}

fn prelude_declared_names() -> &'static (std::collections::HashSet<String>, std::collections::HashSet<String>) {
    static NAMES: std::sync::OnceLock<(std::collections::HashSet<String>, std::collections::HashSet<String>)> =
        std::sync::OnceLock::new();
    NAMES.get_or_init(|| {
        let mut types: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut members: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut add = |source: &str| crate::prelude::declared_name_sets(source, &mut types, &mut members);
        let surface = std::iter::once(CORE_PRELUDE())
            .chain(std::iter::once(CORE_FMT_BUILDERS()))
            .chain(std::iter::once(CORE_PRELUDE_AFTER_FMT()))
            .chain(std::iter::once(CORE_HASHERS()))
            .chain(std::iter::once(CORE_PTR()))
            .chain(std::iter::once(CORE_PRELUDE_AFTER_HASHES()))
            .chain(std::iter::once(CORE_ALLOC_REEXPORTS()))
            .chain(std::iter::once(ALLOC_CRATE_BASE()))
            .chain(std::iter::once(ALLOC_CRATE_MEMBERS()))
            .chain(std::iter::once(ALLOC_CRATE_CLOSE()));
        for source in surface {
            add(source);
        }
        for bundle in crate::prelude::every_fragment() {
            bundle.with(|text| add(text));
        }
        for name in ["core", "std", "alloc", "proc_macro"] {
            types.insert(name.to_owned());
        }
        (types, members)
    })
}

fn names_a_prelude_reference(
    text: &str,
    types: &std::collections::HashSet<String>,
    members: &std::collections::HashSet<String>,
) -> bool {
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'/' && bytes.get(index + 1) == Some(&b'/') {
            while index < bytes.len() && bytes[index] != b'\n' {
                index += 1;
            }
            continue;
        }
        if bytes[index] == b'/' && bytes.get(index + 1) == Some(&b'*') {
            index += 2;
            while index + 1 < bytes.len() && !(bytes[index] == b'*' && bytes[index + 1] == b'/') {
                index += 1;
            }
            index += 2;
            continue;
        }
        if bytes[index] == b'"' {
            index += 1;
            while index < bytes.len() {
                if bytes[index] == b'\\' {
                    index += 2;
                    continue;
                }
                let end = bytes[index] == b'"';
                index += 1;
                if end {
                    break;
                }
            }
            continue;
        }
        if bytes[index] == b'\'' {
            let mut next = index + 1;
            if bytes.get(next) == Some(&b'\\') {
                next += 2;
            } else {
                next += 1;
            }
            if bytes.get(next) == Some(&b'\'') {
                index = next + 1;
                continue;
            }
            index += 1;
            continue;
        }
        if bytes[index].is_ascii_alphanumeric() || bytes[index] == b'_' {
            let start = index;
            while index < bytes.len() && (bytes[index].is_ascii_alphanumeric() || bytes[index] == b'_') {
                index += 1;
            }
            let word = &text[start..index];
            if types.contains(word) {
                return true;
            }
            if members.contains(word) {
                let mut before = start;
                while before > 0 && bytes[before - 1].is_ascii_whitespace() {
                    before -= 1;
                }
                let dot = before > 0 && bytes[before - 1] == b'.';
                let path = before >= 2 && bytes[before - 1] == b':' && bytes[before - 2] == b':';
                if dot || path {
                    return true;
                }
            }
            continue;
        }
        index += 1;
    }
    false
}

/// Whether a file writes a form whose *resolution* reads a prelude item: a method
/// call, a macro, `?`, a closure, a `for` walk, or the header of an `impl`/`trait`
/// — and `derive`, whose expansion is written by the compiler and may name any of
/// them.
fn writes_a_shape(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte.is_ascii_alphanumeric() || byte == b'_' {
            let start = index;
            while index < bytes.len() && (bytes[index].is_ascii_alphanumeric() || bytes[index] == b'_') {
                index += 1;
            }
            if matches!(&text[start..index], "for" | "trait" | "dyn" | "derive") {
                return true;
            }
            continue;
        }
        if byte == b'#' {
            let mut at = index + 1;
            if bytes.get(at) == Some(&b'!') {
                at += 1;
            }
            if bytes.get(at) == Some(&b'[') {
                index = at + 1;
                continue;
            }
        }
        if matches!(byte, b'!' | b'?' | b'|') {
            return true;
        }
        index += 1;
    }
    false
}

/// Whether a file names one of the words the preludes hold.
fn names_a_word(text: &str, words: &std::collections::HashSet<String>) -> bool {
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte.is_ascii_alphanumeric() || byte == b'_' {
            let start = index;
            while index < bytes.len() && (bytes[index].is_ascii_alphanumeric() || bytes[index] == b'_') {
                index += 1;
            }
            if words.contains(&text[start..index]) {
                return true;
            }
            continue;
        }
        index += 1;
    }
    false
}

/// Every word the two synthesised preludes hold, read from their own text so the
/// list cannot drift from the source it describes. A superset of the identifiers
/// they declare — the comments' words are in it too, which only makes the answer
/// above more eager, never less.
fn prelude_words() -> &'static std::collections::HashSet<String> {
    static WORDS: std::sync::OnceLock<std::collections::HashSet<String>> = std::sync::OnceLock::new();
    WORDS.get_or_init(|| {
        let mut words: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut add = |source: &str| {
            let mut local = std::collections::HashSet::new();
            crate::prelude::collect_words(source, &mut local);
            words.extend(local.into_iter().map(str::to_owned));
        };
        let surface = std::iter::once(CORE_PRELUDE())
            .chain(std::iter::once(CORE_FMT_BUILDERS()))
            .chain(std::iter::once(CORE_PRELUDE_AFTER_FMT()))
            .chain(std::iter::once(CORE_HASHERS()))
            .chain(std::iter::once(CORE_PTR()))
            .chain(std::iter::once(CORE_PRELUDE_AFTER_HASHES()))
            .chain(std::iter::once(CORE_ALLOC_REEXPORTS()))
            .chain(std::iter::once(ALLOC_CRATE_BASE()))
            .chain(std::iter::once(ALLOC_CRATE_MEMBERS()))
            .chain(std::iter::once(ALLOC_CRATE_CLOSE()));
        // One scanner for this question too: `collect_words` is the answer the
        // demand rule reads, and a second walk here drifted from it the moment the
        // first learned to skip comments and literals.
        for source in surface {
            add(source);
        }
        for bundle in crate::prelude::every_fragment() {
            bundle.with(|text| add(text));
        }
        words
    })
}

/// Read every `mod name;` under `items` into the module that declares it, and
/// recurse into the files this pulls in.
///
/// `dir` is where a `mod name;` is looked up by name (`name.rs` / `name/mod.rs`).
/// `attr_dir` is where a `#[path = "..."]` is resolved, and it is a different
/// directory: rustc reads a `#[path]` outside an inline block relative to the file
/// that carries the attribute, not the module directory the by-name search uses —
/// `a.rs`'s `#[path = "b.rs"] mod inner;` names `b.rs` beside it, while its own
/// `mod leaf;` names `a/leaf.rs`. Inside an inline block the two coincide, because
/// the block's module directory is what rustc joins.
fn load_modules(
    s: &mut Session,
    inv: &Invocation,
    items: &mut [ItemTree],
    dir: Option<&Path>,
    attr_dir: Option<&Path>,
    depth: usize,
) -> bool {
    let mut ok = true;
    for item in items.iter_mut() {
        let ItemData::Mod(tree) = &mut item.data else { continue };
        let name = tree.name.clone();
        if tree.attrs.has("path") && tree.items.is_none() {
            // `#[path = "..."]` moves the file this `mod` names: it is read
            // relative to the directory of the file that declares the module
            // (`attr_dir` here), exactly where rustc looks — proc-macro2's
            // `#[path = "wrapper.rs"] mod imp;` beside its `lib.rs` is the
            // shape. A path this build cannot read out of the attribute keeps
            // the refusal by name rather than reading the wrong file. Every
            // other attribute is the resolver's to judge, because `#[cfg]`
            // was already decided when the item was parsed.
            let named = tree.attrs.get("path").and_then(|attr| path_attr_value(&attr.args));
            match (named, attr_dir) {
                (Some(rel), Some(attr_dir)) => {
                    if load_module_at(s, tree, item.span, attr_dir.join(rel), depth).is_none() {
                        ok = false;
                        continue;
                    }
                }
                (Some(_), None) => {
                    s.diags.error(
                        Code::FILE_NOT_FOUND_FOR_MODULE,
                        item.span,
                        format!("file not found for module `{name}`: the crate root has no directory to look in"),
                    );
                    ok = false;
                    continue;
                }
                (None, _) => {
                    s.diags.error(
                        Code::UNSUPPORTED,
                        item.span,
                        "`#[path]` on a `mod` item is not implemented in this build: the attribute does not carry a plain string path",
                    );
                    ok = false;
                    continue;
                }
            }
        }
        if tree.items.is_none() && load_module(s, inv, tree, item.span, dir, depth).is_none() {
            ok = false;
            continue;
        }
        // The directory a module's own `mod name;` files live in. A module loaded
        // from a file follows that file's rule (`mod.rs`'s directory, any other
        // file's stem directory); an inline module adds a directory named after
        // itself below the file that declares it, which is what makes
        // `mod inner { pub mod leaf; }` in `src/main.rs` read `src/inner/leaf.rs`.
        // A module a `#[path]` named is not a by-name module file at all: rustc
        // looks for its children in the directory holding that file, not in one
        // named after its stem (`#[path = "x/impl.rs"] mod x;`'s `mod y;` is
        // `x/y.rs`), and a `#[path]` inside it is joined onto the same directory.
        let (child_dir, child_attr_dir) = match &tree.file {
            Some(file) => {
                let file = Path::new(file);
                let parent = file.parent().map(Path::to_path_buf);
                if tree.attrs.has("path") {
                    (parent.clone(), parent)
                } else {
                    (module_dir_of(file), parent)
                }
            }
            None => {
                let nested = dir.map(|dir| dir.join(&name));
                (nested.clone(), nested)
            }
        };
        let Some(nested) = &mut tree.items else { continue };
        ok &= load_modules(s, inv, nested, child_dir.as_deref(), child_attr_dir.as_deref(), depth + 1);
    }
    ok
}

/// Fill in one `mod name;` from the file it names.
///
/// `None` means the module is refused: the codes are rustc's — `E0583` for a
/// module with no file, `E0761` for one with two — because a build system
/// classifies on them.
fn load_module(
    s: &mut Session,
    _inv: &Invocation,
    tree: &mut busty_syntax::ModTree,
    span: Span,
    dir: Option<&Path>,
    depth: usize,
) -> Option<()> {
    if tree.items.is_some() {
        // An inline module: its items are this file's, and nothing is read.
        return Some(());
    }
    if depth >= MAX_MODULE_DEPTH {
        s.diags.error(
            Code::UNSUPPORTED,
            span,
            format!(
                "a `mod` declared more than {MAX_MODULE_DEPTH} levels deep is not implemented in this build"
            ),
        );
        return None;
    }
    let Some(dir) = dir else {
        s.diags.error(
            Code::FILE_NOT_FOUND_FOR_MODULE,
            span,
            format!("file not found for module `{}`: the crate root has no directory to look in", tree.name),
        );
        return None;
    };
    let flat = dir.join(format!("{}.rs", tree.name));
    let nested = dir.join(&tree.name).join("mod.rs");
    let (path, _text) = match (flat.is_file(), nested.is_file()) {
        (true, true) => {
            s.diags.error(
                Code::AMBIGUOUS_MODULE_FILE,
                span,
                format!(
                    "file for module `{}` found at both {}.rs and {}/mod.rs",
                    tree.name, tree.name, tree.name
                ),
            );
            return None;
        }
        (true, false) => match std::fs::read_to_string(&flat) {
            Ok(text) => (flat, text),
            Err(error) => {
                s.diags.error(Code::FILE_NOT_FOUND_FOR_MODULE, span, format!("could not read {}: {error}", flat.display()));
                return None;
            }
        },
        (false, true) => match std::fs::read_to_string(&nested) {
            Ok(text) => (nested, text),
            Err(error) => {
                s.diags.error(Code::FILE_NOT_FOUND_FOR_MODULE, span, format!("could not read {}: {error}", nested.display()));
                return None;
            }
        },
        (false, false) => {
            s.diags.error(
                Code::FILE_NOT_FOUND_FOR_MODULE,
                span,
                format!("file not found for module `{}`: no {}.rs or {}/mod.rs beside it", tree.name, tree.name, tree.name),
            );
            return None;
        }
    };
    load_module_at(s, tree, span, path, depth)
}

/// The file a `mod` item names, read and parsed into the tree: the tail both
/// the by-name search (`name.rs` / `name/mod.rs`) and a `#[path]` share. The
/// depth rule is the callers', because it is about nesting, not files.
fn load_module_at(s: &mut Session, tree: &mut busty_syntax::ModTree, span: Span, path: PathBuf, depth: usize) -> Option<()> {
    if depth >= MAX_MODULE_DEPTH {
        s.diags.error(
            Code::UNSUPPORTED,
            span,
            format!(
                "a `mod` declared more than {MAX_MODULE_DEPTH} levels deep is not implemented in this build"
            ),
        );
        return None;
    }
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            s.diags.error(Code::FILE_NOT_FOUND_FOR_MODULE, span, format!("could not read {}: {error}", path.display()));
            return None;
        }
    };
    let Some(file) = s.sources.add(path.display().to_string(), text) else {
        s.diags.error(Code::UNSUPPORTED, Span::DUMMY, "more than 65,535 source files");
        return None;
    };
    s.crate_files.push(file);
    // `line!()` answers a position in the file its invocation sits in, so the
    // engine is told where each file's id points and reads the text back when a
    // caller asks. A line index for every file is resident bytes the peak would
    // carry for one rare invocation; the file itself is already in page cache.
    s.expansion.set_file_path(file, &path);
    let text = s.sources.get(file).map(|f| f.src.clone()).unwrap_or_default();
    let before_parse = crate::accounting::live();
    let parsed_now = s.frontend.parse_file(file, &text, &mut s.diags);
    s.account_parse(before_parse);
    let parsed = parsed_now?;
    if !apply_inner_attrs(s, file, &parsed.attrs, &format!(" in the file of module `{}`", tree.name)) {
        return None;
    }
    tree.file = Some(path.display().to_string());
    tree.items = Some(parsed.items);
    Some(())
}

/// The string a `#[path = "..."]` carries, read out of the attribute's token
/// text (`= "wrapper.rs"`): the quotes and the two escapes a path can hold.
/// Anything else — a list, a bare name — answers `None` and keeps the refusal.
fn path_attr_value(args: &str) -> Option<PathBuf> {
    let text = args.trim().strip_prefix('=')?.trim();
    let inner = text.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => match chars.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                other => {
                    out.push('\\');
                    out.push(other);
                }
            },
            ch => out.push(ch),
        }
    }
    Some(PathBuf::from(out))
}

/// The signature byte a function's def row carries: the facts a call or a check
/// needs and the row's kind cannot say.
fn sig_bits(f: &busty_syntax::FnTree) -> u8 {
    let mut sig = 0;
    for (set, bit) in [
        (!f.params.is_empty(), def_sig::PARAMS),
        (!f.generics.params.is_empty() || f.where_clause || f.generics.unsupported.is_some(), def_sig::GENERICS),
        (f.ret != busty_syntax::TySrc::Unit, def_sig::RET),
        (f.unsafety, def_sig::UNSAFE),
        (!matches!(f.abi, busty_syntax::Abi::Rust), def_sig::ABI),
        (f.constness, def_sig::CONST),
        (f.asyncness, def_sig::ASYNC),
    ] {
        if set {
            sig |= bit;
        }
    }
    sig
}

/// One body's rows and its statement tree: the part of lowering that a function
/// and a method share.
fn lower_body(
    s: &mut Session,
    def: DefId,
    f: &mut busty_syntax::FnTree,
    params: Vec<ParamName>,
    scope: Option<busty_syntax::MacroScope>,
) -> Option<usize> {
    // A deferred body (the front end stripped it) writes one HIR row for the
    // body itself — the item row's span, the body span's file — and no
    // per-statement rows: those rows described statements of a tree this
    // phase no longer holds, and a count of rows nobody reads for a body
    // that is re-read where it is checked. `BodyData.stmts` is that body's
    // unknown statement count, recorded as 0 and filled at the item pass
    // when the tree is in hand; the counts the stamps publish are bodies
    // and defs, which are exact either way.
    //
    // An eager body (a macro's or derive's output, a `const fn` the driver
    // materialised for its evaluator) keeps the per-statement rows it always
    // wrote, because its tree is here to write them from.
    if let Some(span) = f.body_span.take() {
        let first_hir = s.store.hir.len() as u32;
        let value = s.store.intern_str("");
        s.store.push_hir(HirNode { kind: hir_kind::STMT, span: span.span(), def: value });
        let end_hir = s.store.hir.len() as u32;
        let body_id = s.store.add_body(BodyData { owner: def, first_hir, end_hir, stmts: 0 });
        debug_assert_eq!(body_id as usize, s.bodies.len());
        s.bodies.push(Some(Box::new(LoweredBody { span: Some(*span), ast: BodyTree::default(), params, scope })));
        return Some(body_id as usize);
    }
    let body = std::mem::take(&mut f.body);
    let first_hir = s.store.hir.len() as u32;
    for statement in &body.stmts {
        let (kind, span, value) = match &statement.form {
            StmtForm::Let(payload) => {
                let LetStmt { name, .. } = &**payload;
                (hir_kind::LET_STMT, statement.span, name.clone())
            },
            // A pattern binding has no single name to record, so the row carries a
            // placeholder rather than a name it does not have.
            StmtForm::LetPat(payload) => {
                let LetPatStmt { .. } = &**payload;
                (hir_kind::LET_STMT, statement.span, String::from("<pattern>"))
            },
            StmtForm::Expr(expr) => match &expr.kind {
                ExprKind::Fmt(payload) => {
                    let FmtExpr { pieces, .. } = &**payload;
                    (
                        hir_kind::PRINTLN_STMT,
                        statement.span,
                        pieces
                            .iter()
                            .find_map(|piece| match piece {
                                busty_syntax::FmtPiece::Lit(text) => Some(text.clone()),
                                busty_syntax::FmtPiece::Arg { .. } => None,
                            })
                            .unwrap_or_default(),
                    )
                },
                _ => (hir_kind::STMT, statement.span, String::new()),
            },
            // A block's `use` names nothing at run time: it is resolved where the
            // block's scope is built, and the row records that the statement was
            // read rather than dropped.
            StmtForm::Use(_) => (hir_kind::STMT, statement.span, String::new()),
            // A nested item's row records the statement was read; its
            // definition was hoisted to the module and lowered there.
            StmtForm::Item(_) => (hir_kind::STMT, statement.span, String::new()),
            StmtForm::Unsupported(what) => (hir_kind::UNSUPPORTED, statement.span, what.clone()),
        };
        let value = s.store.intern_str(&value);
        s.store.push_hir(HirNode { kind, span, def: value });
    }
    if let Some(tail) = &body.tail {
        // The body's value is a row too, with its own span: a row that carried
        // the item's span instead would say the whole function is its tail.
        let value = s.store.intern_str("");
        s.store.push_hir(HirNode { kind: hir_kind::STMT, span: tail.span, def: value });
    }
    let end_hir = s.store.hir.len() as u32;
    let body_id = s.store.add_body(BodyData { owner: def, first_hir, end_hir, stmts: body.stmts.len() as u32 });
    // The table and the store's body rows are the same length by construction;
    // a body the item pass cannot find is this compiler's own bug and says so.
    debug_assert_eq!(body_id as usize, s.bodies.len());
    s.bodies.push(Some(Box::new(LoweredBody { span: None, ast: body, params, scope })));
    Some(body_id as usize)
}

/// The parsed trees of the last few deferred bodies, so a burst of
/// instantiations parses one body once.
///
/// The item pass reads a body off its span, checks it and drops the tree with the
/// object. A template's instantiations are queued together, so the same body is
/// asked for again a few items later: at `tier:10k`, 2,803 of 3,829 body reads
/// re-parsed text parsed within the previous eight items. Keeping the last few
/// trees makes those reads a lookup; artifacts are unchanged, because a tree is
/// a function of the text and the cfgs alone and every instantiation still
/// expands and checks it as its own body.
///
/// The window is bounded by entries and by bytes and is dropped with the item
/// pass, so residency stays the few bodies a burst spans, never the crate's. A
/// body older than the window is re-parsed exactly as it always was. One
/// consequence of not re-reading the text: an inner `#![…]` in a body is
/// reported once per body rather than once per instantiation.
struct BodyCache {
    /// Oldest first; a body that repeats is found by scanning, never re-added.
    entries: std::collections::VecDeque<(u32, BodyTree)>,
    bytes: u64,
}

impl BodyCache {
    /// How wide a burst gets, with room to spare: the widest gap measured at
    /// `tier:10k` between two instantiations of one template is 8 items.
    const ENTRIES: usize = 8;
    /// Nothing is kept past this. A crate of very large bodies then pays for the
    /// one body the pass is checking, not for eight of them.
    const BYTES: u64 = 64 * 1024;

    fn new() -> BodyCache {
        BodyCache { entries: std::collections::VecDeque::new(), bytes: 0 }
    }

    /// The tree this body parsed to, while it is still inside the window.
    fn get(&self, body: u32) -> Option<&BodyTree> {
        self.entries.iter().find(|(known, _)| *known == body).map(|(_, tree)| tree)
    }

    fn insert(&mut self, body: u32, tree: BodyTree) {
        self.bytes += tree.capacity_bytes();
        self.entries.push_back((body, tree));
        // The newest entry stays even when it alone is over the byte bound: the
        // pass is holding that tree anyway, and its own instantiations are the
        // likeliest repeats. What the bound rules out is holding several.
        while self.entries.len() > Self::ENTRIES || (self.bytes > Self::BYTES && self.entries.len() > 1) {
            let (_, dropped) = self.entries.pop_front().expect("the window is not empty");
            self.bytes -= dropped.capacity_bytes();
        }
    }
}

/// Re-read one stripped body slice, by default with the zero-`syn` fast parser.
///
/// `BUSTY_BODY_PARSER=syn` forces the `syn` front end (escape hatch). Otherwise
/// [`busty_syntax::fast::parse_body`] runs first — it takes the slice's absolute
/// base (`span.lo`), so spans are already file-absolute and no rebase follows —
/// and `syn` is consulted only when the fast parser refuses, in which case its
/// relative spans are rebased by `base` exactly as before.
fn parse_deferred_body(file: FileId, slice: &str, base: u32, cfgs: &busty_syntax::CfgSet, diags: &mut Diags) -> Option<BodyTree> {
    // A body may open with inner attributes — `fn main() { #![allow(unused_variables)] … }`,
    // which is what a doc fence's wrapper is when the fence opens with one — and
    // neither front end's block can hold one (`syn::Block` has no field for it). They
    // are taken off the text before either parser reads it and decided here, as a
    // file header's are; the text keeps its length, so every span in the tree is
    // still the source's own.
    let stripped = busty_syntax::strip_block_inner_attrs(slice, file, base);
    if !apply_block_inner_attrs(diags, &stripped.1) {
        return None;
    }
    let slice = stripped.0.as_str();
    static FORCE_SYN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let force_syn = *FORCE_SYN.get_or_init(|| std::env::var("BUSTY_BODY_PARSER").as_deref() == Ok("syn"));
    if !force_syn {
        match busty_syntax::fast::parse_body_cfg(slice, file, base, cfgs) {
            Ok(body) => return Some(body),
            Err(_) => {}
        }
    }
    let mut body = busty_syntax::parse_body_in(file, slice, base, cfgs, diags)?;
    busty_syntax::rebase_body(&mut body, base);
    Some(body)
}

/// The key registration names this item by: its span, its def kind and its name.
/// A macro gives every item it produces one span, so kind and name pick one out.
fn item_key_of(span: Span, item: &ItemTree) -> busty_resolve::ItemKey {
    let (kind, name) = match &item.data {
        ItemData::Fn(f) => (def_kind::FN, f.name.as_str()),
        ItemData::Struct(t) => (def_kind::STRUCT, t.name.as_str()),
        ItemData::Enum(t) => (def_kind::ENUM, t.name.as_str()),
        ItemData::Trait(t) => (def_kind::TRAIT, t.name.as_str()),
        ItemData::Impl(_) => (def_kind::IMPL, ""),
        ItemData::Mod(t) => (def_kind::MOD, t.name.as_str()),
        ItemData::Macro(n) => (def_kind::OTHER, n.as_str()),
        ItemData::Const(t) => (def_kind::CONST, t.name.as_str()),
        ItemData::TypeAlias(t) => (def_kind::ALIAS, t.name.as_str()),
        ItemData::Union(t) => (def_kind::UNION, t.name.as_str()),
        _ => (def_kind::OTHER, ""),
    };
    busty_resolve::ItemKey::new(span, kind, name)
}

/// The owner key of a method's body: its name span, kind and name.
fn method_key(f: &busty_syntax::FnTree) -> busty_resolve::ItemKey {
    busty_resolve::ItemKey::new(f.name_span, def_kind::METHOD, &f.name)
}

/// Hoist the items declared inside function bodies to the enclosing module,
/// and record which body declared each of them.
///
/// rustc gives a block's items the block's scope: two functions may each write
/// `fn helper`, and neither name is reachable outside its own body. The item has
/// to live in the module either way — that is what every later phase reads — so
/// the scope is not a place here but a fact: each hoisted item's span is paired
/// with its declaring item's, and resolution keeps the name out of the module's
/// table and reachable only through that pair.
///
/// A deferred body is re-read from its span exactly as the item pass re-reads
/// it — one body at a time, its tree dropped before the next. The keyword scan
/// keeps the common case free: a body naming no item keyword cannot declare one,
/// so it is never re-read here (a keyword inside a string or a comment is a false
/// positive that costs one parse, never a wrong item). Eager bodies (a macro's, a
/// derive's, a `const fn`'s) are walked in place. A body that does not re-read
/// keeps its refusal for the item pass, which reports it there.
///
/// Only what the program *wrote* is here: this pass runs before any macro does,
/// so an item an arm writes has no line of source to be read from — `m!()` names
/// no item, and the item it expands to exists only once expanded. Those are
/// hoisted by [`hoist_expanded_items`], after expansion.
fn hoist_nested_items(s: &mut Session, items: &mut Vec<ItemTree>) {
    fn mentions_item(slice: &str) -> bool {
        slice
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .any(|word| matches!(word, "enum" | "struct" | "fn" | "static" | "impl" | "trait" | "mod" | "type" | "union" | "extern"))
    }
    /// One body's own items, re-read from its span when the front end stripped
    /// it. `None` when the body does not re-read here: the item pass reports it.
    fn nested_of(
        s: &mut Session,
        f: &mut busty_syntax::FnTree,
    ) -> Option<(Vec<(ItemTree, Option<Span>)>, Vec<(busty_syntax::UseLeaf, Option<Span>)>)> {
        let Some(span) = f.body_span.as_deref().copied() else {
            return Some((busty_syntax::nested_items_scoped(&f.body), busty_syntax::nested_uses_scoped(&f.body)));
        };
        let src = s.sources.get(span.file).map(|file| file.src.as_str())?;
        let slice = &src[span.lo as usize..span.hi as usize];
        if !mentions_item(slice) {
            return Some((Vec::new(), Vec::new()));
        }
        // Only a body that mentions an item is copied out: the re-read below needs
        // the text while the parser writes diagnostics, and the slice is the body,
        // not the file.
        let slice = slice.to_owned();
        let mut scratch = Diags::new();
        let body = parse_deferred_body(span.file, &slice, span.lo, &s.cfgs, &mut scratch)?;
        Some((busty_syntax::nested_items_scoped(&body), busty_syntax::nested_uses_scoped(&body)))
    }
    fn block_key(block: Option<Span>) -> Option<(FileId, u32)> {
        block.map(|span| (span.file, span.lo))
    }

    /// One body's items, appended to the list that holds the item they were
    /// written in, and paired with that item.
    fn body_of(
        s: &mut Session,
        f: &mut busty_syntax::FnTree,
        owner: &busty_resolve::ItemKey,
        out: &mut Vec<(ItemTree, Option<(FileId, u32)>)>,
    ) {
        let Some((nested, uses)) = nested_of(s, f) else { return };
        // The body's own `use` declarations travel with its items: a block's imports
        // are names the block's *items* see too, and they are statements rather than
        // items, so registration never meets them any other way.
        for (leaf, block) in uses {
            s.block_uses.push((leaf, owner.clone(), block_key(block)));
        }
        for (item, block) in nested {
            let block = block_key(block);
            let key = item_key_of(item.span, &item);
            s.hoisted.push(busty_resolve::HoistedItem { span: item.span, key, owner: owner.clone(), owner_ord: 0, block });
            out.push((item, block));
        }
    }
    /// The items one item's bodies declare, and the ones those declare in turn: a
    /// nested item's own body is a body like any other, one owner deeper.
    fn hoist_item(s: &mut Session, item: &mut ItemTree) -> Vec<ItemTree> {
        let scope = item.scope.clone();
        let mut found = Vec::new();
        let item_owner = item_key_of(item.span, item);
        match &mut item.data {
            ItemData::Fn(f) => body_of(s, f, &item_owner, &mut found),
            ItemData::Impl(tree) => {
                for method in &mut tree.methods {
                    let owner = method_key(method);
                    body_of(s, method, &owner, &mut found);
                }
            }
            ItemData::Trait(tree) => {
                for method in &mut tree.methods {
                    let owner = method_key(&method.f);
                    body_of(s, &mut method.f, &owner, &mut found);
                }
            }
            _ => return Vec::new(),
        }
        let mut out = Vec::new();
        for (mut nested, _block) in found {
            // An item a body declares is written where the body's own item was
            // written, so a macro call inside *its* body is in that item's scope:
            // serde_core declares `struct VecVisitor` in one method and `tri!` in the
            // `impl` beside it, and the macro is defined in another file.
            if nested.scope.is_none() {
                nested.scope = scope.clone();
            }
            let deeper = hoist_item(s, &mut nested);
            out.push(nested);
            out.extend(deeper);
        }
        out
    }
    fn walk(s: &mut Session, items: &mut Vec<ItemTree>) {
        // A module the source wrote owns its own list: a body inside `mod m` adds
        // to `m`, never beside the crate root's items.
        for item in items.iter_mut() {
            if let ItemData::Mod(tree) = &mut item.data {
                if let Some(nested) = &mut tree.items {
                    walk(s, nested);
                }
            }
        }
        let mut extra = Vec::new();
        for item in items.iter_mut() {
            extra.extend(hoist_item(s, item));
        }
        items.extend(extra);
    }
    walk(s, items);
}

/// Hoist the items a body's macro expansion declared, and expand their own bodies.
///
/// The pass above runs before any macro does, so it sees the items the program
/// *wrote* inside a body and none of the items an arm wrote there: `m!()` names
/// no item, and for a deferred body even the expanded text does not exist yet.
/// Both are in hand by now — the item-level macros have expanded, every eager
/// body has expanded, and the `const fn` bodies have been materialised — so each
/// body is expanded here, once, and the items the expansion declared are hoisted
/// with the owner the pass above would have given them.
///
/// Each is also given the block it was declared in, when it was declared in one:
/// an expansion is a block at the invocation, and a name it declares belongs to
/// that block and not to the body. That is rustc's rule, and the rule `FN` in one
/// arm's block and `FN` in another's must not meet by.
///
/// The walk is idempotent: the statement an item was written in stays in the body
/// it was written in, so an item the list already holds is not hoisted twice.
fn hoist_expanded_items(s: &mut Session, items: &mut Vec<ItemTree>) {
    use std::collections::{HashMap, HashSet};
    /// Whether the text calls a macro at all: `ident!`, which is where an item
    /// this pass cannot see could come from. `a != b` is a false positive that
    /// costs one expansion, never a wrong item.
    fn mentions_macro(slice: &str) -> bool {
        let bytes = slice.as_bytes();
        bytes.iter().enumerate().any(|(i, b)| {
            *b == b'!'
                && {
                    let mut j = i;
                    while j > 0 && (bytes[j - 1] == b' ' || bytes[j - 1] == b'\t') {
                        j -= 1;
                    }
                    j > 0 && (bytes[j - 1].is_ascii_alphanumeric() || bytes[j - 1] == b'_')
                }
        })
    }
    /// The keys every item already in the list is named by. Built only once an
    /// item has been found — the crate that declares none pays for no set at all,
    /// which is every crate whose bodies call no macro.
    fn identity(item: &ItemTree) -> busty_resolve::ItemKey {
        item_key_of(item.span, item)
    }
    fn known(items: &[ItemTree]) -> HashSet<busty_resolve::ItemKey> {
        let mut out = HashSet::new();
        walk_items(items, &mut |item| {
            out.insert(identity(item));
        });
        out
    }
    /// The items one body declares that the list does not hold yet. A deferred
    /// body is re-read and expanded the way the item pass will read it; an eager
    /// body's tree is here already, expanded, and is read as it stands.
    fn of_body(
        s: &mut Session,
        item: &ItemTree,
        owner: &busty_resolve::ItemKey,
        owner_ord: u32,
        f: &busty_syntax::FnTree,
        seen: Option<&HashSet<busty_resolve::ItemKey>>,
    ) -> Vec<(ItemTree, Option<(FileId, u32)>)> {
        let mut owned = None;
        let body = match f.body_span.as_deref().copied() {
            None => &f.body,
            Some(span) => {
                let Some(src) = s.sources.get(span.file).map(|file| file.src[span.lo as usize..span.hi as usize].to_owned()) else {
                    return Vec::new();
                };
                if !mentions_macro(&src) {
                    return Vec::new();
                }
                let mut scratch = Diags::new();
                let Some(body) = parse_deferred_body(span.file, &src, span.lo, &s.cfgs, &mut scratch) else {
                    return Vec::new();
                };
                // The refusal is the item pass's to report, and it will reach the
                // same macro: a body that cannot be expanded here declares nothing.
                s.expansion.set_scope(item.scope.clone());
                s.expansion.set_item_dir(item.dir.as_deref().map(|dir| dir.as_path()));
                match s.expansion.probe_body(&body, &mut scratch) {
                    Some(expanded) if !scratch.has_errors() => owned = Some(expanded),
                    _ => return Vec::new(),
                }
                owned.as_ref().expect("the body was re-read and expanded")
            }
        };
        // The body whose `use` this is, by the key its own def row carries: a
        // method's body binds its names to the method, not to the `impl` block the
        // method is written in. An `impl`'s scope holds the names a method's
        // *signature* reads, and a `use` inside a method body is not one of them —
        // bound to the block, it was invisible to the items that body declares,
        // because their own scope starts at the method.
        for (leaf, block) in busty_syntax::nested_uses_scoped(body) {
            s.block_uses.push((leaf, owner.clone(), block.map(|span| (span.file, span.lo))));
        }
        busty_syntax::nested_items_scoped(body)
            .into_iter()
            .filter(|(nested, _)| !seen.is_some_and(|seen| seen.contains(&identity(nested))))
            .map(|(nested, block)| (nested, block.map(|span| (span.file, span.lo))))
            .collect()
    }
    /// The items one item's bodies declare, each with the key of the item whose
    /// def row lowering will write for it — the item's own span, and for a method
    /// its name's, because a method shares the `impl` block's span.
    fn of_item(
        s: &mut Session,
        item: &ItemTree,
        seen: Option<&HashSet<busty_resolve::ItemKey>>,
        ordinals: &mut HashMap<busty_resolve::ItemKey, u32>,
    ) -> Vec<(ItemTree, busty_resolve::ItemKey, u32, Option<(FileId, u32)>)> {
        let mut out = Vec::new();
        let mut next = |owner: &busty_resolve::ItemKey, ordinals: &mut HashMap<_, _>| {
            let entry = ordinals.entry(owner.clone()).or_insert(0);
            let ord = *entry;
            *entry += 1;
            ord
        };
        let mut take = |body: &busty_syntax::FnTree, owner: &busty_resolve::ItemKey, ord: u32, out: &mut Vec<(ItemTree, busty_resolve::ItemKey, u32, Option<(FileId, u32)>)>| {
            for (mut nested, block) in of_body(s, item, owner, ord, body, seen) {
                // The declaring item's scope is the scope the declared one is in,
                // for the same reason as in `hoist_item`: a macro call in its body
                // resolves from that scope, not from the file it happens to be in.
                if nested.scope.is_none() {
                    nested.scope = item.scope.clone();
                }
                out.push((nested, owner.clone(), ord, block));
            }
        };
        match &item.data {
            ItemData::Fn(f) => {
                let owner = item_key_of(item.span, item);
                let ord = next(&owner, ordinals);
                take(f, &owner, ord, &mut out);
            }
            ItemData::Impl(tree) => {
                for method in &tree.methods {
                    let owner = method_key(method);
                    let ord = next(&owner, ordinals);
                    take(method, &owner, ord, &mut out);
                }
            }
            ItemData::Trait(tree) => {
                for method in &tree.methods {
                    let owner = method_key(&method.f);
                    let ord = next(&owner, ordinals);
                    take(&method.f, &owner, ord, &mut out);
                }
            }
            _ => {}
        }
        out
    }
    // A body an expansion wrote is eager, and its own items' bodies have not been
    // expanded by any pass — the item pass never sees them as stripped — so each
    // round expands what the last one hoisted and looks again, until nothing new
    // is written.
    //
    // One list at a time, and a module's own list where it lives: an item an
    // expansion declared in a body a module wrote is an item of *that* module, so
    // it has to be written into the list registration will walk with that module —
    // hoisting it to the crate root put `static FN` in the root's namespaces, and
    // the body that declared it, in `mod inner`, then could not name it.
    fn hoist_list(s: &mut Session, items: &mut Vec<ItemTree>) {
        // A module first, because a body in it declares items beside the module's
        // own and the module's list is where both belong.
        for item in items.iter_mut() {
            if let ItemData::Mod(tree) = &mut item.data {
                if let Some(nested) = &mut tree.items {
                    hoist_list(s, nested);
                }
            }
        }
        let mut seen: Option<HashSet<busty_resolve::ItemKey>> = None;
        let mut ordinals: HashMap<busty_resolve::ItemKey, u32> = HashMap::new();
        // Only the items the last round hoisted can hold a body no earlier round
        // expanded, so each round reads the list past the last one's end: the first
        // round is the whole list, and every round after it is what it just added.
        let mut scanned = 0usize;
        for _ in 0..EXPANSION_HOIST_ROUNDS {
            let mut found: Vec<(ItemTree, busty_resolve::ItemKey, u32, Option<(FileId, u32)>)> = Vec::new();
            for item in items[scanned..].iter() {
                found.extend(of_item(s, item, seen.as_ref(), &mut ordinals));
            }
            scanned = items.len();
            if found.is_empty() {
                return;
            }
            // The first item found is what makes the list worth reading: everything
            // already in it was hoisted by the pass above, and the statement it was
            // written in is still in the body this walk just read.
            // Read against the list, never against itself: two items one body declares
            // are two items, and only one already in the list is a second hoist.
            let seen = seen.get_or_insert_with(|| known(items));
            found.retain(|(item, _, _, _)| !seen.contains(&identity(item)));
            for (item, _, _, _) in &found {
                seen.insert(identity(item));
            }
            if found.is_empty() {
                return;
            }
            let mut fresh = Vec::with_capacity(found.len());
            for (item, owner, owner_ord, block) in found {
                let key = item_key_of(item.span, &item);
                s.hoisted.push(busty_resolve::HoistedItem { span: item.span, key, owner, owner_ord, block });
                fresh.push(item);
            }
            if !expand_bodies(&mut fresh, &mut *s.expansion, &mut s.diags) {
                return;
            }
            // An `impl` an expansion wrote — a body a macro wrote declares one, and
            // the item walk that expands an `impl` block's own macro invocations has
            // already run — carries those invocations here unexpanded.
            s.expansion.expand_impl_items(&mut fresh, &mut s.diags);
            items.extend(fresh);
        }
    }
    hoist_list(s, items);
}

/// Re-read every stripped `const fn` body in the tree, in place, and expand it.
///
/// A `const fn` is the one body the item pass may not defer: the constant
/// folders evaluate it while signatures register, before any item is checked,
/// and an evaluator handed an empty tree would answer a wrong number rather
/// than refuse. So the driver re-reads those bodies here — still one at a
/// time, from their spans — expands each under its item's scope, and clears
/// the span so lowering treats the body as eager and the item pass checks the
/// tree that is here. Every other deferred body stays a span.
fn materialise_const_fns(s: &mut Session, items: &mut [ItemTree]) -> bool {
    fn one(s: &mut Session, f: &mut busty_syntax::FnTree, scope: &Option<busty_syntax::MacroScope>) -> bool {
        if !f.constness {
            return true;
        }
        let Some(span) = f.body_span.as_deref().copied() else {
            return true;
        };
        let Some(src) = s.sources.get(span.file).map(|file| file.src.clone()) else {
            s.diags.error(Code::NOT_BUILT, Span::DUMMY, "a `const fn` body names a file the session does not hold");
            return false;
        };
        let slice = &src[span.lo as usize..span.hi as usize];
        // A scratch diagnostic bag, merged back: `s.diags` is borrowed by
        // nothing here, but the expansion below borrows `s.expansion`, and
        // two field borrows through `s` need the bag apart from the session.
        let mut scratch = Diags::new();
        let parsed_body = parse_deferred_body(span.file, slice, span.lo, &s.cfgs, &mut scratch);
        for d in scratch.items() {
            s.diags.push(d.clone());
        }
        let Some(body) = parsed_body else {
            return false;
        };
        s.expansion.set_scope(scope.clone());
        s.expansion.set_item_dir(None);
        let expanded = s.expansion.expand_body(&body, &mut s.diags);
        match expanded {
            Some(expanded) => {
                f.body = expanded;
                f.body_span = None;
                true
            }
            None => false,
        }
    }
    fn walk(s: &mut Session, items: &mut [ItemTree]) -> bool {
        let mut ok = true;
        for item in items.iter_mut() {
            let scope = item.scope.clone();
            match &mut item.data {
                ItemData::Fn(f) => ok &= one(s, f, &scope),
                ItemData::Impl(tree) => {
                    for method in &mut tree.methods {
                        ok &= one(s, method, &scope);
                    }
                }
                ItemData::Mod(tree) => {
                    if let Some(nested) = &mut tree.items {
                        ok &= walk(s, nested);
                    }
                }
                _ => {}
            }
        }
        ok
    }
    walk(s, items)
}

fn item_kind(kind: busty_syntax::ItemKind) -> u8 {
    match kind {
        busty_syntax::ItemKind::Fn => def_kind::FN,
        busty_syntax::ItemKind::Struct => def_kind::STRUCT,
        busty_syntax::ItemKind::Union => def_kind::UNION,
        _ => def_kind::OTHER,
    }
}

fn item_hir_kind(kind: busty_syntax::ItemKind) -> u8 {
    match kind {
        busty_syntax::ItemKind::Fn => hir_kind::FN_ITEM,
        busty_syntax::ItemKind::Struct | busty_syntax::ItemKind::Union => hir_kind::STRUCT_ITEM,
        _ => hir_kind::OTHER_ITEM,
    }
}

/// One item's object, written under a name that carries the crate's artifact stem.
///
/// The backend names it after the item's symbol, which is `main` for every binary
/// crate: two bins built into one `--out-dir` (cargo builds a workspace's bins
/// there, in parallel) would then write the same file, and a build could link one
/// crate's entry point into another. `-C extra-filename` makes the stem unique per
/// crate, which is why rustc's own objects carry it.
/// Transient `Object` views over on-disk object paths, for the linker
/// steps: every path's bytes are already on disk (see `write_object`), so
/// `bytes` stays empty and no copy of any object is made. Built once at
/// link time and dropped with the step.
fn object_views(paths: &[PathBuf]) -> Vec<Object> {
    paths.iter().map(|p| Object { name: p.display().to_string(), bytes: Vec::new() }).collect()
}

/// Record one emitted object for the link step. A streaming archive build
/// appends its bytes to the one pack file — symbols harvested in RAM, no
/// `.o` on disk, no path recorded — and the member is named exactly as
/// `write_object` would have named the file, so the archive is unchanged.
/// Every other build writes the per-item file and records it in `written`.
fn record_object(s: &mut Session, inv: &Invocation, stem: &str, def: DefId, object: &Object) {
    if s.stream_archive {
        let result = (|| -> Result<(), String> {
            if s.pack.is_none() {
                s.pack = Some(busty_codegen::native::ar::PackWriter::create_in(Path::new(&inv.out_dir), stem)
                    .map_err(|e| format!("could not create {}: {e}", Path::new(&inv.out_dir).display()))?);
            }
            s.pack.as_mut().expect("pack just created")
                .append(&format!("{stem}.{def}.o"), &object.bytes)
                .map_err(|e| format!("could not write object for def {def}: {e}"))
        })();
        if let Err(message) = result {
            s.diags.error(Code::UNSUPPORTED, Span::DUMMY, message);
        }
        return;
    }
    // `--emit=obj -o <path>` names one file for the crate, and this compiler has
    // one object per item. The items still go to disk one at a time — the
    // residency rule — into a scratch directory, and `one_object_at` merges them
    // into the named path once the pass is over. Not into the named path item by
    // item: a path holds one object, so that overwrote the last writer and left a
    // file carrying only the final item's symbols, which linked into a program
    // with every other item's code missing.
    let flat = object_only_output(inv).is_some();
    let object_path = match s.object_scratch_path(stem, def, flat) {
        Ok(path) => path,
        Err(message) => {
            s.diags.error(Code::UNSUPPORTED, Span::DUMMY, message);
            return;
        }
    };
    write_object(&object_path, object, &mut s.diags);
    if !flat {
        wrote_object(s, &object_path);
    }
}

/// The one path `--emit=obj -o <path>` names for the crate's object: the shape
/// where the invocation asked for objects alone, with no link to consume them.
fn object_only_output(inv: &Invocation) -> Option<&Path> {
    match (&inv.output, inv.emit.obj, inv.emit.link) {
        (Some(path), true, false) => Some(path),
        _ => None,
    }
}

impl Session {
    /// Where `def`'s object goes, creating this build's scratch and the
    /// directory inside it on the way.
    ///
    /// A directory of the caller's is never the answer: the objects are keyed by
    /// the crate's artifact stem, which is `busty_out` for every invocation that
    /// names no `--crate-name`, so an object store in the working directory holds
    /// files two `bustc` processes both own — and a build system runs more than
    /// one at a time.
    ///
    /// `flat` is the one-object shape, whose objects `one_object_at` merges into
    /// the single path `-o` names: that shape wants one directory, not a store
    /// keyed for a link line.
    fn object_scratch_path(&mut self, stem: &str, def: DefId, flat: bool) -> Result<PathBuf, String> {
        if self.object_scratch.is_none() {
            self.object_scratch = Some(ObjectScratch::create()?);
        }
        let scratch = self.object_scratch.as_ref().expect("just created");
        let dir = if flat { scratch.flat() } else { scratch.shard(stem, def) };
        std::fs::create_dir_all(&dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
        Ok(dir.join(format!("{stem}.{def}.o")))
    }
}

/// The one directory a build's per-item objects are written into: unique to the
/// process, outside the caller's working directory and the artifact directory
/// both, and removed whole when the build ends.
///
/// rustc writes no object where it was started, and this is the compatibility
/// that makes the compiler a drop-in. What a caller saw without it: two
/// invocations in one directory, same `busty_out.obj{def % 64}/{stem}.{def}.o`,
/// each deleting the other's objects — `ld` failing on `file truncated` or a
/// missing `SHT_SYMTAB_SHNDX`, and, when the race fell the other way and no
/// link failed at all, a binary linked out of another compile's objects that
/// exits 0 and prints the wrong program.
///
/// The directory is this run's scratch in the sense the one-object shape's
/// directory was, one level up: every link that reads it runs before the build
/// returns, and `Drop` takes it back on every path out, a panicking one
/// included. A process killed by a signal cannot be unwound through, so the name
/// carries the pid and a later run that inherits the number steps over the taken
/// name instead of writing into it; what a killed run leaves holds only object
/// bytes, under the same `busty-objects-` prefix in the temp directory.
pub struct ObjectScratch {
    root: PathBuf,
}

/// The scratch directory a build is writing objects into, when one is live.
///
/// The session owns it, but a panic in the shipped profile never unwinds through
/// the session: `panic = "abort"` is what the release binary is built with, and
/// the ICE hook (`install_ice_hook`) answers 101 from the panic hook and exits
/// the process. So the one place a crash's scratch can be taken back is there,
/// and this is how it finds it. Ordinary exits need none of this:
/// `ObjectScratch`'s `Drop` runs.
static LIVE_SCRATCH: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

/// Remove the live scratch directory, if a build has one. Called by the ICE hook
/// before it exits; the hook runs on whichever thread panicked, so the directory
/// it takes is whatever this process is writing at that moment.
pub fn discard_object_scratch() {
    let taken = match LIVE_SCRATCH.lock() {
        Ok(mut live) => live.take(),
        Err(poisoned) => poisoned.into_inner().take(),
    };
    if let Some(root) = taken {
        let _ = std::fs::remove_dir_all(root);
    }
}

impl ObjectScratch {
    fn create() -> Result<ObjectScratch, String> {
        let base = std::env::temp_dir();
        for attempt in 0..64 {
            let root = base.join(format!("busty-objects-{}-{attempt}", std::process::id()));
            match std::fs::create_dir(&root) {
                Ok(()) => {
                    match LIVE_SCRATCH.lock() {
                        Ok(mut live) => *live = Some(root.clone()),
                        Err(poisoned) => *poisoned.into_inner() = Some(root.clone()),
                    }
                    return Ok(ObjectScratch { root });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("could not create {}: {e}", root.display())),
            }
        }
        Err(format!(
            "could not create a scratch directory under {}: 64 names for pid {} are taken",
            base.display(),
            std::process::id()
        ))
    }

    /// The flat directory `--emit=obj -o <path>` writes through.
    fn flat(&self) -> PathBuf {
        self.root.join("one")
    }

    /// The shard `def`'s object goes in. Ext4's create cost grows with a
    /// directory's entry count, which is what sharding answers (see
    /// `write_object`); the shards live inside the root, so they are this run's
    /// like it is.
    fn shard(&self, stem: &str, def: DefId) -> PathBuf {
        self.root.join(format!("{stem}.obj{}", def % 64))
    }
}

impl Drop for ObjectScratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
        // The process may compile again (the doctest runner drives this compiler
        // in-process), so the live directory is cleared only when it is this one.
        match LIVE_SCRATCH.lock() {
            Ok(mut live) if live.as_deref() == Some(self.root.as_path()) => *live = None,
            Ok(_) => {}
            Err(poisoned) => {
                let mut live = poisoned.into_inner();
                if live.as_deref() == Some(self.root.as_path()) {
                    *live = None;
                }
            }
        }
    }
}

/// The merged artifact `--emit=obj -o <path>` names: the crate's objects, in one
/// file.
///
/// rustc answers this shape by collapsing the crate into a single codegen unit
/// and warning that it reset `-C codegen-units`; the artifact it writes is one
/// object holding every item. This compiler's objects are one per item and are
/// merged here by a relocatable link (`cc -r`), which is the operation that gets
/// this right: each item's IR names its own string literals `.str.0`, so
/// concatenating the objects would resolve item B's relocations against item A's
/// literals, while a partial link keeps item-local symbols distinct by identity.
/// One object needs no link at all and is copied, so a crate of one item writes
/// byte-for-byte what it wrote before this shape was merged.
///
/// A host whose linker is missing refuses the merged shape by name; `--emit=obj
/// --out-dir` writes the objects and needs no linker, which is the alternative
/// the message names.
fn one_object_at(s: &mut Session, inv: &Invocation) -> Result<(), String> {
    let Some(dir) = s.object_scratch.as_ref().map(|scratch| scratch.flat()) else {
        // Not this shape, or no item produced an object (a crate of no items
        // emits none, as rustc emits none for it).
        return Ok(());
    };
    let Some(named) = object_only_output(inv) else { return Ok(()) };
    if !dir.is_dir() {
        return Ok(());
    }
    let mut objects: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map_err(|e| format!("could not read {}: {e}", dir.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    objects.sort();
    let written = match objects.len() {
        0 => Ok(()),
        1 => std::fs::copy(&objects[0], named)
            .map(drop)
            .map_err(|e| format!("could not write {}: {e}", named.display())),
        _ => s.linker.merge_relocatable(&object_views(&objects), named, inv),
    };
    written?;
    if !objects.is_empty() {
        // A failure further down takes the artifact back with the rest of them.
        s.written.push(named.to_path_buf());
    }
    Ok(())
}

fn write_object(path: &Path, object: &Object, diags: &mut Diags) {
    // `-o` names the artifact rustc was asked for, and for an object-only build
    // that artifact is the object: `rustc --emit=obj -o x.o a.rs` writes `x.o`.
    // Ignoring it left the requested file unwritten and the object under the
    // out-dir, which is the one thing `-o` exists to decide. That shape writes
    // through the scratch's flat directory instead, because one path cannot hold
    // a crate's objects: `one_object_at` merges them into the path once they all
    // exist.
    // One file per item in one directory is the crate's object store, and
    // ext4 create cost in a single directory grows with its entry count —
    // measured 9,037 files/s empty to 609/s at 40k files on this host, which
    // is the whole residual `tier:200k` superlinearity (objects/s decays
    // 1,461 -> 560 across the item pass). Sharding by def keeps every
    // directory at ~1/64th of the crate's objects; the archive's member
    // names are basenames, so the `.rlib` it writes is unchanged.
    if let Err(e) = std::fs::write(path, &object.bytes) {
        diags.error(Code::UNSUPPORTED, Span::DUMMY, format!("could not write {}: {e}", path.display()));
    }
}

/// One object's path, recorded so a failed build can remove it and the
/// archive/link step can name it. One list, not two: `objects` used to hold a
/// second `Object{name, bytes}` copy of every path beside this one.
fn wrote_object(s: &mut Session, path: &Path) {
    s.written.push(path.to_path_buf());
}

fn read_input(inv: &Invocation) -> Result<(String, String), String> {
    match &inv.input {
        Some(path) if path.as_os_str() == "-" => {
            let mut buf = String::new();
            io::Read::read_to_string(&mut io::stdin(), &mut buf).map_err(|e| format!("could not read stdin: {e}"))?;
            Ok(("<stdin>".to_owned(), buf))
        }
        Some(path) => std::fs::read_to_string(path)
            .map(|text| (path.display().to_string(), text))
            .map_err(|e| format!("could not read {}: {e}", path.display())),
        None => Err("no input file".to_owned()),
    }
}

/// A phase kept errors, so every phase after it did not run. Say so.
///
/// The diagnostics printed above are what this build produced, not the crate's whole
/// list: a body that was never checked cannot refuse anything, and a failure that
/// reads as a complete one is how a skipped check becomes a green number. The line is
/// `BUSTY001` because a build that stopped short is a defect of the run, not a
/// finding about the program — `busty-driver/tests/corpus_diff.rs` treats that code as
/// a bug wherever it appears first.
fn stop_at(s: &mut Session, inv: &Invocation, phase: Phase, input: Option<&Path>) -> Status {
    let next = PHASE_ORDER
        .iter()
        .position(|p| *p == phase)
        .and_then(|at| PHASE_ORDER.get(at + 1).copied());
    let did_not = match next {
        Some(next) => format!("`{}` and every phase after it did not run", next.name()),
        None => "no phase after it was left to run".to_owned(),
    };
    // A note in the only form this diagnostic surface has: a codeless warning. It is
    // not a second finding about the program — the build already failed above — and
    // it carries no code, because a refusal row asserts exactly the one code it met
    // and two codes on one crate is exactly what this line must not become.
    s.diags.push(busty_diag::Diagnostic::warning(
        None,
        Span::DUMMY,
        format!(
            "the build stopped at `{}`: {did_not}, so the errors above are not the crate's whole list",
            phase.name()
        ),
    ));
    finish(s, inv, input)
}

fn finish(s: &mut Session, inv: &Invocation, input: Option<&Path>) -> Status {
    // A stop boundary the build never reached has no reading: the arenas at that
    // moment do not exist, and reporting the last boundary reached instead would
    // print a number for a phase this run never entered.
    if let Some(wanted) = s.stop_after {
        if !s.stopped {
            // The fused per-item phases all enter the trace before the pass runs,
            // so naming the last of them would blame a phase the failure is not
            // about. The pass is named as one region, which is what it is.
            let reached = match s.trace.last() {
                Some(Phase::Typeck | Phase::Mir | Phase::BorrowCheck | Phase::Mono | Phase::Codegen) => {
                    "the per-item pass"
                }
                Some(phase) => phase.name(),
                None => "nothing",
            };
            s.diags.error(
                Code::NOT_BUILT,
                Span::DUMMY,
                format!(
                    "the stop boundary `{}` was not reached: the build stopped at `{}`, so no \
reading is reported for `{}`",
                    wanted.name(),
                    reached,
                    wanted.name()
                ),
            );
        }
    }
    // A pack the link step did not consume (a refusal, a stop boundary, a
    // failed item) is this run's scratch: close and remove it here, on every
    // terminal path, so no `.busty-pack-*` temp outlives the build.
    if let Some(pack) = s.pack.take() {
        pack.discard();
    }
    // Every object this run wrote, and the scratch directory they live in, are
    // this run's: a build that did not finish hands no artifact to a later link,
    // and a finished one leaves nothing but the artifact it was asked for. The
    // files are removed by name first because an artifact the one-object shape
    // merged lives in the caller's directory, not in the scratch; the scratch
    // itself goes when the session does (`ObjectScratch`'s `Drop`), which is the
    // one place that also catches a panicking build.
    if s.diags.has_errors() {
        for path in s.written.drain(..) {
            let _ = std::fs::remove_file(&path);
        }
    }
    if s.stop_after.is_some() {
        s.stamps.stop = Some((
            s.stop_after.map(|b| b.name().to_owned()).unwrap_or_default(),
            s.stopped,
        ));
    }
    if s.stamps.wanted() {
        if let Err(e) = s.stamps.write(inv, input) {
            s.diags.push(busty_diag::Diagnostic::warning(
                None,
                Span::DUMMY,
                format!("could not write the phase stamps: {e}"),
            ));
        }
    }
    if s.diags.has_errors() { Status::Failure } else { Status::Success }
}

/// Set by [`compile`] so [`Session::emit`] knows which format to write.
impl Session {
    pub fn set_error_format(&mut self, format: ErrorFormat) {
        self.error_format_hint = format;
    }

    pub fn phase_order() -> &'static [Phase] {
        &PHASE_ORDER
    }

    pub fn print_memory(&self) {
        for (name, bytes) in self.memory_rows() {
            println!("{name} {bytes}");
        }
        // The rows a measured run has and an unmeasured one does not. `ast` is the
        // parsed item tree's statement storage — the tree the bodies in `bodies`
        // were lowered from — and `resolution` the resolver's tables; `live_heap`
        // and `peak_heap` are the allocator's own reading, which counts the bytes
        // no row above owns.
        if self.accounting {
            let (ast, tokens, resolution) = crate::accounting::rows();
            println!("ast {ast}");
            println!("ast_live {}", self.tree_live);
            println!("tokens {tokens}");
            println!("resolution {resolution}");
            println!("live_heap {}", crate::accounting::live());
            println!("peak_heap {}", crate::accounting::peak_total());
        }
    }

    pub fn is_print_memory(inv: &Invocation) -> bool {
        inv.prints.contains(&Print::Memory)
    }

    /// What the parsed tree costs, as one JSON object: the nodes by class, the
    /// inline bytes per node, and the share of a node that is its span.
    ///
    /// The numbers are the tree's own storage — one `size_of` per node — plus the
    /// heap payload the nodes own. Nothing here is an inferred constant: a class
    /// row exists because a node of that class was built, so an empty census is a
    /// crate with no bodies rather than a measurement that did not run.
    pub fn print_ast_census(&self) {
        let census = busty_syntax::census::snapshot();
        let mut sizes = busty_syntax::census::sizes();
        // The checked tree is the second of the three a body is carried in, and
        // the parse census cannot see it: its width is what decides whether the
        // first one's matters.
        sizes.extend(busty_typeck::sizes());
        let classes: Vec<String> = census
            .classes
            .iter()
            .map(|(name, class)| {
                format!(
                    "{{\"class\":\"{}\",\"nodes\":{},\"inline_bytes\":{},\"span_bytes\":{},\"boxes\":{}}}",
                    name, class.nodes, class.inline_bytes, class.span_bytes, class.boxes
                )
            })
            .collect();
        let sizes: Vec<String> = sizes
            .iter()
            .map(|(name, bytes)| format!("\"{name}\":{bytes}"))
            .collect();
        // The flat representation, built from the same bodies in the same compile:
        // its node count and bytes, the tables they sit in, and the bodies the
        // subset could not express — a coverage denominator beside the number.
        let arena_rows: Vec<String> = census
            .arena
            .rows
            .iter()
            .map(|(row, bytes)| format!("\"{row}\":{bytes}"))
            .collect();
        let refusals: Vec<String> = census
            .arena
            .refusals
            .iter()
            .map(|(why, count)| format!("{{\"why\":{},\"bodies\":{}}}", json_string(why), count))
            .collect();
        println!(
            "{{\"bodies\":{},\"nodes\":{},\"stmt_nodes\":{},\"expr_nodes\":{},\"inline_bytes\":{},\"span_bytes\":{},\"boxes\":{},\"heap_bytes\":{},\"bytes_per_node\":{:.2},\"sizes\":{{{}}},\"classes\":[{}],\"arena\":{{\"bodies\":{},\"statements\":{},\"nodes\":{},\"bytes\":{},\"bytes_per_node\":{:.2},\"refused_bodies\":{},\"rows\":{{{}}},\"refusals\":[{}]}}}}",
            census.bodies,
            census.nodes(),
            census.stmts.nodes,
            census.expr.nodes,
            census.inline_bytes(),
            census.span_bytes(),
            census.boxes(),
            census.heap_bytes,
            census.bytes_per_node(),
            sizes.join(","),
            classes.join(","),
            census.arena.bodies,
            census.arena.statements,
            census.arena.nodes,
            census.arena.bytes,
            census.arena.bytes_per_node(),
            census.arena.refused_bodies,
            arena_rows.join(","),
            refusals.join(",")
        );
    }

    pub fn is_print_ast_census(inv: &Invocation) -> bool {
        inv.prints.contains(&Print::AstCensus)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::parse_args;
    use crate::Status;
    use busty_codegen::{Backend, CodegenItem, Object};
    use std::ffi::OsString;

    /// A floor that carries the `alloc` crate's surface and nothing else demand-only.
    ///
    /// The surface used to be spliced into every floor, so a test that varies one
    /// other part holds it at that pre-split default instead of restating it.
    fn alloc_surface() -> Floor {
        Floor { alloc_crate: true, ..Floor::default() }
    }

    /// The scalar `Display` impls are spliced for a crate that names `Display`, and
    /// only for one: `{}` of a number is a leaf, so the rows exist for a body that
    /// *forwards* to them and a crate with no `impl Display` never reaches them.
    ///
    /// The text rows are not this fragment's to lose — `Display for str` and the
    /// error types live in the always-spliced floor — so the elided arm has to keep
    /// them, which is the half of the cut that would break a present-day crate.
    #[test]
    fn the_scalar_display_impls_are_spliced_only_when_a_crate_names_display() {
        let with = core_prelude(Floor { display_rows: true, ..alloc_surface() });
        let without = core_prelude(alloc_surface());
        for row in ["macro_rules! display_int {", "macro_rules! display_uint {", "impl Display for bool {"] {
            assert!(with.contains(row), "the demanded floor lacks `{row}`");
            assert!(!without.contains(row), "the elided floor still carries `{row}`");
        }
        for kept in ["impl Display for str {", "pub trait Display {"] {
            assert!(without.contains(kept), "the elided floor lost `{kept}`");
        }
        // The word is read out of code and not prose: a comment that names the trait
        // asks for nothing, and an `impl Display` header is what asks for the rows.
        assert!(crate::prelude::names_display(std::iter::once("impl Display for V {\n")));
        assert!(crate::prelude::names_display(std::iter::once("fn f<T: std::fmt::Display>(t: T) {}\n")));
        assert!(!crate::prelude::names_display(std::iter::once("// Display is a trait\nfn f() {}\n")));
        assert!(!crate::prelude::names_display(std::iter::once("fn f() {}\n")));
    }

    /// The self-check that a crate's own bodies all reached codegen, **and** the
    /// boundary the body-carry walk put in it.
    ///
    /// `a body was lowered and never emitted` is `BUSTY001`. The carry walk checks a
    /// generic item's body in order to encode it, and a closure inside one lands in the
    /// store as a body this crate never emits — it belongs to a template the *dependent*
    /// emits. So the scan is handed the body count read from before the walk, and the
    /// three assertions below are the sentence and its boundary: a body of the crate's
    /// own with no object is `BUSTY001`, the same body with one is not, and a body above
    /// the count is not the crate's to emit. A guard nothing can falsify is a deleted
    /// assertion wearing a comment.
    #[test]
    fn a_body_lowered_and_never_emitted_is_still_the_sentence() {
        let mut store = busty_store::Store::new();
        let file = store.add_file("a.rs", 10).expect("a source file");
        let def = store.add_def(busty_store::DefRow { file, ..busty_store::DefRow::default() });
        let body = store.add_body(busty_store::BodyData { owner: def, first_hir: 0, end_hir: 1, stmts: 1 });
        let mut diags = Diags::new();
        let res = busty_resolve::register(
            &mut store,
            busty_syntax::ParsedFile { file: FileId(0), items: Vec::new(), attrs: Vec::new() },
            busty_resolve::ConstFns::default(),
            &busty_resolve::Externs::default(),
            &[],
            &[],
            false,
            &mut diags,
        );
        let scheduled = std::collections::HashSet::new();
        let abandoned = std::collections::HashSet::new();
        let crate_bodies = store.counts().bodies;

        assert!(
            bodies_without_objects(&store, &res, &[], &[], &scheduled, &abandoned, crate_bodies),
            "a body of this crate's own that reached no object is `BUSTY001`, not a finished crate"
        );
        assert!(
            !bodies_without_objects(&store, &res, &[def], &[], &scheduled, &abandoned, crate_bodies),
            "an emitted body is the whole of what the check asks for"
        );
        assert!(
            !bodies_without_objects(&store, &res, &[], &[], &scheduled, &abandoned, body),
            "a body the carry walk lowered is not the crate's to emit"
        );
        let abandoned = std::iter::once(def).collect();
        assert!(
            !bodies_without_objects(&store, &res, &[], &[], &scheduled, &abandoned, crate_bodies),
            "a body from a discarded check attempt is not the crate's to emit"
        );
    }

    /// The floor's `alloc::rc` re-export and the `"rc"` fragment are one decision.
    /// The re-export names `crate::std::rc`, so a crate handed the re-export must
    /// keep the module it names, and a crate that names neither pays for neither.
    #[test]
    fn the_rc_re_export_and_the_rc_module_are_spliced_together() {
        let with = core_prelude(Floor { alloc_rc: true, ..alloc_surface() });
        let without = core_prelude(alloc_surface());
        assert!(with.contains("pub use crate::std::rc::Rc"), "the demanded floor lacks the `alloc::rc` re-export");
        assert!(!without.contains("crate::std::rc"), "the elided floor still names `std::rc`");

        // proc-macro2's spelling: the crate reaches `Rc` through `alloc::rc` and
        // nothing else. One scan has to keep both halves for it.
        let crate_text = "use alloc::rc::Rc;\nfn main() { let _r = Rc::new(1u64); }\n";
        assert!(crate::prelude::names_rc(std::iter::once(crate_text)), "`alloc::rc::Rc` is not seen by the `rc` scan");
        let mut words = std::collections::HashSet::new();
        crate::prelude::collect_words(crate_text, &mut words);
        assert!(
            crate::prelude::demanded_by(&words, &core_prelude(Floor { alloc_rc: true, ..alloc_surface() })).contains(&"rc"),
            "the floor re-exports `crate::std::rc` but `rc` was demanded away"
        );

        // And the other side: a crate that names neither keeps neither.
        let plain = "fn main() { println!(\"hi\"); }\n";
        assert!(!crate::prelude::names_rc(std::iter::once(plain)));
        let mut none = std::collections::HashSet::new();
        crate::prelude::collect_words(plain, &mut none);
        assert!(!crate::prelude::demanded_by(&none, &core_prelude(alloc_surface())).contains(&"rc"));
    }

    /// The four radix traits are named and never reached from a format string — a
    /// `{:x}` of an integer is a leaf that prints the digits itself — so the
    /// crate's own words are the whole of the demand. A program that formats an
    /// integer keeps none of the twelve widths' rows, and one that writes `impl
    /// LowerHex for …`, a `T: Octal` bound or `Binary::fmt(..)` keeps all of them.
    #[test]
    fn the_radix_rows_arrive_only_with_their_names() {
        let with = core_prelude(Floor { radix: true, ..alloc_surface() });
        let without = core_prelude(alloc_surface());
        assert!(with.contains("pub trait Binary {"), "the demanded floor lacks the trait");
        assert!(with.contains("pub trait LowerHex {"), "the demanded floor lacks the trait");
        assert!(with.contains("fn write_radix("), "the demanded floor lacks the digit loop");
        assert!(!without.contains("LowerHex"), "the elided floor still carries the radix rows");

        assert!(crate::prelude::names_radix(std::iter::once("impl fmt::LowerHex for W {}\n")));
        assert!(crate::prelude::names_radix(std::iter::once("fn f<T: Octal>(x: T) {}\n")));
        // A radix placeholder is the leaf's, and a sentence is not a reference: a
        // crate that only formats integers, or only mentions a trait in prose,
        // parses none of the rows.
        assert!(!crate::prelude::names_radix(std::iter::once("fn main() { println!(\"{:x}\", 255); }\n")));
        assert!(!crate::prelude::names_radix(std::iter::once("// a LowerHex comment\nfn main() {}\n")));
    }

    /// The `core::sync::atomic` re-export and the `"sync"` fragment are one
    /// decision, on the same rule as `alloc::rc`: a crate that names no atomic keeps
    /// neither, and a crate that names one keeps both. Before this the floor named
    /// `crate::std::sync::atomic` in every crate's text, and `demanded_by` keeps a
    /// module the floor names — so a `fn main()` parsed and laid out 963 lines of
    /// atomics, `Mutex`, `RwLock` and their kernel stubs it never mentions.
    #[test]
    fn the_atomic_re_export_and_the_sync_module_are_spliced_together() {
        let with = core_prelude(Floor { atomic: true, ..alloc_surface() });
        let without = core_prelude(alloc_surface());
        assert!(with.contains("pub use crate::std::sync::atomic::{"), "the demanded floor lacks the atomic re-export");
        assert!(!without.contains("crate::std::sync"), "the elided floor still names `std::sync`");

        assert!(crate::prelude::names_atomic(std::iter::once("use std::sync::atomic::AtomicUsize;\n")));
        assert!(crate::prelude::names_atomic(std::iter::once("static N: AtomicU32 = AtomicU32::new(0);\n")));
        assert!(crate::prelude::names_atomic(std::iter::once("use core::sync;\n")), "the module word alone is a use");
        // `std::cmp::Ordering` is a different type with the same name: a crate that
        // writes it needs no atomic, and a crate writing an atomic names its width.
        assert!(!crate::prelude::names_atomic(std::iter::once("use std::cmp::Ordering;\n")));

        // A crate that names an atomic keeps the fragment its re-export reaches.
        let mut words = std::collections::HashSet::new();
        crate::prelude::collect_words("use std::sync::atomic::AtomicUsize;\n", &mut words);
        assert!(
            crate::prelude::demanded_by(&words, &core_prelude(Floor { atomic: true, ..alloc_surface() }))
                .contains(&"sync"),
            "the floor re-exports `crate::std::sync::atomic` but `sync` was demanded away"
        );
    }

    /// The two sequence walks a program can name are separate demand decisions: a
    /// crate that writes `slice::Iter` parses that module and not the owned walk,
    /// one that writes `IntoIter` parses the owned walk only, and one that writes
    /// neither parses neither. A prelude change that is not demand-spliced is a
    /// floor regression, so each half is proved absent from the elided floor.
    #[test]
    fn the_sequence_walk_types_are_spliced_only_when_a_crate_names_one() {
        let without = core_prelude(alloc_surface());
        assert!(!without.contains("pub struct Iter<'a, T>"), "the elided floor declares `slice::Iter`");
        assert!(!without.contains("pub struct IntoIter<T>"), "the elided floor declares `vec::IntoIter`");

        let slice = core_prelude(Floor { slice_iter: true, ..alloc_surface() });
        assert!(slice.contains("pub struct Iter<'a, T>"), "the demanded floor lacks `slice::Iter`");
        assert!(!slice.contains("pub struct IntoIter<T>"), "`slice::Iter`'s demand spliced `vec::IntoIter`");

        let owned = core_prelude(Floor { vec_into_iter: true, ..alloc_surface() });
        assert!(owned.contains("pub struct IntoIter<T>"), "the demanded floor lacks `vec::IntoIter`");
        assert!(!owned.contains("pub struct Iter<'a, T>"), "`vec::IntoIter`'s demand spliced `slice::Iter`");

        // `Iterator` is a different name and a different item: the trait's crate
        // must not pay for the type, and the type's crate must be seen.
        assert!(crate::prelude::names_slice_iter(std::iter::once("fn f(i: &mut slice::Iter<u8>) {}\n")));
        assert!(!crate::prelude::names_slice_iter(std::iter::once("fn f<I: Iterator<Item = u8>>(i: I) {}\n")));
        assert!(crate::prelude::names_vec_into_iter(std::iter::once("let it: vec::IntoIter<u8> = v.into_iter();\n")));
    }

    /// `core::slice` is one module holding the two items a crate asks for by name, so
    /// a crate that writes either name gets the module and a crate that writes neither
    /// gets no text at all. One block means one `core::slice`: two would be `E0428` on
    /// a program rustc accepts, and a stub in a block no `pub mod` names is a stub
    /// `scripts/stub_body_audit.py` cannot attribute.
    #[test]
    fn the_slice_module_is_spliced_only_when_a_crate_writes_one_of_its_names() {
        let without = core_prelude(alloc_surface());
        assert!(!without.contains("fn from_raw_parts"), "the elided floor declares `from_raw_parts`");
        assert!(!without.contains("pub mod slice"), "the elided floor opens a `core::slice`");

        for (wants, why) in [
            (Floor { slice_parts: true, ..alloc_surface() }, "`from_raw_parts`"),
            (Floor { slice_iter: true, ..alloc_surface() }, "`slice::Iter`"),
            (Floor { slice_iter: true, slice_parts: true, ..alloc_surface() }, "both names"),
        ] {
            let text = core_prelude(wants);
            assert_eq!(text.matches("pub mod slice {").count(), 1, "{why} opened more than one `core::slice`: {text}");
            assert!(text.contains("pub unsafe fn from_raw_parts<T>"), "{why} lacks `from_raw_parts`: {text}");
            assert!(text.contains("pub struct Iter<'a, T>"), "{why} lacks `slice::Iter`: {text}");
        }

        assert!(crate::prelude::names_slice_parts(std::iter::once("let s = slice::from_raw_parts(p, 3);\n")));
        assert!(!crate::prelude::names_slice_parts(std::iter::once("let s: &mut slice::Iter<u8> = i;\n")));
    }

    /// What a three-line `fn main()` materialises, pinned as a set: the `core` floor,
    /// the `std` floor, and the one `std` module its `println!` reaches. Every other
    /// module this build declares is a name the program never writes, so it is text
    /// no compile of `hello` has a reason to parse — and the floor may not name one
    /// of them, because a floor that names a module keeps it for every crate.
    #[test]
    fn a_hello_program_materialises_only_the_module_it_names() {
        let plain = "fn main() { println!(\"hello, rustc\"); }\n";
        let mut words = std::collections::HashSet::new();
        crate::prelude::collect_words(plain, &mut words);
        let demanded = crate::prelude::demanded_by(
            &words,
            &core_prelude(Floor::default()),
        );
        assert!(demanded.is_empty(), "`hello` keeps modules it does not name: {demanded:?}");
        let text = crate::prelude::source(&demanded);
        for elided in ["sync", "ffi", "process", "path", "fs", "env", "time", "cell", "collections", "rc", "os", "io", "str"] {
            assert!(!text.contains(&format!("pub mod {elided} ")), "`{elided}` is spliced into a bare `fn main()`");
        }
    }

    /// The concrete hashers are spliced only for a crate that names one — or one
    /// whose words keep the `collections` surface, whose tables default to
    /// `RandomState` and re-export `DefaultHasher`.
    #[test]
    fn the_hashers_are_spliced_only_when_a_crate_names_one() {
        let with = core_prelude(Floor { hash: true, ..alloc_surface() });
        let without = core_prelude(alloc_surface());
        assert!(with.contains("pub struct SipHasher13 {"), "the demanded floor lacks `SipHasher13`");
        assert!(with.contains("pub struct Fnv {"), "the demanded floor lacks `Fnv`");
        assert!(with.contains("pub struct RandomState;"), "the demanded floor lacks `RandomState`");
        assert!(!without.contains("pub struct SipHasher13 {"), "the elided floor still declares `SipHasher13`");
        assert!(!without.contains("pub struct Fnv {"), "the elided floor still declares `Fnv`");

        // The traits and `impl Hash for str` stay: a derive writes `Hash`, and a
        // crate's own `Hasher` impl names the trait.
        for kept in ["pub trait Hasher {", "pub trait Hash {", "impl Hash for str {"] {
            assert!(without.contains(kept), "the elided floor lost `{kept}`");
        }

        assert!(crate::prelude::names_hasher(std::iter::once("use std::collections::hash_map::DefaultHasher;\n")));
        assert!(crate::prelude::names_hasher(std::iter::once("let mut h = Fnv::new();\n")));
        // A table keeps the `collections` fragment by a name it declares, and that
        // fragment names `RandomState` in its defaults.
        assert!(crate::prelude::names_hasher(std::iter::once("let mut m: HashMap<String, u32> = HashMap::new();\n")));
        assert!(!crate::prelude::names_hasher(std::iter::once("fn main() { println!(\"hi\"); }\n")));
    }

    /// The `core::fmt` `Debug` builders and `pad` are spliced only for a crate that
    /// reaches them, and the cut is the builders and nothing else: the floor either
    /// side of it is the floor it always was, in the order it has.
    #[test]
    fn the_debug_builders_and_pad_are_spliced_only_when_a_crate_reaches_them() {
        let with = core_prelude(Floor { builders: true, ..alloc_surface() });
        let without = core_prelude(alloc_surface());
        for builder in [
            "pub fn pad(",
            "pub fn debug_struct(",
            "pub fn debug_tuple(",
            "pub fn debug_list(",
            "pub struct DebugStruct<",
            "pub struct DebugTuple<",
            "pub struct DebugList<",
        ] {
            assert!(with.contains(builder), "the demanded floor lacks `{builder}`");
            assert!(!without.contains(builder), "the elided floor still carries `{builder}`");
        }

        // The rest of `pub mod fmt` is not the builders' to lose: `Formatter` itself,
        // the impls a `T: Debug` parameter needs, and the `Hasher` trait the text
        // after them ends on.
        for kept in ["pub struct Formatter {", "impl Display for str {", "pub trait Hasher {"] {
            assert!(without.contains(kept), "the elided floor lost `{kept}`");
        }

        // The order the floor has, on both sides of the cut: the builder methods are
        // `impl Formatter`'s tail and `debug_int!` follows them.
        let at = |text: &str, needle: &str| text.find(needle).unwrap_or_else(|| panic!("`{needle}` is missing"));
        assert!(at(&with, "pub fn write_char(") < at(&with, "pub fn pad("));
        assert!(at(&with, "pub fn pad(") < at(&with, "macro_rules! debug_int {"));
        // The scalar `Debug` impls are a part of their own now, and the builders keep
        // them: a derive formats its fields through them.
        assert!(without.contains("pub fn write_char("));
        assert!(!without.contains("macro_rules! debug_int {"));
    }

    /// The `proc_macro` crate is spliced only for a crate that names it, and the
    /// decision is one word scan: `extern crate proc_macro;` is the only item that
    /// binds the crate, so a crate that names the word is the crate that needs the
    /// surface, and every other crate pays nothing for it.
    #[test]
    fn the_proc_macro_crate_is_spliced_only_when_a_crate_names_it() {
        let with = core_prelude(Floor { proc_macro: true, ..alloc_surface() });
        let without = core_prelude(alloc_surface());
        assert!(with.contains("pub mod __busty_proc_macro_crate"), "the demanded floor lacks the `proc_macro` crate");
        assert!(with.contains("pub fn is_available() -> bool"), "the `proc_macro` crate lacks `is_available`");
        assert!(!without.contains("__busty_proc_macro_crate"), "the elided floor still declares `proc_macro`");

        // The module is a root of the crate and not a member of `alloc`: the tail's
        // last line closes `__busty_alloc_crate`, and a `proc_macro` spliced before
        // it would only be reachable as `alloc::__busty_proc_macro_crate`.
        let tail = with.find("pub mod __busty_proc_macro_crate").expect("the module is spliced");
        let alloc_close = with.rfind("pub mod __busty_alloc_crate").expect("the alloc crate is spliced");
        assert!(tail > alloc_close, "the `proc_macro` crate is spliced inside the `alloc` crate");

        // proc-macro2's own item, and the word `proc_macro2` is a different word: a
        // scan that matched a prefix would splice this crate into every dependency
        // that only mentions `proc-macro2`.
        assert!(crate::prelude::names_proc_macro(std::iter::once("extern crate proc_macro;\n")));
        assert!(!crate::prelude::names_proc_macro(std::iter::once("use proc_macro2::TokenStream;\n")));
    }

    /// The `alloc` crate's surface is one decision, and every spelling of it is on
    /// the same side of that decision: the `core::alloc`/`core::borrow` re-exports,
    /// the crate's own modules and the `std` re-exports that name them — because a
    /// re-export of a module the floor elided is an import no program wrote.
    #[test]
    fn the_alloc_crate_surface_is_spliced_only_for_a_crate_that_names_it() {
        let with = core_prelude(alloc_surface());
        let without = core_prelude(Floor::default());
        for kept in [
            "pub mod __busty_alloc_crate {",
            "pub use crate::__busty_alloc_crate::alloc::Layout;",
            "pub use crate::std::borrow::Cow;",
            "pub trait ToOwned {",
            "impl ToOwned for str {",
            "pub trait ToString {",
        ] {
            assert!(with.contains(kept), "the demanded floor lacks `{kept}`");
        }
        assert!(
            without.contains("pub mod __busty_alloc_crate {}"),
            "the elided floor has to bind the crate's name, or `extern crate alloc;` is unresolved"
        );
        for gone in [
            "crate::__busty_alloc_crate::alloc",
            "pub use crate::std::borrow::Cow;",
            "pub trait ToOwned {",
            "pub trait ToString {",
            "pub struct Cow<B: ?Sized>",
        ] {
            assert!(!without.contains(gone), "the elided floor still carries `{gone}`");
        }

        // A call names no declaration at all: `s.to_owned()` is the impl in this
        // fragment answering a method the crate never spells `ToOwned`, so a rule
        // that read only the declared names would elide the thing that answers it.
        assert!(crate::prelude::names_alloc_crate(std::iter::once("fn f(s: &str) { let _ = s.to_owned(); }\n")));
        let mut words = std::collections::HashSet::new();
        crate::prelude::collect_words("fn f(s: &str) { let _ = s.to_owned(); }\n", &mut words);
        assert!(
            crate::prelude::demanded_by(&words, &without).contains(&"alloc"),
            "the floor elided the `alloc` surface but the crate calls one of its impls"
        );
        let quiet = "fn main() { println!(\"hello, rustc\"); }\n";
        assert!(!crate::prelude::names_alloc_crate(std::iter::once(quiet)));
        let mut none = std::collections::HashSet::new();
        crate::prelude::collect_words(quiet, &mut none);
        assert!(!crate::prelude::demanded_by(&none, &without).contains(&"alloc"));
    }

    /// Three more re-exports that name a demand-only `std` fragment, under the same
    /// rule as `alloc::rc`: spliced when the crate names something in them, elided
    /// when it does not, so a crate that never mentions a map pays for no map.
    #[test]
    fn the_alloc_module_re_exports_ride_their_std_fragment() {
        use crate::prelude::AllocModules;
        // Marked by each re-export's own line: the floor's head already names
        // `std::sync::atomic`, so the module path alone would prove nothing.
        let elided = [
            "pub use crate::std::sync::Arc;",
            "pub use crate::std::collections::{BTreeMap, BTreeSet, BinaryHeap, LinkedList, VecDeque};",
            "pub use crate::std::ffi::CString;",
        ];
        let floor = core_prelude(alloc_surface());
        for line in elided {
            assert!(!floor.contains(line), "the elided floor still carries `{line}`");
        }

        let floor = core_prelude(Floor { alloc: AllocModules { sync: true, collections: true, ffi: true }, ..alloc_surface() });
        for line in elided {
            assert!(floor.contains(line), "the demanded floor lacks `{line}`");
        }

        // The crate's own spelling is what decides it, exactly as `names_rc` does: a
        // program that imports `alloc::sync::Arc` names `Arc`, and `Arc` is what keeps
        // `std::sync` -- so the re-export and the fragment are kept together.
        let crate_text = "extern crate alloc;\nuse alloc::sync::Arc;\nfn main() { let _a = Arc::new(1u8); }\n";
        let wanted = crate::prelude::alloc_modules(std::iter::once(crate_text));
        assert!(wanted.sync, "`alloc::sync::Arc` is not seen by the alloc-module scan");
        let mut words = std::collections::HashSet::new();
        crate::prelude::collect_words(crate_text, &mut words);
        assert!(
            crate::prelude::demanded_by(&words, &core_prelude(Floor { alloc: wanted, ..alloc_surface() })).contains(&"sync"),
            "the floor re-exports `crate::std::sync` but `sync` was demanded away"
        );
        let plain = "fn main() { println!(\"hi\"); }\n";
        let quiet = crate::prelude::alloc_modules(std::iter::once(plain));
        assert_eq!(quiet, AllocModules::default(), "a crate naming none of them asks for one");
    }

    /// Every primitive module the floor can splice is a module the scan reads, and
    /// the `std` re-export of each is spliced with it: one decision, so a `pub use`
    /// of a module the floor elided cannot happen. `usize`/`isize` are named in the
    /// always-spliced floor text and must not be declared twice — a second `pub mod`
    /// of one name is `E0428` in the prelude, which every crate would then carry.
    #[test]
    fn every_primitive_module_is_one_the_scan_reads_and_std_re_exports() {
        let declared: Vec<&str> = CORE_PRIM_MODULES()
            .lines()
            .filter_map(|line| line.trim().strip_prefix("pub mod "))
            .map(|rest| rest.trim_end_matches(" {"))
            .collect();
        assert_eq!(declared.len(), 12, "the twelve primitives rustc's `int_module!` and `float_module!` cover: {declared:?}");
        for ty in &declared {
            let path = format!("fn main() {{ let x = core::{ty}::MAX; }}\n");
            assert!(
                crate::prelude::names_primitive_modules(std::iter::once(path.as_str())),
                "the crate writes `core::{ty}` and the scan does not read it"
            );
            let std_path = format!("fn main() {{ let x = std::{ty}::MIN; }}\n");
            assert!(
                crate::prelude::names_primitive_modules(std::iter::once(std_path.as_str())),
                "the crate writes `std::{ty}` and the scan does not read it"
            );
            assert!(
                crate::prelude::STD_PRIM_MODULES().contains(&format!("pub use crate::core::{ty};")),
                "`{ty}` is spliced into `core` and its `std` re-export is not"
            );
            assert!(!matches!(*ty, "usize" | "isize"), "`{ty}` is declared by the always-spliced floor text");
        }
        // A type's own name is not a demand: every crate writes `u32`, and none of
        // them asks for the module by doing so.
        assert!(!crate::prelude::names_primitive_modules(std::iter::once("fn f(x: u32) -> u32 { x }\n")));
    }

    /// The word list is what a program's identifiers are matched against, and a name
    /// this build declares is a name a program may write: the floor's tail — `fmt`,
    /// `borrow::ToOwned` and the rest, spliced after the demand-only `rc` module —
    /// declares as much of the surface as the head does, and the scan read the head
    /// alone for one landing.
    #[test]
    fn the_word_scan_reads_the_whole_floor_including_the_tail() {
        let mut in_head: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut add_head = |text: &str| {
            let mut local = std::collections::HashSet::new();
            crate::prelude::collect_words(text, &mut local);
            in_head.extend(local.into_iter().map(str::to_owned));
        };
        for text in std::iter::once(CORE_PRELUDE())
            .chain(std::iter::once(CORE_FMT_BUILDERS()))
            .chain(std::iter::once(CORE_PRELUDE_AFTER_FMT()))
        {
            add_head(text);
        }
        for bundle in crate::prelude::every_fragment() {
            bundle.with(|text| add_head(text));
        }
        let mut in_tail: std::collections::HashSet<String> = std::collections::HashSet::new();
        {
            let mut local = std::collections::HashSet::new();
            crate::prelude::collect_words(ALLOC_CRATE_MEMBERS(), &mut local);
            in_tail.extend(local.into_iter().map(str::to_owned));
        }
        let only_tail: Vec<&String> = in_tail.difference(&in_head).collect();
        // The count is a guard against a vacuous test, not a fact about the tail: it
        // read 10 while the scan counted words inside comments, and 9 once it stopped,
        // because the tenth was a word the tail's prose carried.
        assert!(only_tail.len() >= 6, "the tail declares only {} words the head and fragments do not", only_tail.len());
        let words = prelude_words();
        for word in &only_tail {
            assert!(words.contains(*word), "`{word}` is declared after the `rc` module and the scan does not read it");
        }
        // Named as well as counted, so the test cannot pass by the tail having
        // nothing the head lacks: these two are its own code.
        for word in ["__busty_raw_alloc_error", "handle_alloc_error"] {
            assert!(in_tail.contains(word) && words.contains(word), "`{word}` is the tail's own and the scan does not read it");
        }
    }

    /// `--print=busty-backend` answers with `SelectedBackend::describe`; the phase
    /// itself names its backend with `Backend::name`. The two strings are the same
    /// fact, so a test holds them together: the first word of the print is the
    /// backend's own name, and that is what makes the print evidence rather than a
    /// second opinion.
    #[test]
    fn the_printed_backend_is_the_one_selected() {
        let target = "x86_64-unknown-linux-gnu".to_owned();
        let native = NativeBackend::new(target.clone(), 0, String::new());
        let llvm = LlvmBackend::new(target, 0, String::new());
        assert_eq!(SelectedBackend::Native.describe(), native.name());
        let (word, assembler) = SelectedBackend::Llvm.describe().split_once(' ').expect("the llvm print names its assembler");
        assert_eq!(word, llvm.name());
        assert_eq!(assembler, if cfg!(feature = "llvm") { "assembler=in-process" } else { "assembler=child" });
    }

    struct DryLinker {
        called: usize,
        objects: usize,
    }

    impl Linker for DryLinker {
        fn link(&mut self, objects: &[Object], _out: &Path, _inv: &Invocation) -> Result<(), String> {
            self.called += 1;
            self.objects = objects.len();
            Ok(())
        }

        fn link_shared(&mut self, objects: &[Object], _out: &Path, _inv: &Invocation) -> Result<(), String> {
            self.called += 1;
            self.objects = objects.len();
            Ok(())
        }

        fn archive(&mut self, objects: &[Object], _out: &Path) -> Result<(), String> {
            self.called += 1;
            self.objects = objects.len();
            Ok(())
        }

        fn archive_packed(&mut self, pack: busty_codegen::native::ar::PackWriter, _out: &Path) -> Result<(), String> {
            self.called += 1;
            self.objects = pack.member_count();
            Ok(())
        }

        fn merge_relocatable(&mut self, objects: &[Object], _out: &Path, _inv: &Invocation) -> Result<(), String> {
            self.called += 1;
            self.objects = objects.len();
            Ok(())
        }
    }

    /// An object per item with no LLVM in it: the unit tests are about the phase
    /// order and the store's rows, and the one test that proves the emitted module
    /// is real drives the real binary through cargo.
    struct NullBackend {
        items: usize,
    }

    impl Backend for NullBackend {
        fn codegen_item(&mut self, item: CodegenItem<'_>) -> Result<Object, String> {
            self.items += 1;
            Ok(Object { name: format!("{}.o", item.symbol), bytes: Vec::new() })
        }

        fn name(&self) -> &'static str {
            "null"
        }
    }

    fn write_crate(body: &str) -> PathBuf {
        // A fresh directory per call. Keyed on the body's length the tests shared
        // one, and two of them writing the same twelve bytes could truncate the
        // file between a write and another test's read — which CI caught as an
        // empty crate that compiled successfully.
        static SEQ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("bustc-{}-{}", std::process::id(), seq));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("lib.rs");
        std::fs::write(&path, body).unwrap();
        path
    }

    /// The first *error* a session recorded. A build also carries warnings (an
    /// accepted-and-ignored `-C` flag says so out loud), so a test that is about a
    /// refusal asks for the refusal rather than for whatever was said first.
    fn first_error(s: &Session) -> &busty_diag::Diagnostic {
        s.diags
            .items()
            .iter()
            .find(|d| d.level == busty_diag::Level::Error)
            .unwrap_or_else(|| panic!("the session recorded no error: {:?}", s.diags.items()))
    }

    fn session_with(inv: &Invocation) -> Session {
        let mut s = Session::new(inv);
        s.linker = Box::new(DryLinker { called: 0, objects: 0 });
        s.backend = Box::new(NullBackend { items: 0 });
        s
    }

    fn inv_for(path: &Path, extra: &str) -> Invocation {
        // Each crate gets its own output directory: a test reads the artifact the
        // build wrote there, and two tests sharing one directory would read each
        // other's.
        let out = path.parent().map(|d| d.join("out")).unwrap_or_else(std::env::temp_dir);
        std::fs::create_dir_all(&out).unwrap();
        let mut argv: Vec<OsString> = vec![
            "--crate-name".into(),
            "hello".into(),
            "--edition=2024".into(),
        ];
        argv.push("--out-dir".into());
        argv.push(out.to_string_lossy().into_owned().into());
        if !extra.contains("--crate-type") {
            argv.extend([OsString::from("--crate-type"), OsString::from("bin")]);
        }
        argv.extend(extra.split_whitespace().map(OsString::from));
        argv.push(path.as_os_str().to_owned());
        parse_args(argv).expect("the invocation parses")
    }

    /// The rows a program of its own wrote.
    ///
    /// The standard library's declarations are spliced into the crate root before
    /// lowering, so the store holds them beside the program's items. They are the
    /// compiler's, not the program's: the budget rows are the program's own, and a
    /// count that included them would grow with the library rather than with the
    /// code being compiled. Which file is the prelude's is the session's own
    /// answer, never a guess about a file name.
    fn crate_rows(s: &Session) -> (u32, u32, u32) {
        let preludes = s.preludes();
        let owner_of = |def: DefId| s.store.defs.get(def as usize).map(|row| row.file);
        // A row with no source file is one the compiler synthesised rather than
        // one this crate wrote — the trait a `core::ops` path names before the
        // module declares it — so it is the preludes' rows, not the crate's.
        let of_prelude = |file: busty_span::FileId| file == busty_span::FileId::DUMMY || preludes.contains(&file);
        let defs = s.store.defs.iter().filter(|row| !of_prelude(row.file)).count() as u32;
        let hir = s.store.hir.iter().filter(|row| !of_prelude(row.span.file)).count() as u32;
        let bodies = s.store.bodies.iter().filter(|body| !owner_of(body.owner).is_some_and(of_prelude)).count() as u32;
        (defs, bodies, hir)
    }

    /// The preludes are read only when the crate can reach them. An empty crate
    /// names nothing in them, and parsing 84 kB of prelude to compile nothing is
    /// the whole of that crate's floor: about 4 MB of `syn` tree the program keeps
    /// none of.
    #[test]
    fn an_empty_crate_reads_no_prelude() {
        let path = write_crate("");
        let inv = inv_for(&path, "--crate-type lib --emit=metadata,link");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success);
        assert!(s.preludes().is_empty(), "an empty crate parsed a prelude");
    }

    /// And a crate that names a prelude item still gets both, because the
    /// decision reads the names the preludes declare.
    #[test]
    fn a_crate_that_names_the_prelude_reads_it() {
        let path = write_crate("fn main() {\n    let x: Option<u64> = None;\n    let _ = x;\n}\n");
        let inv = inv_for(&path, "");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success);
        assert_eq!(s.preludes().len(), 2, "a crate naming `Option` read no prelude");
    }

    /// The order is the deliverable: an empty crate runs every phase in the
    /// documented sequence and produces a (zero-object) link.
    #[test]
    fn an_empty_crate_runs_the_documented_order() {
        let path = write_crate("");
        let inv = inv_for(&path, "--crate-type lib --emit=metadata,link");
        let mut s = session_with(&inv);
        let status = compile(&inv, &mut s);
        assert_eq!(status, Status::Success);
        assert_eq!(s.trace, PHASE_ORDER.to_vec(), "the phases ran in the documented order");
    }

    /// An empty *binary* is not a success on either path: there is no main to
    /// link, and `cargo check` asks for metadata rather than a link.
    #[test]
    fn an_empty_binary_is_refused_on_both_artifact_paths() {
        for extra in ["--crate-type bin --emit=link", "--crate-type bin --emit=metadata"] {
            let path = write_crate("");
            let inv = inv_for(&path, extra);
            let mut s = session_with(&inv);
            assert_eq!(compile(&inv, &mut s), Status::Failure, "{extra}");
            assert!(first_error(&s).message.contains("main"), "{extra}");
            assert_eq!(first_error(&s).code, Some(Code::MAIN_NOT_FOUND), "{extra}");
        }
    }

    /// `--emit=metadata` writes the file cargo will look for, which is the
    /// `.rmeta`, not the first name `--print file-names` lists.
    #[test]
    fn metadata_is_written_under_its_own_name() {
        let dir = std::env::temp_dir().join(format!("bustc-meta-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = write_crate("");
        let inv = parse_args(vec![
            "--crate-name".into(),
            "w".into(),
            "--crate-type".into(),
            "lib".into(),
            "--emit=metadata".into(),
            "--out-dir".into(),
            dir.to_string_lossy().into_owned().into(),
            path.as_os_str().to_owned(),
        ])
        .unwrap();
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success);
        assert!(dir.join("libw.rmeta").exists(), "expected libw.rmeta in {}", dir.display());
    }

    /// A binary's metadata is `lib<crate>.rmeta`, which is what rustc writes and
    /// what `--print=file-names` does not list for a bin: deriving the name from
    /// that list put the metadata on the binary's own path.
    #[test]
    fn a_binarys_metadata_is_named_like_a_librarys() {
        let path = write_crate("fn main() { println!(\"x\"); }\n");
        let inv = inv_for(&path, "--emit=metadata");
        let out = path.parent().unwrap().join("out");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());
        assert!(out.join("libhello.rmeta").exists(), "expected libhello.rmeta in {}", out.display());
        assert!(!out.join("hello").exists(), "and nothing under the binary's own name");
    }

    /// `-> ()` is the unit type, as rustc has it: a `main` that writes it is the
    /// same program as one that does not.
    #[test]
    fn a_unit_return_type_is_no_return_type() {
        let path = write_crate("fn main() -> () { println!(\"hello\"); }\n");
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());
        assert_eq!(s.items_checked, 1);
    }

    /// `--emit=metadata` is the mode `cargo check` uses, and a closure's body is a
    /// body of its own: an error inside one must surface there as well as in a
    /// linked build, or the closure layer is a hole in every `cargo check`.
    #[test]
    fn a_closure_bodys_error_surfaces_in_check_mode() {
        let path = write_crate(
            "fn takes(x: i64) {}\n\nfn main() {\n    let f = || {\n        takes(true);\n    };\n    f();\n}\n",
        );
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Failure, "{:?}", s.diags.items());
        assert_eq!(first_error(&s).code, Some(Code::TYPE_MISMATCH));
    }

    /// A variadic parameter list is a fact the def row's signature byte has no
    /// room for, and it changes what a call means: dropped, `fn main(...)` built
    /// and printed. It is refused by name instead.
    #[test]
    fn a_variadic_function_is_refused_by_name() {
        let path = write_crate("fn main(...) { println!(\"x\"); }");
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Failure);
        let first = first_error(&s);
        assert_eq!(first.code, Some(Code::UNSUPPORTED));
        assert!(first.message.contains("`...`"), "{}", first.message);
    }

    /// An item-level macro this build has no definition for is refused naming the
    /// macro, not "a macro".
    #[test]
    fn an_item_level_macro_is_refused_by_its_name() {
        let path = write_crate("foo!();\nfn main() { println!(\"x\"); }");
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Failure);
        let first = first_error(&s);
        assert_eq!(first.code, Some(Code::UNSUPPORTED));
        assert!(first.message.contains("`foo!`"), "{}", first.message);
    }

    /// A `macro_rules!` definition is registered, not refused, and a call to it in
    /// a body is expanded before the body is checked — so this program compiles and
    /// the sum is built by the expander rather than by the checker.
    #[test]
    fn a_macro_rules_definition_expands_into_the_items_and_bodies_that_call_it() {
        let path = write_crate(
            "macro_rules! sum { () => { 0 }; ($head:expr) => { $head }; ($head:expr, $($tail:expr),+) => { $head + sum!($($tail),+) }; }\nfn main() { println!(\"{}\", sum!(1, 2, 3)); }\n",
        );
        let inv = inv_for(&path, "--emit=link");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());
        assert_eq!(s.objects, 1, "one item, one object");
    }

    /// A call no arm accepts is a macro failure with its own code, naming the
    /// macro: not the "not implemented" refusal, because the macro *is*
    /// implemented and the program is what is wrong.
    #[test]
    fn an_invocation_no_arm_accepts_names_the_macro_and_its_matchers() {
        let path = write_crate("macro_rules! m { () => { 1 } }\nfn main() { println!(\"{}\", m!(2)); }\n");
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Failure);
        let first = first_error(&s);
        assert_eq!(first.code, Some(Code::MACRO_FAILED));
        assert!(first.message.contains("`m!`") && first.message.contains("no rule matching"), "{}", first.message);
    }

    /// An object's directory is this build's scratch, and it goes when the build
    /// does: an ordinary exit through `Drop`, a crash through the ICE hook, which
    /// is the only code that runs under `panic = "abort"`. The hook reads a
    /// process-global, so the assertion runs in a child process of the test binary
    /// where no sibling test's compile can be holding or creating a directory at
    /// the same moment — this file's own tests compile crates concurrently.
    #[test]
    fn the_object_scratch_goes_when_the_build_does_or_when_the_hook_takes_it() {
        if std::env::var_os("BUSTY_SCRATCH_PROBE").is_none() {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "pipeline::tests::the_object_scratch_goes_when_the_build_does_or_when_the_hook_takes_it",
                    "--nocapture",
                ])
                .env("BUSTY_SCRATCH_PROBE", "1")
                .status()
                .expect("the test binary runs as a child");
            assert!(status.success(), "the hook's answer about a live scratch: {status:?}");
            return;
        }
        // The hook's path: the registry names the directory the build is writing
        // into, and taking it back removes it.
        let held = ObjectScratch::create().expect("a scratch directory");
        let root = held.root.clone();
        assert!(root.is_dir(), "the scratch is created before the first object is written");
        discard_object_scratch();
        assert!(!root.exists(), "the hook's exit leaves no scratch behind");
        drop(held);
        assert!(!root.exists(), "and the drop that follows is a second, harmless answer");

        // The ordinary path: a build that ends takes its objects with it, and
        // clears the registry, so nothing later takes another build's directory.
        let held = ObjectScratch::create().expect("a second scratch directory");
        let root = held.root.clone();
        drop(held);
        assert!(!root.exists(), "a build that ended takes its objects with it");
        assert!(
            LIVE_SCRATCH.lock().map(|live| live.as_deref() != Some(root.as_path())).unwrap_or(true),
            "a finished build left the registry naming its removed directory"
        );
    }

    /// The slice's own program: one body, one object, every phase, in order.
    #[test]
    fn the_hello_slice_runs_every_phase_and_emits_one_object() {
        let path = write_crate("fn main() { println!(\"hello\"); }\n");
        let inv = inv_for(&path, "--emit=link");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());
        assert_eq!(s.trace, PHASE_ORDER.to_vec());
        assert_eq!(s.items_checked, 1);
        assert_eq!(s.objects, 1, "one item, one object");
        assert_eq!(crate_rows(&s), (1, 1, 2), "a def, a body and its item row + statement");
        // The crate's own body is `main`'s: the spliced preludes put rows in the
        // store ahead of it, so the body's index is not the thing to assert.
        let mains: Vec<DefId> = (0..s.store.counts().bodies)
            .filter_map(|body| s.store.bodies.get(body as usize).map(|row| row.owner))
            .filter(|owner| s.store.def_name(*owner) == Some("main"))
            .collect();
        assert_eq!(mains.len(), 1, "the crate's own body is in the store once");
        // The object is named for the crate's artifact stem, not for `main`: two
        // bins in one `--out-dir` share the symbol and must not share the file. Its
        // number is the item's def, which is the prelude's declarations plus this
        // crate's own, so the name is read rather than guessed. The objects are
        // this build's scratch — no longer filed in the out-dir — so the paths the
        // build recorded are what there is to read.
        let objects: Vec<String> = s
            .written
            .iter()
            .map(|path| {
                let shard = path.parent().and_then(|dir| dir.file_name()).and_then(|name| name.to_str()).unwrap_or("");
                let file = path.file_name().and_then(|name| name.to_str()).unwrap_or("");
                format!("{shard}/{file}")
            })
            .collect();
        assert_eq!(objects.len(), 1, "one item, one object: {objects:?}");
        assert!(objects[0].starts_with("hello.obj"), "sharded by def under its crate's stem: {objects:?}");
        assert!(objects[0].ends_with(".o"), "named for its crate: {objects:?}");
    }

    /// A crate's modules are files, and one compilation reads them: `mod shapes;`
    /// is `shapes.rs` beside the root, its `use` binds a name the root then calls,
    /// and registration pairs every file's items with the defs lowering wrote.
    #[test]
    fn a_module_file_is_one_compilation() {
        let dir = std::env::temp_dir().join(format!("bustc-modules-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("main.rs"),
            "mod shapes;\nuse crate::shapes::area;\nfn main() { println!(\"{}\", area(3, 4)); }\n",
        )
        .unwrap();
        std::fs::write(dir.join("shapes.rs"), "pub fn area(w: i32, h: i32) -> i32 { w * h }\n").unwrap();
        let inv = inv_for(&dir.join("main.rs"), "--emit=link");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());
        // The two files' items are one crate: the module's def, its function's,
        // `main`'s and the `use` item's — one def per item — with one body per
        // function.
        let (defs, bodies, _) = crate_rows(&s);
        assert_eq!((defs, bodies), (4, 2), "a def per item, a body per function");
        assert_eq!(s.objects, 2, "one object per function, both linked");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A `mod name;` with no file is rustc's `E0583`, not a silently missing
    /// module: a build system reads the code, and an absent module is not an
    /// unsupported one.
    #[test]
    fn a_module_with_no_file_is_refused_with_rustcs_code() {
        let path = write_crate("mod missing;\nfn main() { println!(\"x\"); }\n");
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Failure);
        assert_eq!(first_error(&s).code, Some(Code::FILE_NOT_FOUND_FOR_MODULE));
    }

    /// A private function in another module is `E0603` — the path resolves and the
    /// visibility is what stops it — while the same function read from inside its
    /// own module compiles.
    #[test]
    fn a_private_item_is_refused_from_outside_its_module() {
        let dir = std::env::temp_dir().join(format!("bustc-private-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("shapes.rs"), "fn hidden() -> i32 { 1 }\npub fn shown() -> i32 { hidden() }\n").unwrap();
        std::fs::write(dir.join("main.rs"), "mod shapes;\nfn main() { println!(\"{}\", shapes::hidden()); }\n").unwrap();
        let inv = inv_for(&dir.join("main.rs"), "--emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Failure);
        assert_eq!(first_error(&s).code, Some(Code::PRIVATE_ITEM));
        std::fs::write(dir.join("main.rs"), "mod shapes;\nfn main() { println!(\"{}\", shapes::shown()); }\n").unwrap();
        let inv = inv_for(&dir.join("main.rs"), "--emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A variadic parameter is refused by name. The gate used to read the item
    /// list *after* it had been moved out, so it saw nothing and `fn f(...)` built
    /// the variadic signature rustc rejects; this test is why that cannot return.
    #[test]
    fn a_variadic_parameter_is_refused_by_name() {
        for source in [
            "fn f(...) {}\nfn main() { println!(\"x\"); }",
            "fn main(...) { println!(\"x\"); }",
        ] {
            let path = write_crate(source);
            let inv = inv_for(&path, "--emit=metadata");
            let mut s = session_with(&inv);
            assert_eq!(compile(&inv, &mut s), Status::Failure, "{source}");
            let first = first_error(&s);
            assert_eq!(first.code, Some(Code::UNSUPPORTED), "{source}");
            assert!(first.message.contains("variadic"), "{source}: {}", first.message);
        }
    }

    /// A construct the slice does not support stops at type checking with a coded
    /// refusal — never with a silently emitted object, and never with a panic.
    #[test]
    fn an_unsupported_construct_stops_at_typeck_with_a_coded_refusal() {
        for (body, named) in [
            // `match`, structs, methods, plain closures, struct patterns, the
            // bitwise operators and a tuple element that is itself a pattern
            // (`let ((a, b), c) = t`, #995) are constructs this layer implements
            // now, so the refused cases move one step up: a `&` pattern over a
            // pointee that owns something — a pattern shape, refused where it is
            // checked. The witness here was `x @ (a, b)` until TBE-451 implemented
            // `@` with a sub-pattern, and a closure that captures a capture until
            // a capture's origin became a place in the creating body.
            (
                "fn main() { let t = (String::from(\"a\"),); match &t { &(s, ) => println!(\"{}\", s) } }",
                "a reference pattern whose pointee",
            ),
        ] {
            let path = write_crate(body);
            let inv = inv_for(&path, "--emit=metadata");
            let mut s = session_with(&inv);
            let status = compile(&inv, &mut s);
            assert_eq!(status, Status::Failure, "{body}");
            assert_eq!(s.items_checked, 1, "{body}: the body reached the item pass");
            assert_eq!(s.objects, 0, "{body}: nothing was emitted for it");
            assert!(!s.trace.contains(&Phase::Link), "{body}: no link after a failed check");
            let first = first_error(&s);
            assert_eq!(first.code, Some(Code::UNSUPPORTED), "{body}");
            assert!(first.message.contains(named), "{body}: {}", first.message);
            assert_eq!(crate_rows(&s).1, 1, "{body}: the function is the crate's one body");
        }
    }

    /// A `println!` whose literal carries a NUL is refused in expansion: `printf`
    /// stops at the NUL, so the object would hold the bytes and the program would
    /// still print the wrong line. The refusal now happens where the body's
    /// expansion happens — in the item pass, when the body is re-read — so the
    /// body *reaches* the pass and is refused there, before any check of it:
    /// `items_checked` counts it, and nothing is emitted for it.
    #[test]
    fn a_println_of_a_nul_literal_is_refused_in_expansion() {
        let path = write_crate("fn main() { println!(\"a\\0b\"); }\n");
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Failure);
        assert_eq!(s.items_checked, 1, "the body reached the item pass, where its expansion refused it");
        assert_eq!(s.objects, 0, "nothing was emitted for it");
        let first = first_error(&s);
        assert_eq!(first.code, Some(Code::UNSUPPORTED));
        assert!(first.message.contains("NUL byte"), "{}", first.message);
    }

    /// A bad argument is a diagnostic the driver can render, not a bare string:
    /// cargo classifies on `code.code`, so a refusal with no code is one a build
    /// system cannot read. `rustc_contract.rs` checks the emitted line and its JSON.
    #[test]
    fn a_bad_argument_parses_into_a_coded_diagnostic() {
        let err = parse_args(vec![OsString::from("-Zunpretty=hir")]).expect_err("-Z is refused");
        let first = err.diags.items().iter().find(|d| d.level == busty_diag::Level::Error).unwrap();
        assert_eq!(first.code, Some(Code::UNSUPPORTED));
        assert!(first.message.contains("-Z"));
    }

    /// A refusal about an item a macro produced names the macro and its crate. The
    /// item's span is the invocation's, so the origin is the only record of who
    /// wrote it — and a program whose refusal says "an item of a kind this front
    /// end does not name" and nothing else sends its reader looking for a shape in
    /// a file that has none. A `union` was the example this was written on; it is a
    /// surface this build now compiles, so the example is the one kind left that no
    /// reader can act on without the origin.
    #[test]
    fn a_derive_that_writes_a_module_stamps_the_items_inside_it() {
        let at = Span::new(busty_span::FileId(0), 0, 1);
        let leaf = ItemTree {
            attrs: Default::default(),
            dir: None,
            span: at,
            kind: busty_syntax::ItemKind::Fn,
            tokens: Default::default(),
            data: ItemData::Other,
            origin: Some(Box::new("`#[derive(Helpers)]`".to_owned())),
            scope: None,
        };
        let mut written = ItemTree {
            attrs: Default::default(),
            dir: None,
            span: at,
            kind: busty_syntax::ItemKind::Mod,
            tokens: Default::default(),
            data: ItemData::Mod(busty_syntax::ModTree { name: "inner".to_owned(), name_span: at, items: Some(vec![leaf]), file: None, visibility: busty_syntax::Vis::Private, attrs: Default::default() }),
            origin: Some(Box::new("`#[derive(Helpers)]`".to_owned())),
            scope: None,
        };
        let outer = busty_syntax::MacroScope { modules: std::sync::Arc::new(vec!["outer".to_owned()]), seq: 7 };
        stamp_scope(&mut written, &outer);
        assert_eq!(written.scope, Some(outer.clone()));
        let ItemData::Mod(tree) = &written.data else { panic!("a module") };
        let inner = tree.items.as_ref().expect("items").first().expect("a fn").scope.clone().expect("a stamp");
        assert_eq!(
            inner,
            busty_syntax::MacroScope {
                modules: std::sync::Arc::new(vec!["outer".to_owned(), "inner".to_owned()]),
                seq: 7
            }
        );
    }

    #[test]
    fn a_refused_item_names_the_macro_that_produced_it() {
        let at = Span::new(busty_span::FileId(0), 0, 1);
        let produced = ItemTree {
            attrs: Default::default(),
            dir: None,
            span: at,
            kind: busty_syntax::ItemKind::Opaque,
            tokens: Default::default(),
            data: ItemData::Other,
            origin: Some(Box::new("`#[derive(Unsupported)]` from crate `mymac`".to_owned())),
            scope: None,
        };
        let (span, message) = refuse_item(&produced).expect("an item of no named kind is refused");
        assert_eq!(span, at);
        assert!(message.contains("`#[derive(Unsupported)]` from crate `mymac`"), "{message}");
        assert!(message.contains("an item of a kind this front end does not name"), "{message}");

        let written = ItemTree { origin: None, ..produced };
        let (_, message) = refuse_item(&written).expect("an item of no named kind is refused");
        assert!(!message.contains("produced"), "{message}");
        assert!(message.contains("an item of a kind this front end does not name"), "{message}");
    }

    /// An `extern "C"` block declares another object's symbols, and the forms of
    /// that declaration this build cannot pass across the C ABI are refused by
    /// name where the declaration is written — never lowered into a call that
    /// would read the wrong registers. `extern "C"` itself is compiled; see the
    /// `ffi/external_c_call` conformance case for the direction that runs.
    #[test]
    fn a_c_abi_form_this_build_cannot_pass_is_refused_by_name() {
        for (source, named) in [
            ("extern \"system\" { fn abs(i: i32) -> i32; }\nfn main() { let _ = unsafe { abs(-1) }; }", "`extern \"system\"` block"),
            ("struct Pair { a: i32, b: i32 }\nextern \"C\" { fn take(p: Pair) -> i32; }\nfn main() { let _ = unsafe { take(Pair { a: 1, b: 2 }) }; }", "parameter 1"),
            ("extern \"C\" { static ERRNO: i32; }\nfn main() { }", "declaration that is not a function"),
        ] {
            let path = write_crate(source);
            let inv = inv_for(&path, "--emit=metadata");
            let mut s = session_with(&inv);
            assert_eq!(compile(&inv, &mut s), Status::Failure, "{source}");
            let first = first_error(&s);
            assert_eq!(first.code, Some(Code::UNSUPPORTED), "{source}: {}", first.message);
            assert!(first.message.contains(named), "{source}: {}", first.message);
        }
    }

    /// A signature qualifier is carried from the source and refused by name.
    /// Dropping one would be the silent-acceptance class: `unsafe`/`extern`/
    /// `async` decide what calling the function means, so a build that ignored them
    /// would compile a program rustc rejects and say nothing. (`const` is no longer
    /// in that list — a `const fn` body is compiled like any other function's, so
    /// the qualifier decides where the body may be *evaluated* rather than whether
    /// it is checked at all; see [`a_const_fn_body_is_compiled`].) (`#[cfg]`, an
    /// attribute, is a decision of its own: see
    /// [`a_cfg_is_evaluated_from_the_target_and_the_invocation`].)
    #[test]
    fn an_attribute_or_a_qualifier_is_refused_by_name() {
        for (source, named) in [
            // `unsafe fn` is no longer in this list: a body under it is checked
            // with the unsafe operations it admits, so the qualifier decides
            // what the body may do rather than whether it is refused.
            ("extern \"C\" fn main() { println!(\"x\"); }", "an `extern` function"),
            ("async fn main() { println!(\"x\"); }", "an `async fn`"),
            ("#![no_main]\nfn main() { println!(\"x\"); }", "crate-level `#![no_main]`"),
            // A `#[cfg]` on a statement is a decision of its own and no longer
            // lands here: see [`a_cfg_on_a_kept_statement_is_dropped_with_the_attribute`].
            // A lint level on one is inert and lands in
            // [`a_lint_level_on_a_statement_is_dropped_and_an_effectful_one_refuses`].
            // An attribute that can change what runs is still refused by name, and
            // the name is the attribute's own.
            ("fn main() { #[repr(C)] let y = 1; println!(\"{}\", y); }", "the attribute `repr(C)` on a statement"),
            ("fn main() { #[inline] let y = 1; println!(\"{}\", y); }", "the attribute `inline` on a statement"),
            // An attribute nobody classified refuses too: accepting the lint levels
            // is not a licence for a name this build has never read.
            ("fn main() { #[mystery] let y = 1; println!(\"{}\", y); }", "the attribute `mystery` on a statement"),
        ] {
            let path = write_crate(source);
            let inv = inv_for(&path, "--emit=metadata");
            let mut s = session_with(&inv);
            assert_eq!(compile(&inv, &mut s), Status::Failure, "{source}");
            let first = first_error(&s);
            assert_eq!(first.code, Some(Code::UNSUPPORTED), "{source}");
            assert!(first.message.contains(named), "{source}: {}", first.message);
        }
    }

    /// A `#[cfg]` on a statement decides whether the statement is written at all,
    /// and the statement that survives carries no attribute it still has to answer
    /// for — rustc drops the `#[cfg]` once the predicate is settled. `proc-macro2`
    /// writes `#[cfg(not(span_locations))] let _ = cursor;` on every target, so a
    /// kept statement refused for carrying its own attribute refused the crate.
    /// The dropped half names a binding that does not exist: a build that kept it
    /// fails on the name rather than passing quietly.
    #[test]
    fn a_cfg_on_a_kept_statement_is_dropped_with_the_attribute() {
        let source = concat!(
            "fn main() {\n",
            "    #[cfg(feature = \"span_locations\")]\n",
            "    let lo = missing_on_this_host;\n",
            "    #[cfg(not(feature = \"span_locations\"))]\n",
            "    let lo = 9u32;\n",
            "    #[cfg(not(feature = \"span_locations\"))]\n",
            "    println!(\"{} kept\", lo);\n",
            "}\n",
        );
        let path = write_crate(source);
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());
    }

    /// A lint level on a statement is inert: `allow`, `warn`, `deny`, `forbid` and
    /// `expect` say how loudly a diagnostic is reported and nothing about what the
    /// statement does, so rustc builds a program with any of them written on a `let`
    /// and prints what it would print without the attribute. The table that decides
    /// this is `busty_syntax::lint_level_attr`, which both front ends ask, so the
    /// two trees cannot disagree about which names a statement may drop.
    ///
    /// The other direction is what stops that table becoming a licence for every
    /// attribute: a name it does not carry still refuses by name, whether it is
    /// effectful (`repr`, `inline`, `track_caller` — rustc refuses all three on a
    /// statement) or unknown (`mystery` — rustc refuses that one too, with `cannot
    /// find attribute`). Dropping one of those would compile a program rustc
    /// rejects, which is the silent-acceptance class; the refusal is this build
    /// declining a surface, by the attribute's own name.
    #[test]
    fn a_lint_level_on_a_statement_is_dropped_and_an_effectful_one_refuses() {
        let accepted = concat!(
            "fn main() {\n",
            "    #[allow(unused_mut)]\n",
            "    let mut p = 1u32;\n",
            "    #[warn(unused)]\n",
            "    let w = 2u32;\n",
            "    #[deny(unused)]\n",
            "    let d = 3u32;\n",
            "    #[forbid(unused)]\n",
            "    let f = 4u32;\n",
            "    #[expect(unused)]\n",
            "    let e = 5u32;\n",
            "    #[cfg_attr(all(), allow(unused_variables))]\n",
            "    let g = 6u32;\n",
            "    println!(\"{} {} {} {} {} {}\", p, w, d, f, e, g);\n",
            "}\n",
        );
        let path = write_crate(accepted);
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());
        for (source, named) in [
            ("fn main() { #[repr(C)] let y = 1; println!(\"{}\", y); }", "`repr(C)`"),
            ("fn main() { #[inline] let y = 1; println!(\"{}\", y); }", "`inline`"),
            ("fn main() { #[track_caller] let y = 1; println!(\"{}\", y); }", "`track_caller`"),
            ("fn main() { #[mystery] let y = 1; println!(\"{}\", y); }", "`mystery`"),
        ] {
            let path = write_crate(source);
            let inv = inv_for(&path, "--emit=metadata");
            let mut s = session_with(&inv);
            assert_eq!(compile(&inv, &mut s), Status::Failure, "{source}");
            let first = first_error(&s);
            assert_eq!(first.code, Some(Code::UNSUPPORTED), "{source}");
            assert!(first.message.contains(named), "{source}: {}", first.message);
        }
    }

    /// `cfg_attr` is a meta-attribute: its job is to write another attribute or
    /// nothing, so it has to be resolved before a statement decides anything, and
    /// whatever it wrote is what the statement answers for. `all()` holds on every
    /// target, so each of these really writes the attribute named — and this build
    /// has no rule for a `repr` on a `let` or a macro statement, so the refusal
    /// names what the predicate produced rather than the `cfg_attr` that produced
    /// it. A `cfg_attr` written inside a `cfg_attr` resolves the same way, and a
    /// list of two names the first that a statement has no rule for: the `allow`
    /// beside `inline` is a lint level and drops (see
    /// [`a_lint_level_on_a_statement_is_dropped_and_an_effectful_one_refuses`]), so
    /// the refusal that names `inline` is the one that survived that judgement.
    #[test]
    fn a_cfg_attr_on_a_statement_names_the_attribute_it_produced() {
        for (source, named) in [
            ("fn main() { #[cfg_attr(all(), repr(C))] let y = 1; println!(\"{}\", y); }", "`repr(C)`"),
            ("fn main() { #[cfg_attr(all(), cfg_attr(all(), repr(C)))] let y = 1; println!(\"{}\", y); }", "`repr(C)`"),
            ("fn main() { #[cfg_attr(all(), allow(unused), inline)] let y = 1; println!(\"{}\", y); }", "`inline`"),
        ] {
            let path = write_crate(source);
            let inv = inv_for(&path, "--emit=metadata");
            let mut s = session_with(&inv);
            assert_eq!(compile(&inv, &mut s), Status::Failure, "{source}");
            let first = first_error(&s);
            assert_eq!(first.code, Some(Code::UNSUPPORTED), "{source}");
            assert!(first.message.contains(named), "{source}: {}", first.message);
            assert!(!first.message.contains("cfg_attr"), "{source}: {}", first.message);
        }
    }

    /// The other predicate direction: `any()` is false on every target, so no
    /// attribute is produced and the position is written as it stands. `zmij`
    /// writes exactly this in the true-branch position —
    /// `#[cfg_attr(not(all(any(target_arch = "x86_64", target_arch = "aarch64"),
    /// not(miri))), allow(unused_mut))] let mut p = …`. A `cfg_attr` that writes a
    /// `#[cfg]` is judged by it too: a false inner predicate drops the statement,
    /// and the dropped half names a binding that does not exist, so a build that
    /// kept it fails on the name rather than passing quietly.
    #[test]
    fn a_cfg_attr_whose_predicate_does_not_hold_writes_nothing() {
        let source = concat!(
            "fn main() {\n",
            "    #[cfg_attr(any(), repr(C))]\n",
            "    let y = 1u32;\n",
            "    #[cfg_attr(any(), allow(unused), inline)]\n",
            "    let z = 2u32;\n",
            "    #[cfg_attr(all(), cfg(any()))]\n",
            "    let hidden = missing_on_this_host;\n",
            "    #[cfg_attr(all(), cfg(all()))]\n",
            "    let kept = 3u32;\n",
            "    #[cfg_attr(all(), cfg_attr(any(), repr(C)))]\n",
            "    println!(\"{} {} {}\", y, z, kept);\n",
            "}\n",
        );
        let path = write_crate(source);
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());
    }

    /// The same resolution on an item, where a `cfg_attr` that writes a `#[cfg]`
    /// decides whether the item exists — rustc expands the meta-attribute and
    /// judges what it wrote. Carrying the written `cfg` to the checker instead
    /// refuses an item whose predicate says it is not there.
    #[test]
    fn a_cfg_attr_on_an_item_is_judged_by_the_cfg_it_writes() {
        let source = concat!(
            "#[cfg_attr(all(), cfg(any()))]\n",
            "fn dead() { missing_on_this_host(); }\n",
            "#[cfg_attr(all(), cfg(all()))]\n",
            "fn kept() -> u32 { 4 }\n",
            "#[cfg_attr(all(), repr(transparent))]\n",
            "struct W(u32);\n",
            "fn main() { println!(\"{} {}\", kept(), core::mem::size_of::<W>()); }\n",
        );
        let path = write_crate(source);
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());
    }

    /// A `where` clause whose subject is a type of its own is judged rather than
    /// dropped, and judged against rustc's code: both of these programs built and
    /// printed here once while rustc rejects them with E0277. The subject is read
    /// as the type it names, and the clause is settled once registration has every
    /// impl — whether or not anything calls the item, which is why the unused
    /// `helper` is here.
    #[test]
    fn a_where_clause_on_a_concrete_type_is_judged() {
        for source in [
            "fn main() where Vec<u8>: Copy { println!(\"x\"); }",
            "fn helper() where Vec<u8>: Copy { }\nfn main() { println!(\"x\"); }",
        ] {
            let path = write_crate(source);
            let inv = inv_for(&path, "--emit=metadata");
            let mut s = session_with(&inv);
            assert_eq!(compile(&inv, &mut s), Status::Failure, "{source}");
            let first = first_error(&s);
            assert_eq!(first.code, Some(Code::TRAIT_NOT_IMPLEMENTED), "{source}: {:?}", s.diags.items());
            assert!(
                first.message.contains("the trait bound `Vec<u8>: Copy` is not satisfied"),
                "{source}: {}",
                first.message
            );
        }
    }

    /// A `const fn` is accepted and its body compiled, which is what makes a
    /// `const fn` call evaluable at a constant use without the qualifier deciding
    /// whether the body exists.
    ///
    /// The divergence this leaves is stated rather than hidden: rustc checks a
    /// `const fn` body for const-callability even when nothing evaluates it, so
    /// `println!` inside one is `E0015` there and accepted here. `const
    /// fn main() { println!("x"); }` is that program in one line.
    #[test]
    fn a_const_fn_body_is_compiled() {
        let source = "const fn main() { println!(\"x\"); }";
        let path = write_crate(source);
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{source}");
    }

    /// A phase that kept errors stops the build, and the build says so.
    ///
    /// A failure that reads as a complete one is how a skipped check becomes a green
    /// number: `semver`'s `where` clause stops the pipeline at registration, so no
    /// item body is checked — and before this line the compiler printed two errors
    /// and nothing that said a body had never been read. The stop is `BUSTY001` and
    /// it comes last, so the finding stays the first error and a build system's
    /// `first_error_code` keeps naming the defect rather than the skip.
    #[test]
    fn a_build_that_stopped_at_a_phase_says_no_body_was_checked() {
        let source = "trait T { fn f(&self); }\nstruct S;\nimpl T for S {}\nfn main() {}\n";
        let path = write_crate(source);
        let inv = inv_for(&path, "--crate-type bin --emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Failure, "{source}");
        assert_eq!(first_error(&s).code, Some(Code::MISSING_TRAIT_ITEM), "the finding comes first");
        let stop = s
            .diags
            .items()
            .iter()
            .find(|d| d.level == busty_diag::Level::Warning && d.message.starts_with("the build stopped at"))
            .unwrap_or_else(|| panic!("no stop line for a phase that refused: {:?}", s.diags.items()));
        assert_eq!(stop.code, None, "the stop line carries no code: a refusal case carries exactly the code it met");
        assert!(stop.message.contains("stopped at `resolve`"), "{}", stop.message);
        assert!(stop.message.contains("not the crate's whole list"), "{}", stop.message);

        // A body the checker refused is the whole failure: every phase that had
        // something to say about this crate ran, so there is nothing to disclaim.
        let source = "fn main() { let x: i64 = \"s\"; let _ = x; }\n";
        let path = write_crate(source);
        let inv = inv_for(&path, "--crate-type bin --emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Failure, "{source}");
        assert!(
            s.diags.items().iter().all(|d| !d.message.starts_with("the build stopped at")),
            "a checked body adds no stop line: {:?}",
            s.diags.items()
        );
    }

    /// An item's attributes are judged by what each *decides*, not by whether it
    /// is there: `#[inline]` and `#[allow]` ask for nothing a single-crate build
    /// observes and are accepted and reported, `#[repr(C)]` describes the layout
    /// this backend already writes and is honoured, and an attribute nobody can
    /// honour is refused by name. Before this, every one of them was one refusal
    /// class, which stopped every crate from crates.io at its first `#[inline]`.
    #[test]
    fn an_item_attribute_is_judged_by_what_it_decides() {
        let accepted = concat!(
            "#[inline]\n",
            "#[allow(unused)]\n",
            "#[doc = \"a documented function\"]\n",
            "pub fn one() -> u8 { 1 }\n",
            "#[repr(C)]\n",
            "pub struct Pair { a: u8, b: u32 }\n",
            // An explicit alignment is honoured: `align_of` and `size_of` answer a
            // type's layout here, so the promise is carried onto the ADT (and
            // through it to every container of one) rather than dropped as a hint.
            "#[repr(C, align(8))]\n",
            "pub struct Aligned { a: u8, b: u32 }\n",
            // An integer repr on an enum asks for a narrower tag than the
            // machine-word tag this build writes: accepted and said out loud,
            // the width being the one named divergence (`size_of` answers the
            // word width) — anstyle's `#[repr(u8)] AnsiColor` is the case.
            "#[repr(u8)]\n",
            "pub enum Narrow { A, B }\n",
            "#[rustfmt::skip]\n",
            "pub fn two() -> u8 { two_one() }\n",
            "#[inline(always)]\n",
            "fn two_one() -> u8 { 1 }\n",
        );
        let path = write_crate(accepted);
        let inv = inv_for(&path, "--crate-type lib --emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());
        // `align(8)` is honoured in the layout this build writes — `align_of`,
        // `size_of` and every container of the type answer it — and the image
        // carries the alignment, so `Aligned` crosses like `Pair` and neither is
        // named. A dependent lays both out from what the image gave it, which is
        // the thing `repr` crossing exists for.
        for crossed in ["`Aligned`", "`Pair`"] {
            assert!(
                !s.diags.items().iter().any(|d| d.message.contains(crossed)),
                "{crossed} crosses the image: {:?}",
                s.diags.items()
            );
        }
        for named in ["#[inline]", "#[allow(unused)]", "#[rustfmt::skip]", "#[repr(u8)]"] {
            assert!(
                s.diags.items().iter().any(|d| d.level == busty_diag::Level::Warning && d.message.contains(named)),
                "{named} is accepted and said out loud: {:?}",
                s.diags.items()
            );
        }

        for (source, named) in [
            ("#[no_mangle]\npub fn f() -> u8 { 1 }\n", "#[no_mangle]"),
            ("#[repr(packed)]\npub struct P { a: u8, b: u32 }\n", "#[repr(packed)]"),
            // An item with no shape this build registers (`static`, `macro_rules!`)
            // still has its attributes judged, so an attribute that decides
            // something is named rather than lost in the item's own refusal.
            ("#[global_allocator]\nstatic A: usize = 0;\n", "#[global_allocator]"),
            ("#[frobnicate]\npub fn f() -> u8 { 1 }\n", "#[frobnicate]"),
        ] {
            let path = write_crate(source);
            let inv = inv_for(&path, "--crate-type lib --emit=metadata");
            let mut s = session_with(&inv);
            assert_eq!(compile(&inv, &mut s), Status::Failure, "{source}");
            let first = first_error(&s);
            assert_eq!(first.code, Some(Code::UNSUPPORTED), "{source}: {}", first.message);
            assert!(first.message.contains(named), "{source}: {}", first.message);
        }
    }

    /// `#[diagnostic::on_unimplemented(...)]` is the attribute serde_core writes on
    /// every trait it declares, and it is read here rather than refused: the text a
    /// failed bound prints decides nothing about the program, so it is accepted
    /// *and applied* — the failure site prints its message instead of the generic
    /// sentence — and said out loud, since an attribute that changes a diagnostic
    /// is a change a reader should be able to find in the output.
    ///
    /// What must NOT be accepted is an attribute this build cannot read: a member of
    /// the `diagnostic` namespace it has never heard of, a payload outside the
    /// grammar (`bogus = "…"`, a number, a second `message`, no option at all, a
    /// `{…}` naming no parameter of the trait), the attribute on an item that is not
    /// a trait, and the namespace's own name with nothing after it. rustc warns
    /// about each of those and compiles; this build refuses by name, which is the
    /// direction the correctness rule points.
    #[test]
    fn diagnostic_on_unimplemented_is_read_and_anything_else_in_the_namespace_is_refused() {
        let read = concat!(
            "#[diagnostic::on_unimplemented(\n",
            "    message = \"the trait bound `{Self}: Greet` is not satisfied\",\n",
            "    label = \"`{Self}` is not a greeter\",\n",
            "    note = \"a `{Self}` could derive it\",\n",
            "    note = \"a `{K}` is carried by it\",\n",
            ")]\n",
            "pub trait Greet<K> { fn greet(&self) -> u8; }\n",
            // The escaped braces and a raw string are the grammar's other spellings.
            "#[diagnostic::on_unimplemented(message = r#\"a {{literal}} `{Self}`\"#)]\n",
            "pub trait Plain { fn plain(&self) -> u8; }\n",
        );
        let path = write_crate(read);
        let inv = inv_for(&path, "--crate-type lib --emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());
        // One line per reason per crate, naming the first item that carried the
        // attribute: two traits here are 21 in serde_core, and a warning per
        // attribute would be 21 lines of stderr for code rustc compiles in silence.
        // Not zero — an accepted attribute is never dropped without a word.
        let accepted: Vec<&busty_diag::Diagnostic> = s
            .diags
            .items()
            .iter()
            .filter(|d| d.message.contains("diagnostic::on_unimplemented"))
            .collect();
        assert_eq!(accepted.len(), 1, "{:?}", s.diags.items());
        assert_eq!(accepted[0].level, busty_diag::Level::Warning, "{}", accepted[0].message);
        assert!(accepted[0].message.contains("`Greet`"), "the first carrier is named: {}", accepted[0].message);
        assert!(accepted[0].message.contains("is applied"), "{}", accepted[0].message);

        for (source, phrase) in [
            ("#[diagnostic::frobnicate]\npub trait T { }\n", "the `diagnostic` namespace"),
            ("#[diagnostic::on_unimplemented(bogus = \"x\")]\npub trait T { }\n", "not a list of `message`, `label` and `note`"),
            ("#[diagnostic::on_unimplemented(message = 3)]\npub trait T { }\n", "not a list of `message`, `label` and `note`"),
            ("#[diagnostic::on_unimplemented(message = \"a\", message = \"b\")]\npub trait T { }\n", "not a list of `message`, `label` and `note`"),
            ("#[diagnostic::on_unimplemented]\npub trait T { }\n", "not a list of `message`, `label` and `note`"),
            ("#[diagnostic::on_unimplemented(message = \"{Self} {Foo}\")]\npub trait T { }\n", "not `Self` or one of this trait's own parameters"),
            ("#[diagnostic::on_unimplemented(message = \"{Self:?}\")]\npub trait T { }\n", "not `Self` or one of this trait's own parameters"),
            ("#[diagnostic::on_unimplemented(message = \"a {Self\")]\npub trait T { }\n", "not `Self` or one of this trait's own parameters"),
            ("#[diagnostic::on_unimplemented(message = \"x\")]\npub struct S;\n", "an item that is not a trait declaration"),
            ("#[diagnostic]\npub trait T { }\n", "a namespace rather than an attribute"),
        ] {
            let path = write_crate(source);
            let inv = inv_for(&path, "--crate-type lib --emit=metadata");
            let mut s = session_with(&inv);
            assert_eq!(compile(&inv, &mut s), Status::Failure, "{source}");
            let first = first_error(&s);
            assert_eq!(first.code, Some(Code::UNSUPPORTED), "{source}: {}", first.message);
            assert!(first.message.contains(phrase), "{source}: {}", first.message);
            assert!(
                first.message.contains("diagnostic"),
                "the refusal names the attribute it refused: {}",
                first.message
            );
        }
    }

    /// The attribute's payload is what a *failed bound* prints, which is the half of
    /// `#[diagnostic::on_unimplemented(...)]` serde_core asks for: its traits are
    /// never implemented by a user's type by accident, and the message says what
    /// the trait wanted rather than the compiler's generic sentence.
    ///
    /// What is pinned here is the substitution, not the code: the program is
    /// `E0277` before and after (a trait bound is still a trait bound), and its
    /// `message`, `label` and each `note` are the declaration's own text with
    /// `{Self}` and a declared parameter filled. A payload whose placeholder names
    /// nothing the instantiation has falls back to the generic sentence rather than
    /// printing a brace.
    #[test]
    fn a_failed_bound_prints_the_traits_own_on_unimplemented_text() {
        let source = concat!(
            "#[diagnostic::on_unimplemented(\n",
            "    message = \"`{Self}` cannot carry a `{K}`\",\n",
            "    label = \"`{Self}` is not a carrier for `{K}`\",\n",
            "    note = \"a `{{literal}}` brace survives, and `{Self}` is filled\",\n",
            ")]\n",
            "pub trait Carrier<K> { fn carry(&self) -> u8; }\n",
            "pub struct Slot { pub n: u64 }\n",
            "fn put<K, C: Carrier<K>>(c: C) -> u8 { c.carry() }\n",
            "fn main() { println!(\"{}\", put::<u64, Slot>(Slot { n: 1 })); }\n",
        );
        let path = write_crate(source);
        let inv = inv_for(&path, "");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Failure, "{:?}", s.diags.items());
        let first = first_error(&s);
        assert_eq!(first.code, Some(Code::TRAIT_NOT_IMPLEMENTED), "{:?}", s.diags.items());
        assert_eq!(first.message, "`Slot` cannot carry a `u64`", "{:?}", s.diags.items());
        assert_eq!(first.labels.first().map(|label| label.message.as_str()), Some("`Slot` is not a carrier for `u64`"));
        assert_eq!(first.notes, vec!["a `{literal}` brace survives, and `Slot` is filled".to_owned()]);

        // A trait *without* the attribute prints this build's own sentence, and its
        // parameters are settled the way rustc settles them: `put::<u64, Slot>`
        // breaks `C: Carrier<K>` at `K = u64`, so the sentence names `Carrier<u64>`
        // and not the declaration's `Carrier<K>`.
        let plain = concat!(
            "pub trait Carrier<K> { fn carry(&self) -> u8; }\n",
            "pub struct Slot { pub n: u64 }\n",
            "fn put<K, C: Carrier<K>>(c: C) -> u8 { c.carry() }\n",
            "fn main() { println!(\"{}\", put::<u64, Slot>(Slot { n: 1 })); }\n",
        );
        let path = write_crate(plain);
        let inv = inv_for(&path, "");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Failure, "{:?}", s.diags.items());
        let first = first_error(&s);
        assert_eq!(first.code, Some(Code::TRAIT_NOT_IMPLEMENTED), "{:?}", s.diags.items());
        assert_eq!(first.message, "the trait bound `Slot: Carrier<u64>` is not satisfied", "{:?}", s.diags.items());

        // A trait with the attribute and a bound that holds prints nothing at all:
        // the payload is text, and text decides no program.
        let satisfied = concat!(
            "#[diagnostic::on_unimplemented(message = \"`{Self}` cannot carry a `{K}`\")]\n",
            "pub trait Carrier<K> { fn carry(&self) -> u8; }\n",
            "pub struct Slot { pub n: u64 }\n",
            "impl Carrier<u64> for Slot { fn carry(&self) -> u8 { 3 } }\n",
            "fn put<K, C: Carrier<K>>(c: C) -> u8 { c.carry() }\n",
            "fn main() { println!(\"{}\", put::<u64, Slot>(Slot { n: 1 })); }\n",
        );
        let path = write_crate(satisfied);
        let inv = inv_for(&path, "");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());
        assert!(
            s.diags.items().iter().all(|d| d.level == busty_diag::Level::Warning),
            "the payload is text and prints nothing when the bound holds: {:?}",
            s.diags.items()
        );
    }

    /// A `#[cfg]` decides whether an item exists, so it is *evaluated* here — from
    /// the target's own cfgs and every `--cfg` the invocation passes — rather than
    /// refused or ignored. Ignoring one is what would compile a different crate:
    /// `itoa` writes `#[cfg(feature = "no-panic")] use no_panic::no_panic;`, and a
    /// build that kept that import would look for a crate that is not there.
    #[test]
    fn a_cfg_is_evaluated_from_the_target_and_the_invocation() {
        // Each predicate the host holds keeps an item a *later item calls*, so a
        // host table that lost `unix` or `target_pointer_width` fails this test
        // rather than dropping an unreferenced function in silence.
        let gated = concat!(
            "#[cfg(feature = \"no-panic\")]\n",
            "use no_panic::no_panic;\n",
            "#[cfg(windows)]\n",
            "fn windows_only() -> u8 { 0 }\n",
            "#[cfg(unix)]\n",
            "fn unix_only() -> u8 { 7 }\n",
            "#[cfg(all(unix, target_pointer_width = \"64\"))]\n",
            "pub fn wide() -> u8 { unix_only() + 1 }\n",
            "#[cfg(target_feature = \"sse2\")]\n",
            "pub fn vectored() -> u8 { wide() }\n",
        );
        let path = write_crate(gated);
        let inv = inv_for(&path, "--crate-type lib --emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());

        // The same item with the predicate switched on: a feature the invocation
        // passes changes which items exist, and the import is resolved for real.
        let inv = inv_for(&path, "--crate-type lib --emit=metadata --cfg feature=\"no-panic\"");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Failure);
        assert!(first_error(&s).message.contains("no_panic"), "{:?}", s.diags.items());

        // A `derive` written inside a `#[cfg_attr]` is a derive, not a dropped
        // attribute: with the feature off there is none, and with it on the derive
        // is read and reported as the derive it is (here: one no linked crate
        // declares — `Debug` is the compiler's own, so the probe names a derive
        // only a proc-macro crate could declare).
        let derived = "#[cfg_attr(feature = \"dbg\", derive(Serialize))]\npub struct S { pub v: u8 }\n";
        let path = write_crate(derived);
        let inv = inv_for(&path, "--crate-type lib --emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());
        let inv = inv_for(&path, "--crate-type lib --emit=metadata --cfg feature=\"dbg\"");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Failure, "the derive is read when its predicate holds");
        assert!(first_error(&s).message.contains("Serialize"), "{:?}", s.diags.items());
    }

    /// The prelude's other macros: an `assert!` that passes, an `assert_eq!` that
    /// passes, `debug_assert*` and `matches!` are ordinary code, and the failing
    /// branch of an assert is a panic the MIR ends a block with rather than one the
    /// checker has to refuse.
    #[test]
    fn the_assert_family_and_matches_compile() {
        let source = concat!(
            "fn main() {\n",
            "    assert!(1 == 1);\n",
            "    assert!(1 == 1, \"one is one\");\n",
            "    assert_eq!(2 + 2, 4);\n",
            "    assert_ne!(2 + 2, 5);\n",
            "    debug_assert!(true);\n",
            "    debug_assert_eq!(3, 3);\n",
            "    debug_assert_ne!(3, 4);\n",
            "    println!(\"{}\", matches!(1, 1));\n",
            "}\n",
        );
        let path = write_crate(source);
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());
        assert_eq!(s.items_checked, 1);
    }

    /// The floor composes with the library the driver splices into the crate: the
    /// spliced `core::fmt` is the real formatting surface — its `Display` is a
    /// trait a program can name — and the floor adds only the modules it does not
    /// declare, so `core::mem` resolves and nothing the spliced module already
    /// provides is shadowed by an empty module of the same name.
    #[test]
    fn the_floor_composes_with_the_spliced_core_module() {
        let source = concat!(
            "use core::fmt;\n",
            "use core::fmt::Display;\n",
            "use core::mem;\n",
            "pub fn f() -> u8 { 1 }\n",
        );
        let path = write_crate(source);
        let inv = inv_for(&path, "--crate-type lib --emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());

        // A name inside a shipped module is not invented either, and a name the
        // module does not ship is a surface this build owes rather than a typo in
        // the crate: `core::hint` ships `unreachable_unchecked` and `black_box` and
        // not `spin_loop`, so the import is refused by its full path. The floor
        // covers the *spliced* modules too — this test used to expect `E0432` here,
        // which is what TBE-371 named as the defect. `black_box` was this test's
        // example until it was implemented; the example moved so the rule it pins
        // stays a refusal.
        let path = write_crate("use core::hint::spin_loop;\npub fn f() -> u8 { 1 }\n");
        let inv = inv_for(&path, "--crate-type lib --emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Failure);
        let first = first_error(&s);
        assert_eq!(first.code, Some(Code::UNSUPPORTED), "{}", first.message);
        assert!(first.message.contains("core::hint::spin_loop"), "{}", first.message);
    }

    /// A module the surface *declares* and this crate's splice left out is not a
    /// module this crate has, and it must not answer like one: the floor table holds
    /// a node for it either way, which is what makes the two states easy to confuse
    /// and what this test keeps apart.
    ///
    /// The states it pins, on the real prelude and the real demand rule: spliced
    /// (`HashMap` written, so `collections` came with the surface), declared and left
    /// out (the same module in a crate that never names it), never declared at all
    /// (`std::nosuchmod`, whose answer is the ordinary `E0433`), and a shipped name
    /// no fragment declares — which the floor answers as the surface this build owes,
    /// so a crate is told the truth about a typo. That row's example is **derived**,
    /// not written down: it was `std::net` until the net surface landed and
    /// `std::thread` until #764 gave it one, and a hardcoded name is stale the moment
    /// the next fragment lands. The candidate is the first shipped module the prelude
    /// has no text for.
    #[test]
    fn a_module_the_splice_left_out_does_not_resolve() {
        let inv = inv_for(&write_crate("fn main() {}\n"), "--emit=metadata");
        let mut s = session_with(&inv);
        let res = registered(&mut s, "fn main() {}\n");
        let left_out = path(&s.store, &res, &["std", "collections"]).expect_err("no `collections` text in this crate");
        assert_eq!(left_out.code, Code::UNSUPPORTED, "{}", left_out.message);
        assert_eq!(
            left_out.message,
            "`std::collections` is the module the `collections` fragment declares, and this crate's surface was spliced without that fragment",
        );
        // The node the answer is keyed on: present in the table, absent from the crate.
        let std_mod = res.child_module(&s.store, res.root(), "std").expect("the splice puts `std` at the crate root");
        assert!(res.is_unspliced(res.child_module(&s.store, std_mod, "collections").expect("the node exists")));
        // Never declared: a different answer, and not a `BUSTY002` either.
        let missing = path(&s.store, &res, &["std", "nosuchmod"]).expect_err("no such module anywhere");
        assert_eq!(missing.code, Code::RESOLVE_FAILED, "{}", missing.message);
        assert_eq!(missing.message, "could not find `nosuchmod` in `std`");
        // A shipped name no fragment declares is still walkable: naming it is how a
        // crate asks what this build has, and the answer is the surface it owes.
        let declared: Vec<String> = crate::prelude::omitted(&[]).into_iter().map(|(module, _)| module).collect();
        let owed_name = ["task", "prelude", "alloc", "ascii", "char", "hint", "marker", "ptr"]
            .into_iter()
            .find(|name| !declared.iter().any(|module| module == name))
            .expect("every candidate shipped module has a fragment, so this row has no example");
        let owed = path(&s.store, &res, &["std", owed_name])
            .unwrap_or_else(|miss| panic!("`std::{owed_name}` is a surface this build owes: {}", miss.message));
        assert_eq!(res.module_name(owed), format!("std::{owed_name}"));

        // The same module in a crate that names it: one module, spliced, and the
        // question above answers with it.
        let mut s = session_with(&inv);
        let res = registered(&mut s, "use std::collections::HashMap;\nfn main() {}\n");
        let spliced = path(&s.store, &res, &["std", "collections"]).expect("`HashMap` demanded `collections`");
        assert_eq!(res.module_name(spliced), "std::collections");
        assert!(!res.is_unspliced(spliced));
    }

    /// A crate registered against the prelude the splice computed from it, and
    /// nothing after registration: the crate's own text beside the surface, lowered
    /// so every item has a def, registered, and the modules the splice left out
    /// recorded against the resolver exactly as `compile` records them.
    fn registered(s: &mut Session, source: &str) -> busty_resolve::Resolution {
        let file = s.sources.add("probe.rs".to_owned(), source.to_owned()).expect("one source");
        let mut parsed = s.frontend.parse_file(file, source, &mut s.diags).expect("the crate parses");
        let demand = crate::prelude::close_text(crate::prelude::demand(&s.sources, &[file], CORE_PRELUDE(), &[]), true);
        let (_, demanded) =
            crate::prelude::splice(&mut s.sources, &*s.frontend, &mut s.diags, &mut parsed.items, demand, true, true, true)
                .expect("the prelude splices");
        lower(s, &mut parsed.items);
        let mut res = busty_resolve::register(
            &mut s.store,
            parsed,
            Default::default(),
            &Default::default(),
            &[],
            &[],
            false,
            &mut s.diags,
        );
        let omitted = crate::prelude::omitted(&demanded);
        res.mark_unspliced(&omitted.iter().map(|(module, fragment)| (module.as_str(), *fragment)).collect::<Vec<_>>());
        res
    }

    fn path(
        store: &busty_store::Store,
        res: &busty_resolve::Resolution,
        segments: &[&str],
    ) -> Result<busty_resolve::ModuleId, busty_resolve::PathError> {
        let segments: Vec<String> = segments.iter().map(|segment| (*segment).to_owned()).collect();
        res.module_path(store, res.root(), &segments, false, busty_span::Span::DUMMY)
    }

    /// `use core::…` and `use std::…` resolve against the modules this compiler
    /// ships, and an item inside one of them that has not been built yet is refused
    /// by its full path instead of the class refusal that stopped every crate that
    /// imported anything at all.
    #[test]
    fn the_scalar_rows_are_spliced_only_when_the_crate_names_one() {
        // The flag decides the text directly, and the closure is what decides the flag
        // when the crate's own words do not: `splice_floor` is the one pass, so asking
        // it is asking the text a crate would parse.
        let with = core_prelude(Floor { scalar_rows: true, ..Floor::default() });
        let without = core_prelude(Floor::default());
        assert!(with.contains("impl Default for u8"));
        assert!(!without.contains("impl Default for u8"));
        // And the same question asked of the built text, which is how the closure asks
        // it: a floor with no addressee does not reach a row. (`with` does not either —
        // the rows *declare* `default`, they do not call it — which is why the flag is
        // what carries the answer once the closure has decided it.)
        assert!(!crate::prelude::floor_text_reaches_scalar_rows(&without));
    }

    #[test]
    fn the_floor_demand_closes_over_the_text_it_splices() {
        // The closure reads the built text, not a list of blocks: whatever the splice
        // produced is what gets asked. The floor's own blocks no longer call a scalar
        // row — the two that did are gated — so the floor alone closes to `false`, and
        // the demand that matters arrives from a spliced `std` fragment, whose bodies
        // are scanned by the same predicate.
        assert!(!crate::prelude::floor_text_reaches_scalar_rows(&core_prelude(Floor::default())));
        assert!(
            crate::prelude::fragment_bodies_reach_scalar_rows(&["cell"]),
            "the `cell` fragment's bodies call `T::default()`"
        );
        assert!(!crate::prelude::fragment_bodies_reach_scalar_rows(&[]));
        // The predicate is about calls on a primitive or a type parameter, not
        // declarations and not trait methods on a named receiver. The one-line
        // spelling stays in the test: a line-prefix skip reads nothing here.
        assert!(crate::prelude::floor_text_reaches_scalar_rows("fn take(&self) -> T { self.replace(T::default()) }"));
        assert!(crate::prelude::floor_text_reaches_scalar_rows("let z = u8::default();"));
        assert!(!crate::prelude::floor_text_reaches_scalar_rows("fn clone(&self) -> MaybeUninit<T> { *self }"));
        assert!(!crate::prelude::floor_text_reaches_scalar_rows("let v = self.as_str().hash(state);"));
        assert!(!crate::prelude::floor_text_reaches_scalar_rows(
            "fn get(&self) -> T { self.value }\n/// `default` is named here, in prose only\n"
        ));
    }

    #[test]
    fn the_core_floor_resolves_a_module_and_refuses_an_item() {
        let path = write_crate(
            "use core::mem;\nuse core::mem::{size_of, size_of_val, align_of, swap, replace, take, forget, MaybeUninit};\nuse core::{ptr, hint};\nuse std::env;\npub fn f() -> u8 { 1 }\n",
        );
        let inv = inv_for(&path, "--crate-type lib --emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());

        // `core::mem` is a module with items now, and a name it does not ship is
        // the "this build still owes the crate" refusal, naming the item and the
        // module it is missing from — not the unresolved import that would claim
        // the crate mistyped a name rustc accepts (TBE-371).
        let path = write_crate("use core::mem::discriminant;\npub fn f() -> u8 { 1 }\n");
        let inv = inv_for(&path, "--crate-type lib --emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Failure);
        let first = first_error(&s);
        assert_eq!(first.code, Some(Code::UNSUPPORTED), "{}", first.message);
        assert!(first.message.contains("core::mem::discriminant"), "{}", first.message);
    }

    /// `cfg!(…)` is a `bool` literal, decided before the program runs — a build
    /// script that picks a code path from `cfg!(target_pointer_width = "64")` needs
    /// that path chosen here rather than at run time. It is decided from the *same*
    /// table `#[cfg]` is, so the two cannot disagree about one build, and a
    /// predicate this build cannot evaluate is refused rather than folded to
    /// `false`: a wrong `false` compiles the other arm of the program in silence.
    #[test]
    fn a_cfg_bang_is_folded_from_the_table_an_attribute_is_judged_by() {
        let source = concat!(
            "#[cfg(target_pointer_width = \"64\")]\n",
            "fn word() -> u8 { 64 }\n",
            "#[cfg(target_pointer_width = \"32\")]\n",
            "fn word() -> u8 { 32 }\n",
            "pub fn wide() -> u8 { word() }\n",
            "pub fn folded() -> bool { cfg!(all(unix, not(windows))) }\n",
            "pub fn unanswered() -> bool { cfg!(target_os) }\n",
        );
        let path = write_crate(source);
        let inv = inv_for(&path, "--crate-type lib --emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());

        // The same predicate as a feature the invocation sets: the item appears and
        // the expression follows it in the same build, which is the property a
        // build script depends on.
        let source = concat!(
            "pub fn gated() -> bool { cfg!(feature = \"fast\") }\n",
        );
        let path = write_crate(source);
        let inv = inv_for(&path, "--crate-type lib --emit=metadata --cfg feature=\"fast\"");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());

        // A predicate with no answer here is refused at the invocation that wrote
        // it, not folded.
        for (source, named) in [
            ("pub fn f() -> bool { cfg!(foo = 1) }\n", "cannot evaluate"),
            ("pub fn f() -> bool { cfg!(not(a, b)) }\n", "cannot evaluate"),
            ("pub fn f() -> bool { cfg!(version = \"1.60\") }\n", "version"),
        ] {
            let path = write_crate(source);
            let inv = inv_for(&path, "--crate-type lib --emit=metadata");
            let mut s = session_with(&inv);
            assert_eq!(compile(&inv, &mut s), Status::Failure, "{source}");
            let first = first_error(&s);
            assert_eq!(first.code, Some(Code::UNSUPPORTED), "{source}: {}", first.message);
            assert!(first.message.contains(named), "{source}: {}", first.message);
        }
    }

    /// Three rules that keep `core::mem` from answering something it cannot know:
    /// `size_of` and `align_of` are the backend's own numbers, a built-in
    /// constructor has no instantiation for written type arguments to settle, and
    /// `take`'s rule is the prelude's `take` — not a crate's function that happens
    /// to share its name.
    #[test]
    fn a_mem_surface_answers_from_the_backends_own_numbers() {
        let source = concat!(
            "use core::mem;\n",
            "enum Shape { Dot, Line(u64) }\n",
            "pub fn sizes() -> usize { mem::size_of::<Shape>() + mem::align_of::<u64>() }\n",
            // A crate's own `take<T>` is its own: the prelude's rule is keyed on the
            // prelude's definition, so this compiles as it does under rustc.
            "fn take<T>(slot: &mut T) -> u64 { 1 }\n",
            "pub fn mine() -> u64 { let mut v = 7u64; take(&mut v) }\n",
        );
        let path = write_crate(source);
        let inv = inv_for(&path, "--crate-type lib --emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());

        // A written type argument on a built-in constructor that has no expected
        // type to settle it is refused by name rather than dropped: rustc rejects
        // the same program. `Vec::new` carries its element in the written list.
        let path = write_crate("pub fn f() -> Option<u8> { Some::<u64>(3u8) }\n");
        let inv = inv_for(&path, "--crate-type lib --emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Failure);
        let first = first_error(&s);
        assert_eq!(first.code, Some(Code::UNSUPPORTED), "{}", first.message);
        assert!(first.message.contains("explicit type arguments"), "{}", first.message);
        let path = write_crate("pub fn f() -> u8 { Vec::new::<u64>().len() as u8 }\n");
        let inv = inv_for(&path, "--crate-type lib --emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());
    }

    /// `core::mem` is a surface a crate calls, and the two facts that make it
    /// trustworthy are that every name exists and that the one call whose answer
    /// this build cannot give exactly — `take`, which rustc fills with
    /// `T::default()` and this build fills with zeros — is refused by name for a
    /// pointee whose default is not zeros.
    #[test]
    fn core_mem_is_a_surface_and_take_writes_the_types_own_default() {
        let source = concat!(
            "use core::mem;\n",
            "use core::mem::MaybeUninit;\n",
            "struct Pair { small: u8, large: u64 }\n",
            "pub fn sizes() -> usize { mem::size_of::<u64>() + mem::size_of::<[u8; 24]>() + mem::size_of::<Pair>() }\n",
            "pub fn measured(v: &u64) -> usize { mem::size_of_val(v) }\n",
            "pub fn swapped(a: &mut u64, b: &mut u64) { mem::swap(a, b) }\n",
            "pub fn replaced(dest: &mut u64, v: u64) -> u64 { mem::replace(dest, v) }\n",
            "pub fn emptied(dest: &mut u64) -> u64 { mem::take(dest) }\n",
            "pub fn forgotten(b: Box<u64>) { mem::forget(b) }\n",
            "pub fn slot() -> MaybeUninit<[u8; 4]> { MaybeUninit::uninit() }\n",
        );
        let path = write_crate(source);
        let inv = inv_for(&path, "--crate-type lib --emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());

        // `core::mem::take` is rustc's `replace(dest, T::default())`: a type that
        // declares a `Default` is taken and refilled with it, and a type that
        // declares none is the missing bound rustc reports — `E0277`, at the call
        // that needs it. The refusal this test used to assert (`BUSTY002`, "fills
        // the destination with zeros") was a rule about the zero-fill intrinsic,
        // and the prelude writes `T::default()` now.
        let source = concat!(
            "use core::mem;\n",
            "struct Counter { n: u64 }\n",
            "impl Default for Counter { fn default() -> Counter { Counter { n: 3 } } }\n",
            "pub fn emptied(dest: &mut Counter) -> Counter { mem::take(dest) }\n",
        );
        let path = write_crate(source);
        let inv = inv_for(&path, "--crate-type lib --emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());

        let source = concat!(
            "use core::mem;\n",
            "struct Counter { n: u64 }\n",
            "pub fn emptied(dest: &mut Counter) -> Counter { mem::take(dest) }\n",
        );
        let path = write_crate(source);
        let inv = inv_for(&path, "--crate-type lib --emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Failure);
        let first = first_error(&s);
        assert_eq!(first.code, Some(Code::TRAIT_NOT_IMPLEMENTED), "{}", first.message);
        assert!(first.message.contains("Counter: Default"), "{}", first.message);
    }

    /// A published crate's root opens with its own header, and the attributes in
    /// it are not one thing: `#![no_std]` asks for the build this compiler already
    /// is, `#![allow(…)]` decides no more than a lint level, and `#![cfg(…)]`
    /// decides which items exist. So the header is judged one attribute at a time
    /// rather than refused as a class — which is what stopped every crate from
    /// crates.io at its thirty-third line before this test existed.
    #[test]
    fn a_crate_header_is_judged_attribute_by_attribute() {
        let accepted = concat!(
            "#![doc(html_root_url = \"https://docs.rs/x/1.0.0\")]\n",
            "#![no_std]\n",
            "#![allow(clippy::must_use_candidate, unused_comparisons)]\n",
            // semver's first line: with the feature off the predicate holds and the
            // header is `no_std`; with it on the attribute contributes nothing.
            "#![cfg_attr(not(feature = \"std\"), no_std)]\n",
            "\n",
            "pub fn one() -> u8 { 1 }\n",
        );
        let path = write_crate(accepted);
        let inv = inv_for(&path, "--crate-type lib --emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());
        assert!(
            s.diags
                .items()
                .iter()
                .any(|d| d.level == busty_diag::Level::Warning && d.message.contains("#![allow]")),
            "an ignored attribute is said out loud: {:?}",
            s.diags.items()
        );

        // A crate-level `#![cfg(…)]` that does not hold is not a refusal: rustc
        // compiles the crate as one with no items at all, so the item under it
        // does not exist and nothing is judged.
        let empty = write_crate("#![cfg(any())]\npub fn one() -> u8 { 1 }\n");
        let inv = inv_for(&empty, "--crate-type lib --emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());
        assert_eq!(s.items_checked, 0, "the item under a false crate-level `#![cfg]` does not exist");

        for (source, named) in [
            // `cfg_attr` is evaluated, not refused: its predicate decides which of
            // its attributes exist, so the one it contributes is judged by name.
            ("#![cfg_attr(not(feature = \"std\"), no_main)]\npub fn one() -> u8 { 1 }\n", "the crate-level `#![no_main]`"),
            // A header attribute nobody has classified is refused by name rather
            // than guessed at: silence about one this build dropped is the class of
            // bug the whole `attrs` field exists to prevent.
            ("#![not_a_real_attribute]\npub fn one() -> u8 { 1 }\n", "the crate-level `#![not_a_real_attribute]`"),
            // Crate-level plumbing that rustc rejects outright is not plumbing this
            // build may accept: `#![stable]` is E0734 and `#![automatically_derived]`
            // is "cannot be used on crates", so accepting either would accept a crate
            // rustc refuses.
            (
                "#![stable(feature = \"x\", since = \"1.0.0\")]\npub fn one() -> u8 { 1 }\n",
                "the crate-level `#![stable]`",
            ),
            (
                "#![automatically_derived]\npub fn one() -> u8 { 1 }\n",
                "the crate-level `#![automatically_derived]`",
            ),
        ] {
            let path = write_crate(source);
            let inv = inv_for(&path, "--emit=metadata");
            let mut s = session_with(&inv);
            assert_eq!(compile(&inv, &mut s), Status::Failure, "{source}");
            let first = first_error(&s);
            assert_eq!(first.code, Some(Code::UNSUPPORTED), "{source}");
            assert!(first.message.contains(named), "{source}: {}", first.message);
        }
    }

    /// `--emit=metadata` alone is `cargo check`: the item pass stops before codegen,
    /// so a check build needs no IR assembler and leaves no object behind.
    #[test]
    fn a_check_build_stops_before_codegen() {
        let path = write_crate("fn main() { println!(\"hello\"); }\n");
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());
        assert_eq!(s.items_checked, 1, "the body is still checked");
        assert_eq!(s.objects, 0, "and no object is emitted for a check");
        assert!(!s.trace.contains(&Phase::Link));
    }

    /// A `main` this build cannot emit a symbol for is rustc's own error, with
    /// rustc's code: a return type is E0580, a missing `main` is E0601.
    #[test]
    fn a_main_of_the_wrong_shape_carries_rustcs_code() {
        let path = write_crate("fn main() -> i32 { }\n");
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Failure);
        assert_eq!(first_error(&s).code, Some(Code::INVALID_MAIN_RETURN), "a `main` with a return type is rustc's E0277");

        let path = write_crate("fn helper() { }\n");
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Failure);
        assert_eq!(first_error(&s).code, Some(Code::MAIN_NOT_FOUND));
    }

    /// A unit struct is the one non-function item this build lowers: it is
    /// zero-sized, its def is the whole of it, and it is what a derive's input has
    /// to be for the derive path to be demonstrable at all.
    #[test]
    fn a_unit_struct_is_lowered_and_the_crate_compiles() {
        let path = write_crate("struct Marker;\nfn main() { println!(\"x\"); }\n");
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());
        let (defs, bodies, _) = crate_rows(&s);
        assert_eq!(defs, 2, "a def for the struct and one for main");
        assert_eq!(bodies, 1, "only the function has a body");
    }

    /// Every other struct shape is refused by name, so a promise about layout is
    /// never made by omission.
    #[test]
    fn a_struct_this_build_cannot_lay_out_is_refused_by_shape() {
        // Every shape this layer compiles now: a named, tuple and unit struct all
        // reach the item pass, and what is left for a refusal is a `struct` that
        // cannot be laid out at all.
        for source in [
            "struct A { x: u8 }\nfn main() { println!(\"x\"); }",
            "struct A(u8);\nfn main() { println!(\"x\"); }",
            "struct A {}\nfn main() { println!(\"x\"); }",
        ] {
            let path = write_crate(source);
            let inv = inv_for(&path, "--emit=metadata");
            let mut s = session_with(&inv);
            assert_eq!(compile(&inv, &mut s), Status::Success, "{source}: {:?}", s.diags.items());
        }
        // A generic struct is a shape this layer lays out now: its parameters are
        // substituted at each instantiation, and a declaration with no use has no
        // layout to check.
        let path = write_crate("struct A<T>(T);\nfn main() { println!(\"x\"); }");
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());
        // An attribute on a struct is judged like any other: a `repr` this build
        // cannot lay out is refused by name, and a `#[cfg]` that does not hold
        // means the struct is not there to lay out at all.
        let path = write_crate("#[repr(packed)]\nstruct A { a: u8, b: u32 }\nfn main() { println!(\"x\"); }");
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Failure, "#[repr(packed)]");
        let first = first_error(&s);
        assert_eq!(first.code, Some(Code::UNSUPPORTED), "{}", first.message);
        assert!(first.message.contains("#[repr(packed)]"), "{}", first.message);

        let path = write_crate("#[cfg(any())]\nstruct A { a: u8, b: u32 }\nfn main() { println!(\"x\"); }");
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());
    }

    /// Two unit structs with one name are rustc's E0428, not a silent acceptance:
    /// a name that resolves to two things is not a name.
    #[test]
    fn two_unit_structs_with_one_name_collide() {
        let path = write_crate("struct A;\nstruct A;\nfn main() { println!(\"x\"); }\n");
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Failure);
        assert_eq!(first_error(&s).code, Some(Code::DUPLICATE_DEFINITION));
    }

    /// A derive with nothing linked to expand it is a missing dependency, refused
    /// by name: dropping it would compile a program whose items never existed.
    #[test]
    fn a_derive_with_no_proc_macro_crate_is_refused_by_name() {
        let path = write_crate("#[derive(Greeting)]\nstruct Greeter;\nfn main() { println!(\"x\"); }\n");
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Failure);
        let first = first_error(&s);
        assert_eq!(first.code, Some(Code::UNSUPPORTED));
        assert!(first.message.contains("`Greeting`"), "{}", first.message);
        assert!(first.message.contains("none is linked"), "{}", first.message);
        assert_eq!(s.store.counts().defs, 0, "the refusal lands in expansion, before any item is lowered");
    }

    /// A struct, an enum and an `impl` block go through every phase: each is a
    /// def row, each method is a body, and the method's object is emitted like a
    /// function's.
    #[test]
    fn a_struct_an_enum_and_an_impl_reach_the_item_pass() {
        let source = "struct P { x: i32 }\n\
                      enum E { A, B(i32) }\n\
                      impl P { fn get(&self) -> i32 { self.x } fn make() -> P { P { x: 1 } } }\n\
                      fn main() { let p = P::make(); let e = E::B(p.get()); match e { E::A => {}, E::B(_) => {} } println!(\"{}\", p.get()); }\n";
        let path = write_crate(source);
        let inv = inv_for(&path, "--emit=link");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success, "{:?}", s.diags.items());
        let (defs, bodies, _) = crate_rows(&s);
        assert_eq!(defs, 6, "two types, one impl, two methods and `main`");
        assert_eq!(bodies, 3, "two methods and `main`");
        let preludes = s.preludes();
        let impls = s.store.impls.iter().filter(|row| !preludes.contains(&row.file)).count();
        assert_eq!(impls, 1, "the impl row the coherence pass reads");
        assert_eq!(s.objects, 3, "one object per body");
    }

    /// A type that contains itself by value has no size: rustc's E0072, refused at
    /// the declaration before a layout could become an infinite walk.
    #[test]
    fn a_recursive_type_is_refused_with_rustcs_code() {
        let path = write_crate("struct Node { next: Node }\nfn main() { println!(\"x\"); }\n");
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Failure);
        assert_eq!(first_error(&s).code, Some(Code::RECURSIVE_TYPE));
        assert!(first_error(&s).message.contains("recursive type `Node`"), "{}", first_error(&s).message);
    }

    /// Lowering leaves no body's tree behind. The invariant is the empty tree
    /// the parsed list carries *and* the empty tree in the body table: a
    /// stripped body is twelve bytes of span in the table, not a tree, and a
    /// copy left in the parsed list is the whole AST resident twice until
    /// codegen, which is the retention this pins.
    #[test]
    fn lowering_moves_each_body_out_of_the_parsed_tree() {
        let path = write_crate("fn main() { println!(\"x\"); }\nfn twice(x: u64) -> u64 { x * 2 }\n");
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        let text = std::fs::read_to_string(&path).unwrap();
        let file = s.sources.add(path.display().to_string(), text.clone()).unwrap();
        let mut parsed = s.frontend.parse_file(file, &text, &mut s.diags).expect("the crate parses");
        assert_eq!(busty_syntax::body_bytes(&parsed.items), 0, "the parser strips the bodies: no tree is built for them");
        lower(&mut s, &mut parsed.items);
        assert_eq!(busty_syntax::body_bytes(&parsed.items), 0, "and lowering leaves none behind");
        assert_eq!(s.bodies.len(), 2, "and the table holds both");
        assert!(
            s.bodies.iter().flatten().all(|body| body.span.is_some() && body.ast.capacity_bytes() == 0),
            "and each one is a span with an empty tree, its parameters carried beside it"
        );
        assert_eq!(s.bodies[1].as_ref().expect("the second body").params[0].name, "x", "parameter names ride in the slot");
        // And the span re-reads: the body the item pass will check is the body
        // the source wrote, at the file's own offsets.
        let slot = s.bodies[1].as_ref().expect("the second body");
        let span = slot.span.expect("a deferred body");
        let slice = &text[span.lo as usize..span.hi as usize];
        assert!(slice.starts_with('{') && slice.ends_with('}'), "the span is the body's braces: {slice:?}");
        let mut body = busty_syntax::parse_body(span.file, slice, span.lo, &mut s.diags).expect("the body re-reads");
        busty_syntax::rebase_body(&mut body, span.lo);
        let tail_lo = body.tail.as_ref().map(|tail| tail.span.lo).expect("`x * 2` is the tail");
        assert!(tail_lo > span.lo && tail_lo < span.hi, "the tail lands inside the file span, not the slice's");
    }

    /// Compaction changes capacities and no value: every row the resolver reads is
    /// the row the parser wrote, and the vectors that held slack now hold exactly
    /// their length.
    #[test]
    fn compacting_the_parsed_tree_changes_no_row() {
        let path = write_crate(
            "struct P { x: i32 }\n\
             impl P { fn get(&self) -> i32 { self.x } fn put(&mut self, v: i32) { self.x = v; } }\n\
             fn twice(x: u64) -> u64 { x * 2 }\n\
             fn main() { println!(\"x\"); }\n",
        );
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        let text = std::fs::read_to_string(&path).unwrap();
        let file = s.sources.add(path.display().to_string(), text.clone()).unwrap();
        let mut parsed = s.frontend.parse_file(file, &text, &mut s.diags).expect("the crate parses");
        // What a derive macro is handed is the one thing compaction drops on
        // purpose, and the test below is about it: the comparison here is on
        // everything the resolver reads.
        let mut expected = parsed.items.clone();
        for item in &mut expected {
            match &mut item.data {
                ItemData::Struct(structure) => {
                    structure.derives.clear();
                    structure.input.clear();
                }
                ItemData::Enum(enumeration) => enumeration.derives.clear(),
                _ => {}
            }
        }
        compact_tree(&mut parsed.items);
        assert_eq!(format!("{:?}", expected), format!("{:?}", parsed.items), "not one row moved or changed");
        assert_eq!(parsed.items.capacity(), parsed.items.len(), "the item list holds its length");
        for item in &parsed.items {
            let ItemData::Impl(tree) = &item.data else { continue };
            assert_eq!(tree.methods.capacity(), tree.methods.len(), "and so does every method list");
            for method in &tree.methods {
                assert_eq!(method.params.capacity(), method.params.len(), "and every parameter list");
            }
        }
    }

    /// A derive and the source text it was handed are what expansion reads, and
    /// expansion is over by the time the tree is compacted: they go, and the fields
    /// the resolver reads stay.
    #[test]
    fn compaction_gives_back_what_only_expansion_read() {
        let path = write_crate("#[derive(Clone, Copy)]\nstruct P { x: i32 }\nfn main() { println!(\"x\"); }\n");
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        let text = std::fs::read_to_string(&path).unwrap();
        let file = s.sources.add(path.display().to_string(), text.clone()).unwrap();
        let mut parsed = s.frontend.parse_file(file, &text, &mut s.diags).expect("the crate parses");
        let ItemData::Struct(structure) = &parsed.items[0].data else { panic!("the first item is the struct") };
        assert_eq!(structure.derives.len(), 2, "two derives are on the item the parser wrote");
        assert!(structure.input.contains("struct P"), "and the text a derive macro would be handed");
        let fields = format!("{:?}", structure.fields);
        compact_tree(&mut parsed.items);
        let ItemData::Struct(structure) = &parsed.items[0].data else { panic!("the first item is the struct") };
        assert!(structure.derives.is_empty(), "the derive list is expansion's, and expansion is over");
        assert!(structure.input.is_empty(), "and so is the source it was handed");
        assert_eq!(fields, format!("{:?}", structure.fields), "the fields the resolver reads are untouched");
    }

    /// The budget rows the document publishes are rows this session can be asked
    /// for, and they are capacity bytes rather than live length.
    #[test]
    fn the_session_reports_the_rows_the_budget_is_written_in() {
        let path = write_crate("struct A; struct B;");
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        let _ = compile(&inv, &mut s);
        let rows = s.memory_rows();
        assert!(rows.iter().any(|(name, bytes)| *name == "store" && *bytes > 0));
        assert_eq!(crate_rows(&s).0, 2, "two structs, and no body");
    }

    /// A run asked to stop at a boundary it has stops there and says so: the
    /// trace ends at that region and no later phase is entered.
    #[test]
    fn a_stop_boundary_ends_the_run_at_that_boundary() {
        let path = write_crate("pub fn run(x: u64) -> u64 { x }");
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        s.stop_request = Some("resolve".to_owned());
        assert_eq!(compile(&inv, &mut s), Status::Success);
        assert_eq!(s.trace.last(), Some(&Phase::Resolve), "the run stopped at its boundary");
        assert!(s.stopped, "a reached stop is recorded as reached");
        assert!(!s.refused_stop());
    }

    /// A boundary the build never reached has no reading: the run fails and names
    /// the boundary rather than reporting the last one it did reach.
    #[test]
    fn a_stop_boundary_the_build_never_reached_reports_no_reading() {
        let path = write_crate("pub fn run() -> u64 { missing_function() }");
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        s.stop_request = Some("link".to_owned());
        assert_eq!(compile(&inv, &mut s), Status::Failure);
        assert!(!s.stopped, "a boundary the build never reached is not recorded as reached");
        assert!(s.refused_stop(), "and its counters are refused");
        let said = s
            .diags
            .items()
            .iter()
            .filter(|d| d.level == busty_diag::Level::Error)
            .map(|d| d.message.clone())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            said.contains("the stop boundary `link` was not reached"),
            "the refusal names the boundary: {said}"
        );
    }

    /// The per-item phases are fused, so a request to stop between two of them is
    /// refused by name instead of stopping at a neighbour and calling it that.
    #[test]
    fn a_fused_phase_is_refused_as_a_stop_boundary() {
        let path = write_crate("pub fn run(x: u64) -> u64 { x }");
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        s.stop_request = Some("mir".to_owned());
        assert_eq!(compile(&inv, &mut s), Status::Failure);
        assert!(s.trace.is_empty(), "the request is refused before any phase runs");
        let said = first_error(&s).message.clone();
        assert!(said.contains("fused"), "the refusal names the fusion: {said}");
        assert!(said.contains("parse, expand, lower, resolve, coherence, items, link"),
                "and lists the boundaries that are stop points: {said}");
    }

    /// A flag that asks for an artifact this build cannot write is refused, not
    /// ignored: a build that silently drops `--emit=llvm-ir` produced no file.
    #[test]
    fn an_unhonourable_emit_or_lto_is_refused_before_any_phase() {
        let path = write_crate("");
        // A `--emit` kind this build does not write is refused where the flags are
        // parsed: there is no invocation to run a phase from, which is the same
        // guarantee one step earlier than a phase-boundary check.
        for extra in ["--emit=llvm-ir", "--emit=asm"] {
            let out = path.parent().map(|d| d.join("out")).unwrap();
            let argv: Vec<OsString> = vec![
                "--crate-name".into(),
                "hello".into(),
                "--edition=2024".into(),
                "--crate-type".into(),
                "bin".into(),
                "--out-dir".into(),
                out.to_string_lossy().into_owned().into(),
                extra.into(),
                path.as_os_str().to_owned(),
            ];
            let problem = parse_args(argv).err().unwrap_or_else(|| panic!("{extra} parsed"));
            let kind = extra.trim_start_matches("--emit=");
            assert!(problem.message.contains(&format!("`--emit={kind}`")), "{extra}: {}", problem.message);
            assert_eq!(problem.diags.items()[0].code, Some(Code::UNSUPPORTED), "{extra}");
        }
        // `-C lto=fat` is a flag the parser accepts and the pipeline refuses, so it
        // is the row that still proves a refusal before a phase runs.
        let inv = inv_for(&path, "-C lto=fat");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Failure, "-C lto=fat");
        assert!(s.trace.is_empty(), "-C lto=fat must be refused before a phase runs");
        assert_eq!(first_error(&s).code, Some(Code::UNSUPPORTED), "-C lto=fat");
    }

    /// `-C incremental` is honoured as far as this build can honour it: accepted,
    /// said out loud, and no incremental state.
    #[test]
    fn incremental_is_accepted_and_warned_about() {
        let path = write_crate("");
        let inv = inv_for(&path, "--crate-type lib --emit=metadata -C incremental=/t/inc");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success);
        let warning = s.diags.items().iter().find(|d| d.level == busty_diag::Level::Warning);
        assert!(warning.is_some(), "an ignored flag must be said out loud");
        assert!(warning.unwrap().message.contains("incremental"));
    }

    /// Cargo classifies on `code.code`; a refusal has to carry one.
    #[test]
    fn a_json_refusal_carries_its_code() {
        let path = write_crate("fn main() { let x: i32 = true; }");
        let mut inv = inv_for(&path, "--emit=metadata --error-format=json");
        inv.error_format = ErrorFormat::Json;
        let mut s = session_with(&inv);
        let _ = compile(&inv, &mut s);
        let mut out = Vec::new();
        s.emit(&mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("\"code\":{\"code\":\"E0308\""), "got: {text}");
        assert!(text.contains("\"level\":\"error\""));
        assert!(text.contains("\"rendered\":"), "cargo prints `rendered` when the compiler sends it");
        // A span is a place a reader can open, not a file id and three zeros.
        assert!(text.contains("\"file_name\":\"") && text.contains("lib.rs"), "got: {text}");
        assert!(text.contains("\"line_start\":1,\"line_end\":1"), "got: {text}");
    }

    /// The stamps a run is asked for: one per phase, in the documented order, and
    /// every one of them a reading rather than a zero.
    #[test]
    fn the_phase_stamps_are_ordered_and_non_zero() {
        let path = write_crate("fn main() { println!(\"hello\"); }\n");
        let inv = inv_for(&path, "--emit=link");
        let mut s = session_with(&inv);
        let stamp_path = std::env::temp_dir().join(format!("bustc-stamps-{}.json", std::process::id()));
        s.stamps = PhaseStamps {
            stamps: Vec::new(),
            path: Some(stamp_path.clone()),
            stop: None,
            prelude_rows: None,
            heap: Vec::new(),
            started: None,
            marked: None,
        };
        assert_eq!(compile(&inv, &mut s), Status::Success);
        let text = std::fs::read_to_string(&stamp_path).expect("the run wrote its stamps");
        let _ = std::fs::remove_file(&stamp_path);
        // Two arrays carry a phase name: the stamps, and the heap readings taken
        // at the same boundaries. The order is asserted on the stamps, and the
        // heap array is checked against them below.
        let (stamps_text, heap_text) = text
            .split_once("\"heap\": [")
            .expect("the run wrote a heap array beside its stamps");
        let phases: Vec<&str> = stamps_text
            .lines()
            .filter_map(|line| line.split("\"phase\": \"").nth(1))
            .map(|rest| rest.split('"').next().unwrap())
            .collect();
        let heap: Vec<&str> = heap_text
            .lines()
            .filter_map(|line| line.split("\"phase\": \"").nth(1))
            .map(|rest| rest.split('"').next().unwrap())
            .collect();
        assert_eq!(heap, phases, "one heap reading per boundary, in the same order");
        assert!(
            heap_text.lines().filter(|line| line.contains("\"live\": ")).all(|line| {
                !line.contains("\"live\": 0,") || line.contains("\"peak\": 0")
            }),
            "a boundary's live reading is not a placeholder"
        );
        let documented: Vec<&str> = PHASE_ORDER.iter().map(|p| p.name()).collect();
        assert_eq!(phases, documented, "every phase stamped once, in the documented order");
        for phase in &s.stamps.stamps {
            assert!(phase.vm_hwm_kb > 0, "{} reported no peak resident set", phase.phase.name());
        }
        // Not a monotone series: the kernel lowers VmHWM when reclaim runs. What
        // must hold is that every reading is a reading.
        assert!(s.stamps.stamps.iter().all(|stamp| stamp.vm_rss_kb > 0), "a zero reading is a stamp that never happened");
        // The time column is a clock, so it can be read for a phase's share: the
        // clock only moves forward, the last row is the run's wall, and the phase
        // rows add up to it. A column that were a placeholder would fail one.
        let stamps = &s.stamps.stamps;
        assert!(
            stamps.windows(2).all(|pair| pair[0].us <= pair[1].us),
            "a boundary was reached before the one above it"
        );
        assert!(stamps.last().is_some_and(|last| last.us > 0), "the run took no time at all");
        // The rows between the first boundary and the last do not sum to the span
        // exactly, and the difference is the instrument's own cost: each boundary
        // returns the burst's freed pages and reads `/proc`, and those readings sit
        // between two `dur_us` marks rather than inside either. A phase row is
        // therefore the phase and never the report, and the report stays small
        // enough to be one.
        assert_eq!(stamps[0].dur_us, 0, "the first boundary had nothing before it to measure");
        let summed: u64 = stamps.iter().map(|stamp| stamp.dur_us).sum();
        let span = stamps.last().unwrap().us - stamps[0].us;
        let report = span.saturating_sub(summed);
        assert!(
            report <= 2_000 * stamps.len() as u64,
            "the stamps cost {report} us of a {span} us run: that is the instrument, not the phases"
        );
    }

    /// A body asked for again inside the window is a lookup: this is the shape a
    /// template's instantiations arrive in, and the parse is what the window
    /// exists to avoid.
    #[test]
    fn a_body_inside_the_window_is_parsed_once() {
        let mut cache = BodyCache::new();
        let mut parses = 0;
        for body in [7u32, 7, 9, 7, 9, 7, 7] {
            if cache.get(body).is_none() {
                parses += 1;
                cache.insert(body, BodyTree::default());
            }
        }
        assert_eq!(parses, 2, "the two bodies are parsed once each");
        assert!(cache.get(7).is_some() && cache.get(9).is_some(), "both are still inside the window");
    }

    /// The window is bounded: past `ENTRIES` bodies the oldest is gone, and the
    /// body that falls out is parsed again rather than answered wrongly.
    #[test]
    fn the_window_forgets_the_oldest_body() {
        let mut cache = BodyCache::new();
        for body in 0..BodyCache::ENTRIES as u32 {
            cache.insert(body, BodyTree::default());
        }
        assert!(cache.get(0).is_some(), "the first body is inside a full window");
        cache.insert(BodyCache::ENTRIES as u32, BodyTree::default());
        assert_eq!(cache.entries.len(), BodyCache::ENTRIES, "the window grew past its bound");
        assert!(cache.get(0).is_none(), "the oldest body outlived its window");
        assert!(cache.get(BodyCache::ENTRIES as u32).is_some(), "the newest body was not kept");
    }

    /// A body too large to keep leaves one entry behind — itself — so the bound a
    /// crate of very large bodies pays is the body the pass is checking.
    #[test]
    fn a_body_over_the_byte_bound_evicts_the_window_but_stays() {
        let big = (BodyCache::BYTES as usize / std::mem::size_of::<busty_syntax::StmtTree>()) + 1;
        let mut cache = BodyCache::new();
        cache.insert(1, BodyTree::default());
        cache.insert(2, BodyTree::new(BodyInner { stmts: Vec::with_capacity(big), tail: None }));
        assert!(cache.get(2).is_some(), "the body just parsed was dropped");
        assert!(cache.get(1).is_none(), "a body larger than the bound kept the window's others");
        assert_eq!(cache.entries.len(), 1, "one over-bound body is one entry");
    }
    /// The prelude's own per-compile cost is measurable as a paired delta, and the
    /// ablation is the instrument that takes it: with it on, a crate that names
    /// nothing the prelude holds still splices neither synthesised source and carries
    /// no prelude rows, while a crate that names the formatting floor refuses where
    /// it named it. Both halves are what a measurement needs — the bound, and the
    /// refusal that says a `println!` cannot be priced this way.
    #[test]
    fn the_ablation_splices_nothing_and_a_crate_that_names_the_prelude_refuses() {
        let plain = write_crate("fn main() { let mut x = 1u64; x = x.wrapping_add(2u64); if x == 0u64 { x = 1u64; } }\n");
        let inv = inv_for(&plain, "--emit=metadata");
        let mut s = session_with(&inv);
        s.ablate_prelude = true;
        assert_eq!(compile(&inv, &mut s), Status::Success, "{}", first_error(&s).message);
        assert!(s.prelude_file.is_none() && s.core_file.is_none(), "an ablated run spliced a synthesised source");
        assert!(s.store.prelude.is_none(), "an ablated run recorded a prelude table");

        let hello = write_crate("fn main() { println!(\"hello, rustc\"); }\n");
        let inv = inv_for(&hello, "--emit=metadata");
        let mut s = session_with(&inv);
        s.ablate_prelude = true;
        assert_eq!(compile(&inv, &mut s), Status::Failure, "a `println!` compiled with no formatting floor");
        assert!(first_error(&s).message.contains("core::fmt"), "got: {}", first_error(&s).message);
    }
}
