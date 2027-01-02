//! Dependency metadata.
//!
//! Two formats, and they are not the same one. Crates this compiler builds get
//! **this** compiler's `.rmeta`; the sysroot does not, so the reader below has to
//! speak rustc's format, which is unstable and version-locked to the toolchain
//! (`RUSTC_META_VERSION`). That lock is why the reader is its own crate: it is the
//! only place in the tree where a rustc upgrade is a code change.
//!
//! Our own image is a line-oriented text format, [`MAGIC`] and the version in
//! it, because the one
//! thing a metadata reader has to be is readable when it goes wrong: a crate that
//! cannot read its dependency says which record it stopped at, and a byte dump
//! says nothing. It carries the public surface a dependent crate can name — the
//! `pub fn`s with their registered signatures and their linker symbols, the
//! `pub struct`/`pub enum` shapes those signatures mention, the public constants
//! whose initialisers folded to scalars with their folded values, the public
//! modules a path passes through, the public traits by the shape of their
//! declarations (their methods, which of them the declaration provides a body
//! for, and their associated types — what an `impl` of the trait in a *dependent*
//! is judged against), the `#[macro_export]` macros with their token bodies, the
//! inherent methods of those types with their receiver and symbol, and the public
//! re-exports under both spellings — and nothing else.
//!
//! What it cannot carry is carried as a *name* instead, so a dependent that
//! reaches for it is told why: a `withheld` record names a public item the image
//! could not spell and the shape that stopped it (a generic, an unspellable
//! signature, a `type` alias), and a `macro` record names a macro whose arms this
//! build could not read. An `impl` of a trait crosses as a `trait-impl` record —
//! the trait, its arguments, the type it is for and the associated types it binds
//! — with the methods it supplies beside it, because an obligation (`A: Into<B>`,
//! `It: Iterator<Item = u8>`) is answered from the impl and not from a method.
//! An impl that declares parameters of its own does not cross: a dependent's
//! instantiation of it is a body this image does not carry. Both are stated
//! limits, not silent drops.
//!
//! The memory rule is the measured one. A decoded image is **not** a fixed share
//! of its file: `libcore.rmeta` is 63.2 MB and costs +8.5 MB resident when
//! touched, while serde_json's 1.42 MB costs +7.1 MB — 0.13x to 5.0x, so the row
//! is charged per touched image and never as a fraction of the sysroot's 105.8 MB
//! (the Busting Bro drive's `reports/m1-metadata.md`, and `docs/claim-ledger.md`). What a per-item pipeline
//! keeps is the index of the images it has touched, lazily decoded.

use busty_span::Footprint;

/// The toolchain whose `.rmeta` layout the reader below is written against.
pub const RUSTC_META_VERSION: &str = "1.99.0";

/// Our image's magic, version included: a v1 image and a v2 image are different
/// formats, and a reader that guessed would decode one as the other.
///
/// `BUSTYMETA38` adds a `proc-macro-reexport` record: a derive or other macro a
/// proc-macro crate declares and this crate's `pub use` gave a path to, with the
/// dylib name the declaring crate linked it from, so a dependent that was handed
/// only this crate can still expand it.
///
/// `BUSTYMETA37` records whether each type parameter of a generic function is a
/// const parameter, so a dependent's `plain::<true>()` supplies a value rather
/// than a type.
///
/// `BUSTYMETA36` adds a constant type-argument token (`const:<value>`), so a
/// const-generic application such as `HasIterator<false>` crosses a crate
/// boundary with its argument instead of as the bare template.
///
/// `BUSTYMETA34` carries the callable signatures on a generic impl's parameters
/// (`impl<F: FnOnce(ParseStream) -> Result<T>, T> Parser for F`), so a projection
/// over a function item can settle its `T` from the item's signature.
///
/// `BUSTYMETA35` carries callable signatures on a method's own type parameters
/// (`fn parse_nested_meta(&self, logic: impl FnMut(...) -> ...)`), so a closure
/// argument is checked against the declared callable bound.
///
/// `BUSTYMETA33` adds a function-pointer token (`fn(..) -> ..`) so a generic
/// body with a callback parameter can carry the local type it calls through.
///
/// `BUSTYMETA32` lets a `reexport` target beginning with `::` name another
/// crate's path, so a crate re-exporting a foreign item publishes that item
/// through its own surface; a `BUSTYMETA31` reader resolves such a target only
/// through the compiler's floor.
///
/// `BUSTYMETA31` adds the bounds each trait declaration wrote on its associated
/// types (`type SerializeSeq: SerializeSeq<Ok = Self::Ok, Error = Self::Error>`),
/// so a dependent calling a method on a projection reads method rows on that
/// associated type's bound instead of falling back to "no method".
///
/// `BUSTYMETA30` spells a generic impl parameter with no bounds as `-` in its
/// `bounds` field, so a parameter list whose entries are all empty keeps its
/// length instead of decoding as none. `clap_builder`'s two `Resettable` `From`
/// impls then keep their parameters and do not look like an `E0119` pair.
///
/// `BUSTYMETA29` adds a tuple type token so a signature returning
/// `Option<(Result<&str, &OsStr>, Option<&OsStr>)>` crosses a crate boundary.
///
/// `BUSTYMETA28` adds each `method` record's type-parameter bounds, so a
/// dependent can infer a method parameter that appears only through another
/// parameter's bound. A `BUSTYMETA27` reader meets an unknown field and refuses
/// the image.
///
/// `BUSTYMETA27` adds the `insert` and `remove` body records a carried splice
/// lowering emits. A `BUSTYMETA26` reader meets an unknown body token and refuses
/// the image.
///
/// `BUSTYMETA26` adds two record kinds, `generic-impl` and `generic-trait-method`:
/// a trait impl whose header declares type parameters and whose self type is a
/// container built from them (`impl<T: ToTokens> ToTokens for Option<T>` in
/// `quote`), with its bounds and the methods it writes. Their bodies are carried
/// like a generic function's, under a key derived from the self type spelled with
/// `param:<pos>` and the method's symbol. A `BUSTYMETA25` reader meets an unknown
/// record and refuses the image rather than guessing.
///
/// `BUSTYMETA25` adds one record, `text-eq`: a type whose crate carries a blanket
/// `impl<T: ?Sized + AsRef<str>> PartialEq<T>` (`proc-macro2`'s `Ident`). A dependent
/// can then compare the value with text through its `Display` text, where the
/// generic impl's body cannot cross. A `BUSTYMETA24` reader meets an unknown
/// record and refuses the image rather than guessing. It also adds the generic
/// application token `App { path, args }` (`Once<TokenTree>`), carried body and
/// all.
///
/// `BUSTYMETA24` adds the `Cow<str>` token: a signature whose return is an
/// `impl Display` settled to `Cow<str>` crosses as a type the dependent can
/// name and format. A `BUSTYMETA23` reader had no spelling for it, so the
/// method (`clap_lex`'s `ParsedArg::display`) was withheld and every dependent
/// failed at BUSTY002.
///
/// `BUSTYMETA23` widens what a `trait-impl` and a `trait-method` record's **self type**
/// may spell: an impl written on a **trait object** crosses as `dyn <trait path>` with
/// the `+ Send`/`+ Sync` markers the header wrote (`impl Display for dyn Expected +
/// '_`). A `BUSTYMETA22` reader answers such a row as a self type it cannot spell and
/// withholds it, which is a refusal and not a wrong answer — the bump is what says the
/// vocabulary changed rather than that the image is corrupt.
///
/// `BUSTYMETA22` adds the `sized`/`any` token to the `trait-method` record, and
/// with it the first rows a **declaration** writes: one per method it declares, with
/// `impl_ix` `-` and the self type written `Self`. A `trait` record has always
/// carried its methods' *names* and which are provided; a name is not a signature,
/// so a dependent could not type a call through a `dyn` of an imported trait, and
/// the declaration's order (which is a trait object's vtable order) could not say
/// which of them take a slot — `where Self: Sized` takes none. The token is what
/// says. A `BUSTYMETA21` reader meets the extra field at the end of the row, which
/// is a version refusal here and not a mangled signature.
///
/// `BUSTYMETA20` is the first whose `fn` record carries the declaration's
/// **type parameters** — one entry per parameter, in the order written — so a
/// dependent can tell a generic function from a concrete one and check arity as
/// rustc checks it. It is the record the side body file ([`BODY_MAGIC`]) pairs
/// with: a `fn` whose body crossed carries its parameters and its signature
/// (`param:0` …), and one whose body did not stayed `withheld … generic` exactly
/// as before. A `BUSTYMETA19` reader meets the extra field where the parameter
/// list is, which is why the number is the difference between a version refusal
/// and a mangled signature, as every number before it.
///
/// `BUSTYMETA19` adds a record kind — `macro-reexport`, a **macro** a crate
/// re-exported out of a shipped one: anyhow writes `pub use alloc::format;` and
/// `pub use core::{concat, format_args, stringify};` in its `__private` module,
/// and `bail!` expands to `::anyhow::__private::format_args!` / `format!`. Until
/// this version a `macro` record was the only way a macro crossed and it carries
/// `#[macro_export]` names at the crate root and nothing else, so that path was a
/// record the image did not have and expansion stopped there. The record carries
/// the path the `pub use` gave and the shipped macro it expands as, which are not
/// the same name when the re-export renamed it.
///
/// A v18 reader meets `macro-reexport` and answers [`MetaError::Record`] — a
/// version refusal naming the line rather than a corruption, and a rebuild,
/// because the record kind is why the number moved. It matters in both
/// directions here: a reader that *skipped* the kind would answer a dependent's
/// `dep::__private::format!` as a path the dependency does not export, which is a
/// false statement about a program rustc builds.
///
/// `BUSTYMETA18` is the first whose image carries a public **`type` alias**
/// (`alias` records: the path, the parameters with the default each declares,
/// and the right-hand side as the same type spelling every other record uses).
/// Until it an exported alias was a `withheld` row and nothing else, so
/// `use anyhow::Result;` — the one name nearly every crate that returns a
/// `Result` exports — was refused by name in a dependent. A v15 reader meets
/// `alias` and answers [`MetaError::Record`], so the number is the difference
/// between a version refusal and a rebuild, as every number before it.
/// `BUSTYMETA17` adds the four declaration properties a dependent is judged
/// against that a v16 image had no field for, in one bump because each costs every
/// dependent a rebuild:
///
/// - a `trait` record's **associated constants**: an `impl` in a dependent that
///   omitted a required one was accepted where rustc answers `E0046` — the
///   `bitflags::Flags::FLAGS` shape — and one that read a *provided* constant's
///   name got `E0599` for a name the trait does declare.
/// - a `trait` record's **private supertraits**, by the name the declaring crate
///   gave them: the sealed idiom (`pub trait Widget: private::Sealed`) reached a
///   dependent with no bound at all, so `impl helper::Widget for S` was accepted
///   where rustc answers `E0277`. The bound's *path* is not nameable outside the
///   crate that wrote it, so what crosses is the fact that it exists — which is the
///   whole of what a dependent needs, since nothing here can ever satisfy it.
/// - a `struct`/`enum`/`union` record's **`#[non_exhaustive]`**: a dependent built a
///   dependency's marked struct with a literal (`E0639`) or matched its enum
///   without a wildcard (`E0004`), both accepted.
/// - a declaration parameter list's **const parameters**: `struct Arr<const N: usize>`
///   crossed as one type parameter, so `helper::Arr<4>` in a dependent was refused
///   where rustc builds it. The `+` prefix on a parameter's field is the marker,
///   and [`MetaTy::ArrayParam`] is the `[T; N]` a const parameter sizes.
///
/// Every one is a fact the declaring crate gates a dependent on, and every one was
/// dropped rather than refused: a writer that drops a fact loses it silently,
/// which is the class `BUSTYMETA16`'s own fix belonged to.
///
/// `BUSTYMETA16` adds the one safety fact `BUSTYMETA13` left out: whether a
/// `trait` declaration was written `unsafe trait`. A dependent's `impl` of a
/// dependency's `pub unsafe trait` was judged against a row that said the trait
/// was safe, so `impl Pod for S` was accepted where rustc answers `E0200`, and
/// `unsafe impl FromBytes for S` was refused where rustc accepts — the second
/// the false refusal every `bytemuck`- or `zerocopy`-shaped crate meets. The
/// field is on the record that already existed, appended last as the safety of
/// every callable record is, and a v15 reader handed a v16 image would read the
/// markers list and stop, so the version is what makes it a refusal rather than
/// a trait that silently promises nothing.
///
/// `BUSTYMETA15` is the first that can spell the floor's `Result<A, B>` in a
/// signature (`Result<ok,err>`). `BUSTYMETA12` had no spelling for it, and a
/// signature the writer cannot spell is a row the image does not carry: a
/// dependency's `impl FromStr` reached a dependent as **no impl at all**, so
/// `"4".parse()` silently resolved to the integer parse — a wrong answer, not a
/// refusal. A v14 reader meets `Result<` in a type and answers
/// [`MetaError::Record`], so the number is the difference between a version
/// refusal and a rebuild, as every number before it.
/// `BUSTYMETA14` adds a record kind — `reexport-crate`, the crate a `pub use
/// quote;` or an `extern crate self as name;` binds — and that kind is why the
/// version moved rather than the format growing quietly. The reader's dispatch
/// refuses a kind it does not know as a corrupt record, so an old reader handed a
/// v14 image would say "not an image this build reads" about a file that is one,
/// and a new reader handed a v13 image would simply find no re-export records and
/// answer a `syn`-shaped path as missing. Neither sentence names the cause; the
/// version does, in both directions, and `bustc -vV` carries it so cargo rebuilds
/// a dependency rather than reading an older image of it.
///
/// `BUSTYMETA13` is the first that carries **properties of a declaration** and
/// not only its shape. Six of them, each a field on a record that already
/// existed, and five of the six were silent accepts — a program rustc refuses
/// compiled here, so no census of refusals could ever have named them:
///
/// - `unsafe` on a `fn`, a `method` and a `trait-method` record. A
///   `pub unsafe fn f()` in a dependency compiled as `pub fn f()` in a
///   dependent: the reader registered every import with `unsafety: false` and a
///   def row with no `UNSAFE` bit, so the check that asks for a block read a bit
///   nothing set.
/// - a `trait` record's **supertraits** and **marker bounds**. `impl DepTrait
///   for Local` in a dependent was never held to `trait DepTrait: Base`, and a
///   bound `T: DepTrait` implied no `Base` — a program rustc rejects with
///   `E0277` compiled here.
/// - a `struct`/`enum` record's **`#[repr]`**: `repr(C)`, `repr(transparent)`
///   and `repr(align(N))`. The reader built every imported type with
///   `transparent: false, align: 0, c_order: false`, and the writer compensated
///   by *dropping* any over-aligned type — so a `#[repr(align(16))]` type was
///   refused in a dependent with a sentence about its fields.
/// - a variant's **discriminant**, whose absence made `E::B as i64` in a
///   dependent compute from its own enumeration order.
/// - and a **`union`** record kind. `meta_struct_of` answered `None` for a union
///   and the withheld walk only covered types outside `kept`, where the union
///   was, so an exported union left no trace: the dependent got `E0432` for a
///   type the crate exports.
///
/// A `BUSTYMETA12` reader meets `union` and answers [`MetaError::Record`], and
/// every record this version writes carries fields a v12 reader would read as
/// something else — a `struct` line's fourth field is a repr token where v12
/// expects its first variant. So the number is the difference between a version
/// refusal and a rebuild.
///
/// The two properties v13 still does not carry, and why: `needs_drop` (a
/// destructor is a symbol per instantiation, and a bit saying "this type drops"
/// with no symbol to call would be a link error rather than a refusal), and the
/// **symbol of a provided trait member** (the body belongs to the declaration
/// and is instantiated per `Self`).
///
/// `BUSTYMETA12` is the first whose image carries **trait impls** as rows of
/// their own (`trait-impl` records, with the arguments the header wrote after
/// the trait's name and the associated types it bound), and whose `trait-method`
/// rows name the impl record they belong to. A `BUSTYMETA11` image carried a
/// trait impl only as its methods, so a dependent could answer `s.fmt(f)` and
/// **not** `impl From<A> for B`, `It: Iterator` with `Item = u8`, or
/// `TokenStream: FromStr`: an obligation is answered from an impl row, and a
/// method row is not one. Every impl whose trait arguments were not its own self
/// type was dropped outright, which is every `impl From<A> for B` and every
/// `impl Extend<u8> for S`. A v11 reader meets `trait-impl` and answers
/// [`MetaError::Record`], so the number is the difference between a version
/// refusal and a rebuild.
///
/// `BUSTYMETA11` is the first whose `struct` and `enum` record carries the
/// declaration's **parameters**: one entry per parameter written, in order, each
/// either the default type it declares or nothing — and whose fields may name a
/// parameter by its position (`param:0`) instead of carrying its layout. A
/// `BUSTYMETA10` record carries no parameters at all, so a dependent reads every
/// foreign generic type as taking none and lays it out at its parameters' widest:
/// `dep::Impossible<u8, E>` was `E0107` "expected 0, found 2", and a type that did
/// get a name was two words wide where rustc says two bytes. `serde::ser::
/// Impossible<T, E>` is the shape that found it. A default the writer cannot spell
/// is recorded as no default, so a use that omits that argument is an `E0107`
/// rather than a silently different type.
///
/// `BUSTYMETA10` is the first whose `trait` record carries the declaration's
/// **parameters**: one entry per parameter after `Self`, in the order written,
/// each either the default type it declares or nothing. A `BUSTYMETA9` record
/// carries no parameters, so a dependent reads every foreign trait as taking
/// none — `dep::Into<'de, Error>` was `E0107` "trait takes 0 generic arguments".
/// A default the writer cannot spell is recorded as no default, which makes a use
/// that omits that argument an `E0107` rather than a silently different type.
///
/// `BUSTYMETA9` is the first whose `trait` record carries the declaration's
/// *shape* rather than only its method names: the methods it provides a body for,
/// the associated types it names, and whether the declaration was read whole. A
/// `BUSTYMETA8` record writes one member field where this reader reads four, so
/// an impl of a dependency's trait would be judged against a truncated list — the
/// number is the difference between a version refusal and a wrong `E0407`. What the
/// fields answer is the membership question an `impl` in a *dependent* asks,
/// which `serde_core` needs: `impl Serializer for Json` is 51 `E0407`s and 9
/// `E0437`s without them.
///
/// `BUSTYMETA8` is the first that carries a type's **associated constants**
/// (`assoc-const` records): the name a dependent writes after `Adt::` for a value,
/// with the type it has and the scalar it folded to. A `BUSTYMETA7` reader meets
/// the record and answers [`MetaError::Record`], so the number is the difference
/// between a version refusal and a rebuild.
///
/// `BUSTYMETA7` is the first whose `struct`/`enum` record carries the type's own
/// symbol, ahead of its variants. A `BUSTYMETA6` reader would read that symbol as a
/// variant record and answer a type with a field named `busty_…`, so the number is
/// the difference between a version refusal and a silently different layout.
///
/// `BUSTYMETA6` is the first that carries a **trait impl's** methods (`trait-method`
/// records). It is a version of its own rather than v5 with one more record kind:
/// a `BUSTYMETA5` reader meets `trait-method` and answers `MetaError::Record`, so a
/// v5 image and a v6 image would be "corrupt" to each other instead of a version
/// refusal and a rebuild, which is the whole point of the number.
///
/// `BUSTYMETA5` is the first that carries a type's inherent methods, and the
/// first whose records a `BUSTYMETA4` reader would refuse as unknown rather than
/// answer — so an older image is a version refusal here and a newer one is one
/// there, which is what the version in the magic is for.
///
/// `BUSTYMETA4` is the first that carries a macro's token body. A `BUSTYMETA3`
/// image still reads the same records up to a `macro` line, but its `macro` line
/// names a macro without its arms — a reader of this format that accepted one
/// would answer "this crate exports `shout`, and its body is nothing", which is
/// not what that image says. So a v3 image is refused by name ([`MetaError::Version`])
/// and the driver turns that into "rebuild the dependency": the dependency is
/// recompiled, and its new image carries the bodies.
pub const MAGIC: &str = "BUSTYMETA38";

#[derive(Debug, PartialEq, Eq)]
pub enum MetaError {
    /// The reader is not written yet: the file was found and refused, not ignored.
    NotBuilt,
    /// The image was produced by a different toolchain version.
    Version { found: String },
    /// The bytes are not the format this reader knows.
    Corrupt,
    /// A record the reader could not read, with the record's own text so the
    /// caller can name it. `Corrupt` is this without a line to quote.
    Record(String),
}

/// What a refusal to read a file *is*, in one sentence a dependent (or a person)
/// can act on. A record the reader cannot place carries the line it was on and the
/// text it held, because from the dependent's side a body written by a newer
/// compiler and a body this build misreads look identical.
impl std::fmt::Display for MetaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MetaError::NotBuilt => write!(f, "this reader is not written yet"),
            MetaError::Version { found } => write!(f, "the file was written by `{found}`, not this reader"),
            MetaError::Corrupt => write!(f, "the bytes are not this format"),
            MetaError::Record(text) => write!(f, "{text}"),
        }
    }
}

/// A type as our image spells it. It is deliberately not [`busty_store::Ty`]:
/// the store's ids mean nothing in another compilation, so an image carries
/// names and the reader builds local types from them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MetaTy {
    Unit,
    Bool,
    Char,
    /// `i8` … `usize`, `f32`, `f64`: the primitive's own spelling.
    Primitive(String),
    /// `&str`, in both moods: `str` never appears bare.
    Str,
    /// `String`: an owned buffer, spelled so a `Vec<String>` in a public
    /// signature crosses a crate boundary as itself.
    String,
    Slice { elem: Box<MetaTy>, mutable: bool },
    Array { elem: Box<MetaTy>, len: u64 },
    /// `[T; N]` where `N` is a **const parameter** of the declaration the type
    /// belongs to, by its position in that declaration's parameter list.
    ///
    /// The length is a value the application supplies, so there is no number to
    /// write down: `struct Arr<const N: usize> { data: [u8; N] }` crosses with the
    /// parameter position, and a dependent's `Arr<4>` is the four bytes rustc lays
    /// out. A v16 image had no spelling for the shape at all, so the field was
    /// written as its layout and every instantiation was that one layout.
    ArrayParam { elem: Box<MetaTy>, param: u32 },
    Vec { elem: Box<MetaTy> },
    Option { elem: Box<MetaTy> },
    /// A tuple by its element types: `ParsedArg::to_long` in `clap_lex`
    /// returns `Option<(Result<&str, &OsStr>, Option<&OsStr>)>`.
    Tuple { elems: Vec<MetaTy> },
    /// `Result<T, E>`: the floor's enum, by its two arguments.
    ///
    /// It cannot be spelled as an [`MetaTy::Adt`] path, because a path carries no
    /// arguments and a bare `Result` is a type that takes two — a dependent
    /// reading one would either refuse it as missing generics or build the
    /// template, whose layout is nothing like the instantiation's. It is the one
    /// generic application this image names, and the reason is that a signature
    /// cannot avoid it: `FromStr::from_str` returns `Result<Self, Self::Err>`, so
    /// without this spelling every dependency's `impl FromStr` reaches a
    /// dependent as no impl at all — and `"4".parse()` then silently resolved to
    /// the *integer* parse, which is the wrong answer rather than a refusal.
    Result { ok: Box<MetaTy>, err: Box<MetaTy> },
    /// `Cow<'_, str>`: the borrowed-or-owned text view `to_string_lossy` and
    /// other text conversions return. It has a token of its own for the same
    /// reason `Result` does — a path carries no arguments, and a dependent
    /// handed the bare template cannot format or lay out the instantiation.
    CowStr,
    /// A struct or enum of the crate that wrote the image, by its public path.
    Adt(String),
    /// A type the image cannot name, carried as the layout it has.
    ///
    /// A dependent never needs to *name* a private field's type — it can neither
    /// read the field nor construct one — but it does need the size and alignment
    /// the field gives the struct it sits in. `ryu::Buffer` is the case this
    /// exists for: `bytes: [MaybeUninit<u8>; 24]` names a shipped generic, and a
    /// dependent that only ever sees `Buffer::new()` must still lay 24 bytes out.
    /// A field the image cannot spell is therefore carried as `(size, align)`
    /// rather than withheld with the struct that holds it.
    ///
    /// Only a **private** field is spelled this way: a public one is a type a
    /// dependent could write, and answering it with a shape that has no name would
    /// be an answer to a different question.
    Opaque { size: u64, align: u64 },
    /// A generic parameter of the type this record declares, by its position in
    /// that declaration's list: `0` is the first parameter written.
    ///
    /// A struct with a parameter carries its *shape* when it can spell it, so
    /// `struct Impossible<T, E> { t: T, e: E }` crosses as `param:0` and
    /// `param:1` and a dependent's instantiation is two bytes for `(u8, u8)` —
    /// rustc's answer — rather than the eight-plus-eight an [`MetaTy::Opaque`]
    /// would fix for every instance. A field whose type mentions no parameter is
    /// spelled as it always was.
    Param(u32),
    /// A constant type argument, as in `HasIterator<false>`.
    Const(u64),
    /// `&T` / `&mut T` where `T` is one of that crate's ADTs.
    Ref { path: String, mutable: bool },
    /// `*mut T` / `*const T`: a raw pointer by its pointee and mood.
    ///
    /// The first pointer this image carries, and the reason it is safe to carry is
    /// that a pointer's *representation* is its own: the pointee never crosses, so
    /// nothing about it is validated on the way out and nothing needs to be. The
    /// obligation is the caller's, exactly as it is inside one crate — an `unsafe`
    /// block — and this image is not the right place to be more conservative than
    /// the language. `ryu::raw::format64(f: f64, result: *mut u8) -> u32` is what
    /// it exists for: a non-generic formatter a dependent can actually call.
    Ptr { mutable: bool, pointee: Box<MetaTy> },
    /// A closure value, by its entry in the enclosing carried body's `closures`.
    /// Its identity is that body's own — a closure is nameable in no other crate —
    /// so the index is relative to the body that wrote it, and no dependent shares
    /// the declaring crate's row numbers.
    Closure(u32),
    /// The environment struct a carried closure captures into, by its entry in
    /// the enclosing carried body's `closures`: the dependent synthesises a
    /// struct for it with the capture fields spelled here.
    ClosureEnv(u32),
    /// The address of a captured place (`Ty::Ptr`): the pointee is the capture's
    /// type or the closure's environment.
    CaptureRef(Box<MetaTy>),
    /// The environment of the closure whose body this is: named inside the body
    /// itself, where it is only ever the pointee the shim walks through.
    OwnEnv,
    /// An associated type of a parameter's bound, `<self as trait>::name` — the
    /// iterator a `for` loop over a type parameter walks. The self type crosses as
    /// itself, so a dependent substituting the instantiation normalises the
    /// projection to the concrete iterator's type.
    Assoc { self_ty: Box<MetaTy>, trait_path: String, name: String },
    /// A shipped generic application: `core::iter::Once<TokenTree>`. A path alone
    /// names the template, whose layout is nothing like the instantiation's, so the
    /// arguments travel beside it and a dependent instantiates at them.
    App { path: String, args: Vec<MetaTy> },
    /// A function pointer, by the parameters it takes and the value it answers.
    FnPtr { params: Vec<MetaTy>, ret: Box<MetaTy>, unsafety: bool },
}

impl MetaTy {
    /// The wire spelling. Every type is one token: no spaces, so the record
    /// separators stay unambiguous.
    pub fn encode(&self) -> String {
        match self {
            MetaTy::Unit => "()".to_owned(),
            MetaTy::Bool => "bool".to_owned(),
            MetaTy::Char => "char".to_owned(),
            MetaTy::Primitive(name) => name.clone(),
            MetaTy::Str => "str".to_owned(),
            MetaTy::String => "String".to_owned(),
            MetaTy::Slice { elem, mutable: false } => format!("[{}]", elem.encode()),
            MetaTy::Slice { elem, mutable: true } => format!("[mut {}]", elem.encode()),
            MetaTy::Array { elem, len } => format!("[{};{len}]", elem.encode()),
            // `@` is not a digit, so a length that names a parameter can never be
            // read as one that names a value.
            MetaTy::ArrayParam { elem, param } => format!("[{};@{param}]", elem.encode()),
            MetaTy::Vec { elem } => format!("Vec<{}>", elem.encode()),
            MetaTy::Option { elem } => format!("Option<{}>", elem.encode()),
            MetaTy::Tuple { elems } => {
                let elems: Vec<String> = elems.iter().map(MetaTy::encode).collect();
                match elems.len() {
                    0 => "()".to_owned(),
                    1 => format!("({},)", elems[0]),
                    _ => format!("({})", elems.join(",")),
                }
            }
            MetaTy::Result { ok, err } => format!("Result<{},{}>", ok.encode(), err.encode()),
            MetaTy::CowStr => "Cow<str>".to_owned(),
            MetaTy::Adt(path) => path.clone(),
            MetaTy::Opaque { size, align } => format!("opaque:{size}/{align}"),
            MetaTy::Param(at) => format!("param:{at}"),
            MetaTy::Const(value) => format!("const:{value}"),
            MetaTy::Ref { path, mutable: false } => format!("&{path}"),
            MetaTy::Ref { path, mutable: true } => format!("&mut {path}"),
            MetaTy::Ptr { mutable: false, pointee } => format!("*const {}", pointee.encode()),
            MetaTy::Ptr { mutable: true, pointee } => format!("*mut {}", pointee.encode()),
            MetaTy::Closure(at) => format!("closure:{at}"),
            MetaTy::ClosureEnv(at) => format!("closureenv:{at}"),
            MetaTy::CaptureRef(pointee) => format!("capref:{}", pointee.encode()),
            MetaTy::OwnEnv => "ownenv".to_owned(),
            MetaTy::Assoc { self_ty, trait_path, name } => format!("assoc:{trait_path}#{name}#{}", self_ty.encode()),
            MetaTy::App { path, args } => {
                let args: Vec<String> = args.iter().map(MetaTy::encode).collect();
                format!("{path}<{}>", args.join(","))
            }
            MetaTy::FnPtr { params, ret, unsafety } => {
                let args: Vec<String> = params.iter().map(MetaTy::encode).collect();
                format!("{}fn({})->{}", if *unsafety { "unsafe " } else { "" }, args.join(","), ret.encode())
            }
        }
    }

    /// Parse one token written by [`MetaTy::encode`]. `None` is a token this
    /// reader does not know — refused by the caller with the record quoted.
    pub fn decode(text: &str) -> Option<MetaTy> {
        decode_ty(text.trim())
    }
}

/// One record's comma-separated type list, split at the **top level**: a
/// `Result<A,B>` in a parameter list writes a comma of its own, and splitting on
/// every comma turned `Result<u8,String>` into two types neither of which exists.
fn decode_ty_list(text: &str) -> Option<Vec<MetaTy>> {
    let mut out = Vec::new();
    for piece in split_top_level(text, ',')? {
        out.push(decode_ty(piece)?);
    }
    Some(out)
}

/// The two arguments of a `Result<A,B>`, split at the one comma between them.
fn split_ty_pair(text: &str) -> Option<(&str, &str)> {
    let pieces = split_top_level(text, ',')?;
    match pieces.as_slice() {
        [ok, err] => Some((ok, err)),
        _ => None,
    }
}

/// Split `text` on `separator` wherever the brackets are balanced. `None` is a
/// text whose brackets do not close, which no spelling of ours writes.
fn split_top_level(text: &str, separator: char) -> Option<Vec<&str>> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    for (at, ch) in text.char_indices() {
        match ch {
            '<' | '[' | '(' => depth += 1,
            '>' if !text[..at].ends_with('-') => depth -= 1,
            ']' | ')' => depth -= 1,
            _ if ch == separator && depth == 0 => {
                out.push(&text[start..at]);
                start = at + ch.len_utf8();
            }
            _ => {}
        }
        if depth < 0 {
            return None;
        }
    }
    if depth != 0 {
        return None;
    }
    out.push(&text[start..]);
    Some(out)
}

fn matching_paren(text: &str) -> Option<usize> {
    let mut depth = 1i32;
    for (at, ch) in text.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(at);
                }
            }
            _ => {}
        }
    }
    None
}

fn decode_ty(text: &str) -> Option<MetaTy> {
    match text {
        "()" => Some(MetaTy::Unit),
        "bool" => Some(MetaTy::Bool),
        "char" => Some(MetaTy::Char),
        "str" => Some(MetaTy::Str),
        "String" => Some(MetaTy::String),
        "i8" | "i16" | "i32" | "i64" | "i128" | "isize" | "u8" | "u16" | "u32" | "u64" | "u128" | "usize"
        | "f32" | "f64" => Some(MetaTy::Primitive(text.to_owned())),
        _ => {
            if let Some(rest) = text.strip_prefix("*mut ") {
                return Some(MetaTy::Ptr { mutable: true, pointee: Box::new(decode_ty(rest)?) });
            }
            if let Some(rest) = text.strip_prefix("*const ") {
                return Some(MetaTy::Ptr { mutable: false, pointee: Box::new(decode_ty(rest)?) });
            }
            if let Some(rest) = text.strip_prefix("&mut ") {
                return Some(MetaTy::Ref { path: rest.to_owned(), mutable: true });
            }
            if let Some(rest) = text.strip_prefix('&') {
                return Some(MetaTy::Ref { path: rest.to_owned(), mutable: false });
            }
            if let Some(inner) = text.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
                if let Some(rest) = inner.strip_prefix("mut ") {
                    return Some(MetaTy::Slice { elem: Box::new(decode_ty(rest)?), mutable: true });
                }
                if let Some((elem, len)) = inner.rsplit_once(';') {
                    let elem = Box::new(decode_ty(elem)?);
                    if let Some(param) = len.trim().strip_prefix('@') {
                        return Some(MetaTy::ArrayParam { elem, param: param.parse().ok()? });
                    }
                    return Some(MetaTy::Array { elem, len: len.trim().parse().ok()? });
                }
                return Some(MetaTy::Slice { elem: Box::new(decode_ty(inner)?), mutable: false });
            }
            if let Some(rest) = text.strip_prefix("param:") {
                return Some(MetaTy::Param(rest.parse().ok()?));
            }
            if let Some(rest) = text.strip_prefix("const:") {
                return Some(MetaTy::Const(rest.parse().ok()?));
            }
            if let Some(rest) = text.strip_prefix("opaque:") {
                let (size, align) = rest.split_once('/')?;
                return Some(MetaTy::Opaque { size: size.parse().ok()?, align: align.parse().ok()? });
            }
            if let Some(rest) = text.strip_prefix("closure:") {
                return Some(MetaTy::Closure(rest.parse().ok()?));
            }
            if let Some(rest) = text.strip_prefix("closureenv:") {
                return Some(MetaTy::ClosureEnv(rest.parse().ok()?));
            }
            if let Some(rest) = text.strip_prefix("capref:") {
                return Some(MetaTy::CaptureRef(Box::new(decode_ty(rest)?)));
            }
            if text == "ownenv" {
                return Some(MetaTy::OwnEnv);
            }
            if let Some(rest) = text.strip_prefix("assoc:") {
                let mut parts = rest.splitn(3, '#');
                let trait_path = parts.next()?.to_owned();
                let name = parts.next()?.to_owned();
                let self_ty = Box::new(decode_ty(parts.next()?)?);
                return Some(MetaTy::Assoc { self_ty, trait_path, name });
            }
            if let Some(inner) = text.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
                if inner.ends_with(',') {
                    return Some(MetaTy::Tuple { elems: decode_ty_list(&inner[..inner.len() - 1])? });
                }
                return Some(MetaTy::Tuple { elems: decode_ty_list(inner)? });
            }
            if let Some(inner) = text.strip_prefix("Vec<").and_then(|t| t.strip_suffix('>')) {
                return Some(MetaTy::Vec { elem: Box::new(decode_ty(inner)?) });
            }
            if let Some(inner) = text.strip_prefix("Option<").and_then(|t| t.strip_suffix('>')) {
                return Some(MetaTy::Option { elem: Box::new(decode_ty(inner)?) });
            }
            if let Some(inner) = text.strip_prefix("Result<").and_then(|t| t.strip_suffix('>')) {
                let (ok, err) = split_ty_pair(inner)?;
                return Some(MetaTy::Result { ok: Box::new(decode_ty(ok)?), err: Box::new(decode_ty(err)?) });
            }
            if text == "Cow<str>" {
                return Some(MetaTy::CowStr);
            }
            if let Some((unsafety, fn_rest)) = text
                .strip_prefix("unsafe fn(")
                .map(|rest| (true, rest))
                .or_else(|| text.strip_prefix("fn(").map(|rest| (false, rest)))
            {
                let close = matching_paren(fn_rest)?;
                let params = if fn_rest[..close].is_empty() { Vec::new() } else { decode_ty_list(&fn_rest[..close])? };
                let ret = decode_ty(fn_rest[close + 1..].strip_prefix("->")?)?;
                return Some(MetaTy::FnPtr { params, ret: Box::new(ret), unsafety });
            }
            if let Some(at) = text.find('<').filter(|_| text.ends_with('>')) {
                let path = &text[..at];
                let valid_path = !path.is_empty()
                    && path.chars().all(|c| c.is_alphanumeric() || c == ':' || c == '_' || c == '{' || c == '}');
                if valid_path {
                    let args = decode_ty_list(&text[at + 1..text.len() - 1])?;
                    if !args.is_empty() {
                        return Some(MetaTy::App { path: path.to_owned(), args });
                    }
                }
            }
            // An ADT path: `a::B` or a bare `B` for a crate-root type. A token
            // with no `::` and no shape above is still a path — the writer only
            // spells ADTs this way. `{` and `}` are in the set because a segment
            // the crate does not publish is written `{name}`: braces cannot appear
            // in an identifier, so no source can spell that path, which is the
            // whole reason a private type can be dispatched on and not named.
            if !text.is_empty()
                && text.chars().all(|c| c.is_alphanumeric() || c == ':' || c == '_' || c == '{' || c == '}')
            {
                return Some(MetaTy::Adt(text.to_owned()));
            }
            None
        }
    }
}

/// The folded value of a public constant: what a dependent reads where the
/// constant is named. A float constant has no arm — the folder that reads a
/// constant's initialiser produces integers, bools and unit only, so a float
/// constant is left out of the image and a dependent sees "cannot find".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetaConstVal {
    Int(i128),
    Bool(bool),
    Unit,
}

impl MetaConstVal {
    /// The wire spelling: one token, no separators inside it.
    pub fn encode(&self) -> String {
        match self {
            MetaConstVal::Int(value) => format!("i{value}"),
            MetaConstVal::Bool(true) => "btrue".to_owned(),
            MetaConstVal::Bool(false) => "bfalse".to_owned(),
            MetaConstVal::Unit => "()".to_owned(),
        }
    }

    /// Parse one token written by [`MetaConstVal::encode`].
    pub fn decode(text: &str) -> Option<MetaConstVal> {
        match text {
            "btrue" => Some(MetaConstVal::Bool(true)),
            "bfalse" => Some(MetaConstVal::Bool(false)),
            "()" => Some(MetaConstVal::Unit),
            _ => text.strip_prefix('i')?.parse::<i128>().ok().map(MetaConstVal::Int),
        }
    }
}

/// One public constant: the path a dependent spells, its declared type as this
/// image spells types, and the value its initialiser folded to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaConst {
    /// `module::path::name`, no leading `crate`.
    pub path: String,
    pub ty: MetaTy,
    pub value: MetaConstVal,
}

/// One public function: the path a dependent spells, the symbol the linker
/// resolves it by, and its registered signature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaFn {
    /// `module::path::name`, no leading `crate`.
    pub path: String,
    pub symbol: String,
    /// The **type parameters the declaration writes**, in order: `None` for one
    /// that declares no default, `Some(ty)` for one that does. The count is what
    /// an `E0107` asks, and it is the only field that says the item is generic at
    /// all — a parameter that appears nowhere in the signature (`fn f<T>(a: i64)`)
    /// leaves no `param:<pos>` behind for a reader to count.
    ///
    /// A generic function whose body crossed carries the declaration's parameters
    /// here and its signature in `param:<pos>` form; one whose body did not is
    /// `withheld` instead, exactly as it was before this version.
    pub type_params: Vec<Option<MetaTy>>,
    /// Whether each type parameter is a const parameter, in the same order.
    pub const_params: Vec<bool>,
    pub params: Vec<MetaTy>,
    pub ret: MetaTy,
    /// Whether the declaration was written `unsafe fn`. A call to one needs an
    /// `unsafe` block, and the dependent's check asks the *def row* of the callee
    /// for it — so the reader sets that bit from this field, and a v13 image is
    /// the first that can say a dependency's function is unsafe at all.
    pub unsafety: bool,
}

/// One inherent method or associated function of a type the image carries: the
/// name a dependent writes after `Adt::` or after a `.`, the symbol this crate
/// emitted for it, and its signature with the receiver, when it has one, in the
/// first parameter position.
///
/// A method is not a `fn` record: a `fn` is a name in a module's value
/// namespace, and `Buffer::new` is reachable only through the type. So this
/// record names the type it hangs from, and a dependent attaches it to that
/// type's own def rather than to a module.
///
/// The receiver is carried separately from the signature because the two are
/// not the same question: `&self` in the first parameter position and an
/// associated function whose first argument happens to be the type write the
/// same `MetaTy`, and only one of them is a method a `.` call can reach.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaMethod {
    /// The type's public path, spelled exactly as its `struct` record spells it.
    pub ty: String,
    pub name: String,
    pub symbol: String,
    /// The method's **own** type parameters, in order, the same list a `fn` record
    /// carries. A method of an `impl` that declares none may still declare one —
    /// `fn extend<I: IntoIterator<Item = u8>>(&mut self, items: I)` — and a
    /// dependent can only write that call if it knows how many arguments the
    /// method takes: its signature spells each as `param:<pos>`.
    ///
    /// A method in an `impl` that declares its own parameters is still withheld,
    /// because `param:0` would be ambiguous between the two lists.
    pub type_params: Vec<Option<MetaTy>>,
    /// Each own type parameter's trait bounds, by the same position as
    /// `type_params`: a method parameter that appears only in another one's bound
    /// (`impl IntoIterator<Item = impl Into<OsString>>`) is inferred from it.
    pub bounds: Vec<Vec<MetaBound>>,
    /// The callable bound on each own parameter, in the same order: a closure
    /// argument to `fn f<T>(x: impl FnMut(..))` takes its signature from here.
    pub calls: Vec<Option<MetaCall>>,
    pub receiver: MetaReceiver,
    /// The parameters as written, receiver first when `receiver` is not `None`.
    pub params: Vec<MetaTy>,
    pub ret: MetaTy,
    /// Whether the method was written `unsafe fn`: the same fact a `fn` record
    /// carries, for a method reached through its type.
    pub unsafety: bool,
}

/// One associated constant of a type the image carries: the name a dependent
/// writes after `Adt::` or `Adt.`, the type it has, and the scalar its initialiser
/// folded to.
///
/// A constant is a *value*, not a symbol: nothing links it, so the record carries
/// the value itself and a dependent reads it where it names the constant — in an
/// expression, in a length, in a pattern. That is why only a scalar crosses: an
/// aggregate (`const EMPTY: Self = Self(0)`) is a value this format has no
/// spelling for, and one is withheld by name rather than written with a value the
/// reader would have to guess. The limit is the same one a module-level constant
/// has, and it is stated in `docs/dependency-metadata.md` rather than hidden.
///
/// `trait_path` is `Some` when the constant came from an `impl Trait for T`, the
/// way a `trait-method` row names its trait: a dependent then reaches it as
/// `T::NAME` with the trait in scope, which is rustc's rule for that constant.
/// The self type is a token rather than a [`MetaTy`] for the reason a
/// `trait-method` row's is — `impl Tr for str` names a type no `MetaTy` spells.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaAssocConst {
    /// The type's public path, spelled exactly as its `struct` record spells it.
    pub ty: String,
    /// The trait an `impl` wrote the constant in, under the path this image
    /// carries it at — `None` for an inherent `impl`.
    pub trait_path: Option<String>,
    pub name: String,
    pub value_ty: MetaTy,
    pub value: MetaConstVal,
}

/// The receiver a carried method was declared with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetaReceiver {
    Value,
    Ref,
    MutRef,
    /// An associated function: `Adt::name`, never `value.name()`.
    None,
}

impl MetaReceiver {
    /// The wire spelling. `-` is the associated function, because an empty field
    /// and an absent one are the same record on this format's trailing tab.
    pub fn encode(self) -> &'static str {
        match self {
            MetaReceiver::Value => "self",
            MetaReceiver::Ref => "&self",
            MetaReceiver::MutRef => "&mut self",
            MetaReceiver::None => "-",
        }
    }

    pub fn decode(text: &str) -> Option<MetaReceiver> {
        match text {
            "self" => Some(MetaReceiver::Value),
            "&self" => Some(MetaReceiver::Ref),
            "&mut self" => Some(MetaReceiver::MutRef),
            "-" => Some(MetaReceiver::None),
            _ => None,
        }
    }
}

/// One method of a *trait impl* the image carries: `impl ToKebabCase for str` in a
/// dependency is what makes `"FooBar".to_kebab_case()` answerable in a dependent,
/// and the impl's body is already in the dependency's object, so this record names
/// the trait, the self type, and the method's own symbol.
///
/// A method of an impl is not a `method` record: that record hangs a name off a
/// *type* the image publishes, and a trait impl can hang one off `str` or a
/// primitive, which no `struct` record names. The two are carried separately for
/// that reason, and a reader binds this one to the trait's def so the ordinary
/// trait-method lookup (which checks that the trait is in scope) finds it.
///
/// `self_ty` is a token rather than a [`MetaTy`], because a [`MetaTy`] spells the
/// shapes a signature mentions and never the bare unsized `str` an `impl … for str`
/// names: `str`, a primitive's own name, `String`, `bool`, `char`, or a path this
/// image's `struct` records carry.
///
/// `params` are the parameters the method wrote *after* its receiver, because the
/// receiver is the self type under a kind this record already carries and its
/// reference spelling — `&u32`, `&String` — is one [`MetaTy`] does not have. A
/// reader rebuilds the receiver from `self_ty` and `receiver` and puts it first,
/// where a call lowers it into argument zero.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaTraitMethod {
    /// The trait's public path, spelled exactly as its `trait` record spells it.
    pub trait_path: String,
    pub self_ty: String,
    pub name: String,
    pub symbol: String,
    /// The method's own type parameters, spelled the way a `fn` record spells the
    /// declaration's — the position a dependent substitutes an argument into.
    /// `proc-macro2`'s `Extend for TokenStream` is the shape: `extend` declares
    /// `I`, so the image must say how many parameters the method takes before a
    /// dependent can write the call at all.
    pub type_params: Vec<Option<MetaTy>>,
    pub receiver: MetaReceiver,
    pub params: Vec<MetaTy>,
    pub ret: MetaTy,
    /// The [`MetaImpl`] record this method belongs to, by its index in the
    /// image's `trait_impls`. The reader hangs the method off that impl's def, so
    /// a projection (`<It as Iterator>::next`) and a vtable reach the body by the
    /// impl they selected. `None` for a method whose impl the image did not carry
    /// — an impl with arguments or an associated type this format cannot spell —
    /// which is still answerable by the trait and the self type, the way every
    /// trait method was before the impl records existed.
    pub impl_ix: Option<usize>,
    /// Whether the method's body was written `unsafe fn`.
    pub unsafety: bool,
    /// Whether the declaration wrote `where Self: Sized` on this method.
    ///
    /// rustc's rule: such a method holds for every type an impl can be written for
    /// and for none that `dyn` stands for, so it takes **no vtable slot**. A
    /// dependent that rebuilt a trait's slot order from the declaration's method
    /// list without this flag would shift every slot after the restricted one and
    /// dispatch through the object to the wrong body, so the flag crosses.
    pub sized_self: bool,
}

/// One trait impl the image carries: the trait, the arguments its header wrote
/// after the trait's name, the type it is for, and the associated types it binds.
///
/// This is the record that makes an *obligation* answerable. A dependent asks
/// `A: Into<B>`, `It: Iterator<Item = u8>`, `TokenStream: FromStr`, and rustc
/// answers each from the impl row that covers the pair — a method row cannot,
/// because a method is what an impl *supplies*, not what it *claims*.
///
/// `trait_args` are the arguments written after the trait's name, in order, and
/// they are not decoration: `impl From<A> for B` answers `B: From<A>` and not
/// `B: From<C>`, so a row without them answers every argument and selects the
/// wrong impl for a conversion the crate wrote twice. `assoc` is the binding the
/// block wrote (`type Item = u8`), which is what a projection reads.
///
/// The block's own `params` are not carried: an impl that declares parameters is
/// a body a dependent's instantiation has to be produced from, which this image
/// does not do, so such an impl is not written here at all.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaImpl {
    /// The trait's public path, exactly as its `trait` record spells it.
    pub trait_path: String,
    /// The type the impl is for, spelled the way a `trait-method` row spells it.
    pub self_ty: String,
    pub trait_args: Vec<MetaTy>,
    /// The associated types the block binds, by the name it declares them under.
    pub assoc: Vec<(String, MetaTy)>,
}

/// One entry of a declaration's parameter list, as a dependent needs it: the
/// default a use may leave out, and whether the position stands for a type or for
/// a value.
///
/// A const parameter (`struct Arr<const N: usize>`) occupies an argument position
/// exactly as a type parameter does — `Arr<4>` names the value there — so a
/// dependent that read every position as a type refused `Arr<4>` with
/// `E0747` where rustc builds it. `is_const` is the fact that decides which.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaParam {
    /// The default a use may omit, when the declaration wrote one this image can
    /// spell. `None` for a parameter with no default, and for one whose default is
    /// a type this image cannot spell: a use omitting it is then `E0107` rather
    /// than a substitution of a type the image invented.
    pub default: Option<MetaTy>,
    /// `const N: usize`: the position stands for a value, not a type.
    pub is_const: bool,
}

impl MetaParam {
    /// The wire spelling: `-` for a parameter with no default, the default's own
    /// type otherwise, and a `+` in front when the position is a const parameter.
    /// No type begins with `+`, so the marker can never be read as part of one.
    pub fn encode(&self) -> String {
        let mut out = String::new();
        if self.is_const {
            out.push('+');
        }
        match &self.default {
            Some(ty) => out.push_str(&ty.encode()),
            None => out.push('-'),
        }
        out
    }

    pub fn decode(text: &str) -> Option<MetaParam> {
        let (is_const, rest) = match text.strip_prefix('+') {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        let default = match rest {
            "-" => None,
            ty => Some(MetaTy::decode(ty)?),
        };
        Some(MetaParam { default, is_const })
    }
}

/// One public struct field's shape; `pub` decides whether a dependent may read
/// it, which is the privacy check a field access runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaField {
    pub name: String,
    pub ty: MetaTy,
    pub public: bool,
}

/// One public struct or enum: enough to build a local def row, layout and field
/// table, so a dependent's type checker and backend can treat it as its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaStruct {
    pub path: String,
    /// The symbol this crate's backend emits for the type: `busty_<stem>_<def>`.
    /// A type is not called, so nothing linked ever reads it — it crosses because
    /// it is the one name for the def that a *second* crate could not derive (the
    /// def id is this compilation's), and `TypeId::of::<T>()` folds a type's
    /// identity from exactly that string in both crates.
    pub symbol: String,
    /// `struct` or `enum`.
    pub kind: MetaKind,
    /// The parameters the declaration writes, in order: the default each one
    /// declares and whether it stands for a type or a value. The count is what an
    /// `E0107` is asked about; a foreign generic's shape is its size, which its
    /// members carry as [`MetaTy::Opaque`], so a parameter is an arity, a kind and
    /// a default here and nothing a name resolves to.
    pub params: Vec<MetaParam>,
    /// For a struct, the one variant's fields. For an enum, one entry per variant.
    /// For a union, the one variant's fields — every one of them at offset 0.
    pub variants: Vec<MetaVariant>,
    /// The layout attributes the declaration wrote: `#[repr(C)]`,
    /// `#[repr(transparent)]` and `#[repr(align(N))]`. Absent from a v13 image
    /// means none of the three, which is what every type crosses as when it wrote
    /// none.
    pub repr: MetaRepr,
    /// Whether the declaration wrote `#[non_exhaustive]`: a dependent may neither
    /// build the type with a struct literal (`E0639`) nor match its variants
    /// without a wildcard arm (`E0004`). The attribute decides nothing inside the
    /// crate that wrote it, which is why the marker crossing is the whole of it.
    pub non_exhaustive: bool,
}

/// The `#[repr]` facts a dependent's layout is built from. All three are things
/// this build already produces for a type it declares itself — [`AdtDef`] holds
/// exactly these three — so crossing them is what makes an imported type's layout
/// the declaring crate's rather than a re-derivation from field order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MetaRepr {
    /// `#[repr(C)]`: fields in declaration order, and no reordering by alignment.
    pub c_order: bool,
    /// `#[repr(transparent)]`: the layout of the one field with a size.
    pub transparent: bool,
    /// `#[repr(align(N))]`: a floor on the type's alignment, or 0 for the
    /// natural one.
    pub align: u64,
}

impl MetaRepr {
    /// The wire spelling: `-` for a type that wrote no `#[repr]`, else the flags
    /// a type can carry joined by `.` — `c`, `t`, `a16`. A `.` cannot appear in a
    /// path or a type, so the field is one token like every other.
    pub fn encode(self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.c_order {
            parts.push("c".to_owned());
        }
        if self.transparent {
            parts.push("t".to_owned());
        }
        if self.align != 0 {
            parts.push(format!("a{}", self.align));
        }
        match parts.is_empty() {
            true => "-".to_owned(),
            false => parts.join("."),
        }
    }

    /// Parse one token written by [`MetaRepr::encode`]. `None` is a token this
    /// reader does not know, refused by the caller with the record quoted — a
    /// layout attribute it guessed would be a wrong size.
    pub fn decode(text: &str) -> Option<MetaRepr> {
        if text == "-" {
            return Some(MetaRepr::default());
        }
        let mut repr = MetaRepr::default();
        for part in text.split('.') {
            match part {
                "c" => repr.c_order = true,
                "t" => repr.transparent = true,
                _ => repr.align = part.strip_prefix('a')?.parse().ok()?,
            }
        }
        Some(repr)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetaKind {
    Struct,
    Enum,
    /// A union: one variant's fields, every one of them at offset 0, and a read
    /// of any of them is `unsafe`. A v12 image had no spelling for one and the
    /// writer dropped it silently, so a dependent was told `cannot find type`
    /// about a type the crate exports.
    Union,
}

impl MetaKind {
    /// Whether the type's fields are written in braces. A union's are, because a
    /// union is declared with named fields and this build has no tuple union.
    pub fn braces(self) -> bool {
        matches!(self, MetaKind::Struct | MetaKind::Union)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaVariant {
    pub name: String,
    /// Whether the variant was written with parentheses (tuple fields) or braces.
    pub tuple: bool,
    pub named: bool,
    pub fields: Vec<MetaField>,
    /// The value the variant's tag holds: the discriminant the declaration wrote
    /// (`A = 7`) or the previous variant's value plus one.
    ///
    /// Carried for every variant and not only for an enum that writes some,
    /// because the number a dependent computes from its own enumeration order is
    /// right only until one variant is written explicitly — and `E::B as i64`
    /// reads this number where the variant is named.
    pub discriminant: i128,
}

/// One public module: a path segment a dependent's `use` passes through. It
/// carries no items of its own — what a dependent can name inside it is what the
/// other records name — but without it `use dep::inner;` is a name that does not
/// exist, however public the module is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaModule {
    /// `module::path`, no leading `crate`, and never the crate root itself.
    pub path: String,
}

/// One public `type` alias: a name in the type namespace that stands for
/// another type, with the parameters the declaration writes and the type its
/// right-hand side names.
///
/// An alias is expanded where a dependent *names* it, so what has to cross is
/// the type it expands to, spelled exactly like the type in a signature: a
/// parameter is [`MetaTy::Param`] by its position, so
/// `type Result<T, E = Error> = core::result::Result<T, E>` crosses as
/// `Result<param:0,param:1>` with `Error` as the second position's default. An
/// alias whose right-hand side names a type this image cannot spell is withheld
/// by name like every other item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaAlias {
    /// The path a dependent spells: `Result`, `inner::Pair`.
    pub path: String,
    /// The parameters the declaration writes, in order: `None` for one that
    /// declares no default, the default's own spelling otherwise. A lifetime is
    /// an entry, because it occupies an argument position.
    pub params: Vec<Option<MetaTy>>,
    /// The type the right-hand side names.
    pub rhs: MetaTy,
}

/// The shape a public item has that stopped the image from carrying it.
///
/// The dependent's own diagnostic quotes this: an item the image withholds is
/// refused by the shape that withheld it, because saying "no such item" would
/// claim the dependency does not export a name it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetaShape {
    /// A generic item whose **body** the image did not carry: a free function or a
    /// method that declares its own type parameters, whose side-file body the writer
    /// could not write. The reason travels beside the shape, because "generic" alone
    /// names the layer above the statement that stopped it.
    Generic,
    /// A method of an **`impl`** that declares type parameters. Its own signature
    /// spells both lists as `param:<pos>`, and one argument list cannot fill two, so
    /// the image carries no row for it at all.
    GenericImpl,
    /// A signature or field naming a type the image has no spelling for.
    Unspellable,
    /// A `type` alias whose right-hand side names a type the image has no
    /// spelling for. Since `BUSTYMETA18` the alias itself crosses as an `alias`
    /// record, so this shape is the one left for a right-hand side the writer
    /// could not write.
    TypeAlias,
    /// A `static`: a *place* rather than a value, so the constant record — which
    /// carries a folded value — is the wrong shape for it.
    Static,
    /// A module a `pub use` re-exported out of a private module: the module is a
    /// name a dependent may reach, and this image publishes modules only where the
    /// declaration itself is public.
    Module,
    /// An item another crate declares and this one re-exports: the declaration is
    /// not in this crate, so this image has no record of it to publish.
    Foreign,
    /// A constant whose initialiser is not a scalar: a float, or an aggregate the
    /// dependency builds (`const EMPTY: Self = Self(0)`). The record carries a
    /// value, and a value this format has only as a scalar.
    Initialiser,
}

impl MetaShape {
    /// The wire spelling, and the words a refused import quotes.
    pub fn encode(self) -> &'static str {
        match self {
            MetaShape::Generic => "generic",
            MetaShape::GenericImpl => "generic-impl",
            MetaShape::Unspellable => "unspellable",
            MetaShape::TypeAlias => "alias",
            MetaShape::Static => "static",
            MetaShape::Module => "module",
            MetaShape::Foreign => "foreign",
            MetaShape::Initialiser => "initialiser",
        }
    }

    pub fn decode(text: &str) -> Option<MetaShape> {
        match text {
            "generic" => Some(MetaShape::Generic),
            "generic-impl" => Some(MetaShape::GenericImpl),
            "unspellable" => Some(MetaShape::Unspellable),
            "alias" => Some(MetaShape::TypeAlias),
            "static" => Some(MetaShape::Static),
            "module" => Some(MetaShape::Module),
            "foreign" => Some(MetaShape::Foreign),
        "initialiser" => Some(MetaShape::Initialiser),
            _ => None,
        }
    }

    /// What a dependent that names this item is told: the shape, in the words a
    /// reader of the diagnostic is looking for.
    pub fn description(self) -> &'static str {
        match self {
            // A generic item whose body this image did not carry — a free function or
            // a method that declares its own parameters. The reason travels beside the
            // shape (`withheld-why`), and a reader that has one quotes that instead.
            MetaShape::Generic => "a generic item whose body this build's metadata image does not carry",
            MetaShape::GenericImpl => {
                "a method of an `impl` that declares type parameters: its signature spells both parameter lists as one position, and this build's metadata image carries no `impl` rows"
            }
            MetaShape::Unspellable => {
                "of a shape this build's metadata image has no spelling for (a field or a signature names a type only its own crate can name)"
            }
            MetaShape::TypeAlias => {
                "a `type` alias whose right-hand side names a type this build's metadata image cannot spell"
            }
            MetaShape::Static => {
                "a `static`, and this build's metadata image carries no statics: a dependent would have to read the storage the other crate owns"
            }
            MetaShape::Module => {
                "a module a `pub use` re-exported out of a private module, and this build's metadata image publishes modules only where the declaration itself is public"
            }
            MetaShape::Foreign => {
                "an item another crate declares and this one re-exports, and this build's metadata image carries no other crate's items"
            }
            MetaShape::Initialiser => {
                "an associated constant whose initialiser is not a scalar this build folds (a float, or a value built by an expression), and this build's metadata image carries a constant's value only as a scalar"
            }
        }
    }
}

/// A public item a crate exports and the image cannot carry, with the shape that
/// stopped it. `path` is the path a dependent would spell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaOpaque {
    pub path: String,
    pub shape: MetaShape,
}

/// One public trait: the path a dependent spells, the names of the methods the
/// declaration writes with the ones it provides a body for, and the names of the
/// associated types it declares.
///
/// The names are carried and the signatures are not, and that is a stated limit:
/// a dependent can import the trait and name it in a bound, and a *call* to one
/// of its methods is refused by name. The method a call runs is an impl's, an
/// impl lives in the crate that wrote it, and its symbol is not in this image.
///
/// What the names do answer is two questions an `impl` of this trait in a
/// *dependent* asks about the declaration's shape, both of which rustc asks
/// against the declaration: whether a method the block writes is a member
/// (`E0407`), and whether a method the declaration requires is absent from the
/// block (`E0046`). `provided` is what separates the second from the first — a
/// method with a body is one an impl may leave out. `assoc_types` is what makes a
/// projection nameable (`Self::Ok`, `S::Error`) and a block's binding a member
/// rather than `E0437`. The bounds written after an associated type are not
/// carried, so a binding is not held to them; that is the same stated limit as a
/// missing signature, one layer up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaTrait {
    pub path: String,
    /// The declaration's parameters after `Self`, in the order written: the
    /// default each declares and whether it stands for a type or a value. The count
    /// is what an `E0107` is asked about and the default position is what says
    /// which are optional — `trait IntoDeserializer<'de, E = Error>` takes two
    /// and may be written with one. A lifetime is an entry like any other: it
    /// occupies an argument position, and declares no default.
    pub params: Vec<MetaParam>,
    pub methods: Vec<String>,
    /// The subset of `methods` the declaration gives a body: an impl of this
    /// trait may leave each one out, and a call through the impl runs the body.
    pub provided: Vec<String>,
    /// The associated types the declaration names, in the order written.
    pub assoc_types: Vec<String>,
    /// The bounds written after each associated type's name, aligned with
    /// `assoc_types`: `type SerializeSeq: SerializeSeq<Ok = Self::Ok>` carries
    /// one. A dependent needs these to answer a call on a projection
    /// (`S::SerializeSeq::serialize_element`) with the bound trait's methods.
    pub assoc_bounds: Vec<Vec<MetaBound>>,
    /// The bounds written after the declaration's colon, in the order written:
    /// `trait Reader: Base + Into<u8>` carries two.
    ///
    /// This is what holds a dependent's `impl DepTrait for Local` to the
    /// supertraits, and what lets a bound `T: DepTrait` imply one. Without it both
    /// were silently accepted — the one gap in this list that a program rustc
    /// rejects with `E0277` compiled through.
    pub supertraits: Vec<MetaBound>,
    /// The *marker* bounds the supertrait list named, by name: `trait Num: Copy`
    /// records `Copy`. A marker is carried by name rather than as a bound because
    /// whether a `Copy` row existed when the declaration was read must not decide
    /// what the declaration promised.
    pub markers: Vec<String>,
    /// Whether the defining crate read the declaration whole. A declaration it
    /// stopped reading part way carries the members it reached and no others, and
    /// a dependent that judged an `impl` against that list would call every
    /// method it never reached a name the trait does not have — so a partial list
    /// is a list no dependent judges against.
    pub whole: bool,
    /// Whether the declaration was written `unsafe trait`: every `impl` of it,
    /// in the declaring crate or in this one, must be an `unsafe impl`. Without
    /// it a dependency's `pub unsafe trait Pod` reached a dependent as an
    /// ordinary safe trait, which answered both directions wrong — a safe `impl`
    /// was accepted (rustc: `E0200`) and an `unsafe impl` was refused (rustc
    /// accepts), the second being the false refusal every `bytemuck`-shaped
    /// crate meets.
    pub unsafety: bool,
    /// The associated constants the declaration names, in the order written: what
    /// an `impl` in a dependent owes (`E0046` when it leaves a required one out)
    /// and what a read of `<S as ThisTrait>::NAME` answers.
    pub assoc_consts: Vec<MetaTraitConst>,
    /// The supertrait bounds the declaration wrote at a path **no dependent can
    /// name** — the sealed idiom, `pub trait Widget: private::Sealed` — by the
    /// path as the declaring crate wrote it.
    ///
    /// The path itself cannot cross: it names a module that is private, so a
    /// dependent could not resolve it and the bound cannot be carried as one. What
    /// crosses is the fact that such a bound exists, which is the whole of what a
    /// dependent needs: nothing outside the crate can ever satisfy it, so an
    /// `impl` of the trait here is `E0277` and never a promise kept. A v16 image
    /// dropped the bound instead and accepted the `impl`.
    pub private_supertraits: Vec<String>,
}

/// One associated constant a `trait` declaration names: the name, the type it is
/// declared with in the trait's own parameter scope, and the value a *provided*
/// one stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaTraitConst {
    pub name: String,
    /// The declared type, with a `Self` in it written as [`MetaTy::Param`] 0 — the
    /// position `Self` holds in a trait's parameter list, exactly as a
    /// [`MetaBound`]'s argument spells it.
    pub ty: MetaTy,
    /// Whether the declaration gave it a body. A required constant is one an
    /// `impl` in a dependent owes; a provided one an `impl` may omit.
    pub provided: bool,
    /// The scalar a provided constant's initialiser folded to, when it folded to
    /// one this format carries. `None` for a required constant, and for a provided
    /// one whose value is not a scalar — a `&'static str` or an aggregate — which
    /// a dependent is then told is not readable rather than handed a number this
    /// image invented.
    pub value: Option<MetaConstVal>,
}

impl MetaTraitConst {
    /// The wire spelling: `name:type`, with a `=` and the value after the type for
    /// a provided constant and a `?` before the `=` when the value is not one this
    /// image carries. A name is an identifier and a type holds no `:` at its start,
    /// so the fields cannot be split wrongly.
    pub fn encode(&self) -> String {
        let mut out = format!("{}:{}", self.name, self.ty.encode());
        if self.provided {
            out.push('=');
            match &self.value {
                Some(value) => out.push_str(&value.encode()),
                None => out.push('?'),
            }
        }
        out
    }

    pub fn decode(text: &str) -> Option<MetaTraitConst> {
        let (name, rest) = text.split_once(':')?;
        let (ty, tail) = match rest.split_once('=') {
            Some((ty, tail)) => (ty, Some(tail)),
            None => (rest, None),
        };
        let ty = MetaTy::decode(ty)?;
        let (provided, value) = match tail {
            None => (false, None),
            Some("?") => (true, None),
            Some(value) => (true, Some(MetaConstVal::decode(value)?)),
        };
        Some(MetaTraitConst { name: name.to_owned(), ty, provided, value })
    }
}

/// One bound a trait declaration wrote after its colon: the supertrait's path,
/// the arguments it was written with, and the associated types it binds.
///
/// It is not a [`MetaTy`]: a bound's arguments may name `Self`, and `Self` is
/// position 0 of the declaring trait's own parameter list, so the argument is
/// spelled as the position ([`MetaTy::Param`]) the reader rebuilds in the scope
/// the bound was written in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaBound {
    /// The trait's public path, spelled as a dependent can resolve it.
    pub path: String,
    /// The arguments written after the trait's name, in order. `None` is a bound
    /// whose arguments this image could not spell: the dependent knows the
    /// supertrait exists and does not ask an obligation it would fail on the
    /// wrong arguments.
    pub args: Option<Vec<MetaTy>>,
    /// `trait UInt: Add<Output = Self>`: the associated types the bound binds.
    pub bindings: Vec<(String, MetaTy)>,
}

impl MetaBound {
    /// The wire spelling: `path` for a bound with no arguments, `path?` for one
    /// whose arguments the image could not spell, and `path(args)` otherwise,
    /// with a binding written `Name=ty` after the arguments. Nothing inside a
    /// type spells `,` or `=`, so the two separators cannot split one.
    pub fn encode(&self) -> String {
        match &self.args {
            None => format!("{}?", self.path),
            Some(args) if args.is_empty() && self.bindings.is_empty() => self.path.clone(),
            Some(args) => {
                let mut parts: Vec<String> = args.iter().map(MetaTy::encode).collect();
                parts.extend(self.bindings.iter().map(|(name, ty)| format!("{name}={}", ty.encode())));
                format!("{}({})", self.path, parts.join(","))
            }
        }
    }

    pub fn decode(text: &str) -> Option<MetaBound> {
        if let Some(path) = text.strip_suffix('?') {
            return Some(MetaBound { path: path.to_owned(), args: None, bindings: Vec::new() });
        }
        let Some(inner) = text.strip_suffix(')') else {
            return Some(MetaBound { path: text.to_owned(), args: Some(Vec::new()), bindings: Vec::new() });
        };
        let (path, inner) = inner.split_once('(')?;
        let mut args = Vec::new();
        let mut bindings = Vec::new();
        if !inner.is_empty() {
            for part in split_top_level(inner, ',')? {
                match part.split_once('=') {
                    Some((name, ty)) => bindings.push((name.to_owned(), MetaTy::decode(ty)?)),
                    None => args.push(MetaTy::decode(part)?),
                }
            }
        }
        Some(MetaBound { path: path.to_owned(), args: Some(args), bindings })
    }
}

impl MetaTrait {
    /// Whether the declaration requires `name`: it writes the name and provides
    /// no body for it.
    pub fn requires(&self, name: &str) -> bool {
        self.methods.iter().any(|method| method == name) && !self.provided.iter().any(|method| method == name)
    }
}

/// One `#[macro_export]` macro: the name it is invoked by and the arms it expands
/// with, as the token text a dependent re-reads.
///
/// The body is the arms' tokens *as written*, separators included — the text
/// inside a `macro_rules!` item's braces: `() => { 7 } ; ($e:expr) => { $e + 1 } ;`. It is carried as text rather than as a decoded shape
/// because this compiler's macro reader is the only thing that knows how to read
/// arms, and it reads them out of tokens: an image that decoded them into its own
/// form would be a second reader with a second set of refusals. The consuming
/// crate hands the text back to the same reader, so a macro re-read from an image
/// expands with the same matcher, the same fragments and the same repetition a
/// definition in the defining crate would.
///
/// `$crate` inside the body is left as written. What it resolves to depends on
/// where the macro is *expanded*, and that is the consuming crate's business: it
/// is the crate that names this image's crate in the path it rewrites `$crate`
/// into.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaMacro {
    pub name: String,
    /// The arms' token text, or empty when this build could not read them. An
    /// empty body still names the macro, so a dependent's `use` is told the shape
    /// that stopped it rather than that the name does not exist.
    pub body: String,
}

/// A public re-export: the second path is what the crate itself calls the item,
/// and the first is the path `pub use` gave it. A dependent may spell either.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaReexport {
    pub path: String,
    pub target: String,
}

/// A **macro** a crate re-exported: `pub use alloc::format;` inside a module, or
/// `pub use alloc::concat;` at the crate root, makes a shipped macro a path in
/// this crate's surface — `pub use core::{concat, format_args, stringify};` is
/// anyhow's own `__private` module, which its `bail!` and `anyhow!` expand
/// through.
///
/// It is a record kind of its own rather than a [`MetaReexport`], because a macro
/// is not an item: the path names a name in the macro namespace, and the thing a
/// dependent does with it is *expand* it, not resolve it to a declaration. What
/// crosses is the path and the name of the shipped macro that path expands as —
/// the two differ when the `pub use` renamed it (`pub use alloc::format as fmt;`
/// is `fmt` a dependent writes and `format` the expansion it needs).
///
/// Nothing of the macro itself crosses, and nothing has to: the only re-exports an
/// image records here are of macros a compiler ships (`alloc::format`,
/// `core::format_args`), which every crate this build compiles already has. A
/// crate's re-export of its *own* `macro_rules!` is a different question — the
/// arms would have to travel — and is not this record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaProcMacroReexport {
    /// The path inside this crate the `pub use` gave the macro: `Parser`.
    pub path: String,
    /// The proc-macro crate that declares it: `clap_derive`.
    pub krate: String,
    /// The macro name inside that crate: `Parser`.
    pub name: String,
    /// The dylib file name the declaring crate linked it from:
    /// `libclap_derive-0a1b2c3d4e5f6a7b.so`.
    pub dylib: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaMacroReexport {
    /// The path inside this crate the `pub use` gave the macro, with no crate
    /// name: `__private::format`, or `concat` at the crate root.
    pub path: String,
    /// The shipped macro the path expands as: `format`.
    pub name: String,
}

/// A public re-export of a **whole crate root**: `pub use quote;` gives the
/// dependency's root the path `quote` in this crate's surface, and a dependent
/// that was handed `quote` resolves `dep::quote::Item` to that same crate rather
/// than to a module of `dep`'s own. The record carries the crate's name because
/// that is the only thing a dependent can resolve it by: the root is not a module
/// this image publishes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaReexportCrate {
    pub path: String,
    pub krate: String,
}

/// A generic impl whose self type is its single parameter: `impl<T: ?Sized + B>
/// Tr for T`. A dependent satisfies `X: Tr` from `X: B` through this record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaBlanket {
    pub trait_path: String,
    pub trait_args: Vec<MetaTy>,
    pub bounds: Vec<MetaBound>,
}

/// A generic impl keyed on a container built from its parameters:
/// `impl<T: ToTokens> ToTokens for Option<T>`. Unlike [`MetaBlanket`] its self
/// type is not the parameter itself but a shape over it, and the block's methods
/// are carried as [`MetaTraitMethod`] rows in `MetaIndex::generic_trait_methods`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaGenericImpl {
    /// The trait's public path, exactly as its `trait` record spells it.
    pub trait_path: String,
    /// The type the impl is for, spelled with `param:<pos>` for its parameters:
    /// `Option<param:0>`.
    pub self_ty: MetaTy,
    pub trait_args: Vec<MetaTy>,
    /// The associated types the block binds, by the name it declares them under.
    pub assoc: Vec<(String, MetaTy)>,
    /// Bounds on each parameter of the impl, in declaration order. A parameter
    /// with none is an empty entry, so the outer length is the parameter count.
    pub bounds: Vec<Vec<MetaBound>>,
    /// The callable bound on each parameter, in the same order: `F: FnOnce(..)
    /// -> T` on the `Parser` blanket impl is what lets `F::Output` settle `T`
    /// from a function item's signature.
    pub calls: Vec<Option<MetaCall>>,
}

/// One impl parameter's callable bound: the call trait and its signature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaCall {
    pub kind: String,
    pub params: Vec<MetaTy>,
    pub ret: MetaTy,
}

/// One dependency's decoded index: the items, types and impls a crate may refer
/// to, resolved lazily by name path.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct MetaIndex {
    pub name: String,
    /// The crate's own rows are decoded on demand; nothing else is retained.
    pub touched_items: usize,
    pub fns: Vec<MetaFn>,
    /// The inherent methods and associated functions of the types this image
    /// carries, by the type each hangs from.
    pub methods: Vec<MetaMethod>,
    /// The methods of the `impl`s of traits this image publishes, so a dependent
    /// resolves a call through the impl the dependency already compiled.
    pub trait_methods: Vec<MetaTraitMethod>,
    /// The trait impls themselves: the row an obligation is answered from. The
    /// order is the image's, and a `trait-method` row names its impl by index.
    pub trait_impls: Vec<MetaImpl>,
    /// Types whose crate carries a blanket `PartialEq<T: ?Sized + AsRef<str>>` impl:
    /// comparing the value with text is comparing its `Display` text.
    pub text_eq: Vec<String>,
    /// Generic impls whose self type is their single parameter, by trait and bound.
    pub blanket_impls: Vec<MetaBlanket>,
    /// Generic impls keyed on a container over their parameters; a
    /// `generic-trait-method` row names its impl by index into this list.
    pub generic_impls: Vec<MetaGenericImpl>,
    /// The methods those impls write, with a body in the side file.
    pub generic_trait_methods: Vec<MetaTraitMethod>,
    /// The associated constants of the types this image carries, inherent and
    /// through a carried trait, with the scalar each folded to.
    pub assoc_consts: Vec<MetaAssocConst>,
    pub consts: Vec<MetaConst>,
    pub structs: Vec<MetaStruct>,
    /// The public `type` aliases this image carries: a name in the type
    /// namespace a dependent binds with a `use` and expands where it uses it.
    pub aliases: Vec<MetaAlias>,
    pub modules: Vec<MetaModule>,
    pub traits: Vec<MetaTrait>,
    /// The public items this image withholds, by path, with the shape that
    /// withheld them: a dependent that names one is told which shape, not that
    /// the item is missing.
    pub opaque: Vec<MetaOpaque>,
    /// Why a withheld item was withheld, in the writer's own words, for the one
    /// shape whose reason is not a property of the shape: a generic item whose
    /// body the side file could not carry. `("ident", "a body with a run-time
    /// panic site")` is a sentence no `MetaShape` can say, and a dependent that
    /// quotes only the shape sends its reader to the wrong mechanism.
    pub opaque_why: Vec<(String, String)>,
    /// The `#[macro_export]` macros, by the name a dependent invokes them by,
    /// with their arms' token text.
    pub macros: Vec<MetaMacro>,
    pub reexports: Vec<MetaReexport>,
    /// The macros this crate re-exported out of a shipped crate, by the path the
    /// `pub use` gave each: `pub use alloc::format;` makes `__private::format` a
    /// path a dependent expands.
    pub macro_reexports: Vec<MetaMacroReexport>,
    /// The derives and other macros of a proc-macro crate that this crate
    /// re-exported: `clap`'s `pub use clap_derive::Parser` makes `clap::Parser`
    /// a derive a dependent may write, and a dependent handed only `clap` has no
    /// `--extern clap_derive` of its own.
    pub proc_macro_reexports: Vec<MetaProcMacroReexport>,
    /// The whole crate roots this crate re-exported, by the path the `pub use`
    /// gave each: `pub use quote;` makes `quote` a path in this crate's surface.
    pub reexport_crates: Vec<MetaReexportCrate>,
    /// The file names of the archives *this* crate was linked against, by base
    /// name. A dependent's link line needs them: cargo passes only the direct
    /// dependencies as `--extern`, and rustc gets the rest from the image.
    pub deps: Vec<String>,
}

impl MetaIndex {
    pub fn function(&self, path: &str) -> Option<&MetaFn> {
        self.fns.iter().find(|function| function.path == path)
    }

    /// The methods `path`'s type carries, in the order the crate declares them.
    pub fn methods_of<'a>(&'a self, path: &'a str) -> impl Iterator<Item = &'a MetaMethod> + 'a {
        self.methods.iter().filter(move |method| method.ty == path)
    }

    /// The trait impls the image carries for the type token `self_ty`, in the
    /// order the crate declares them.
    pub fn trait_impls_of<'a>(&'a self, self_ty: &'a str) -> impl Iterator<Item = &'a MetaImpl> + 'a {
        self.trait_impls.iter().filter(move |item| item.self_ty == self_ty)
    }

    /// The trait-impl methods that hang off the type token `self_ty`, in the order
    /// the crate declares them.
    pub fn trait_methods_of<'a>(&'a self, self_ty: &'a str) -> impl Iterator<Item = &'a MetaTraitMethod> + 'a {
        self.trait_methods.iter().filter(move |method| method.self_ty == self_ty)
    }

    /// The generic impl's methods that hang off the spelled self type `self_ty`.
    pub fn generic_trait_methods_of<'a>(&'a self, self_ty: &'a str) -> impl Iterator<Item = &'a MetaTraitMethod> + 'a {
        self.generic_trait_methods.iter().filter(move |method| method.self_ty == self_ty)
    }

    /// The associated constants that hang off the type token `self_ty`, in the
    /// order the crate declares them.
    pub fn assoc_consts_of<'a>(&'a self, self_ty: &'a str) -> impl Iterator<Item = &'a MetaAssocConst> + 'a {
        self.assoc_consts.iter().filter(move |constant| constant.ty == self_ty)
    }

    pub fn constant(&self, path: &str) -> Option<&MetaConst> {
        self.consts.iter().find(|constant| constant.path == path)
    }

    pub fn structure(&self, path: &str) -> Option<&MetaStruct> {
        self.structs.iter().find(|structure| structure.path == path)
    }

    /// The alias `path` names, when the image carries it.
    pub fn alias(&self, path: &str) -> Option<&MetaAlias> {
        self.aliases.iter().find(|alias| alias.path == path)
    }

    pub fn module(&self, path: &str) -> Option<&MetaModule> {
        self.modules.iter().find(|module| module.path == path)
    }

    pub fn trait_item(&self, path: &str) -> Option<&MetaTrait> {
        self.traits.iter().find(|trait_item| trait_item.path == path)
    }

    /// The shape that kept `path` out of the image, if the crate exports it.
    pub fn withheld(&self, path: &str) -> Option<MetaShape> {
        self.opaque.iter().find(|item| item.path == path).map(|item| item.shape)
    }

    /// The writer's own reason for withholding `path`, when it wrote one: the
    /// only shape whose reason is not already the shape's is a generic item whose
    /// side-file body the writer could not carry.
    pub fn withheld_why(&self, path: &str) -> Option<&str> {
        self.opaque_why.iter().find(|(item, _)| item == path).map(|(_, why)| why.as_str())
    }

    pub fn exports_macro(&self, name: &str) -> bool {
        self.macros.iter().any(|mac| mac.name == name)
    }

    /// The arms `path`-rooted macro `name` expands with, when the image carries
    /// them: `Some("")` is a macro the image names and could not carry, which a
    /// dependent is told rather than handed an empty expansion.
    pub fn macro_body(&self, name: &str) -> Option<&str> {
        self.macros.iter().find(|mac| mac.name == name).map(|mac| mac.body.as_str())
    }
}

impl Footprint for MetaIndex {
    fn resident_bytes(&self) -> u64 {
        let rows: u64 = self
            .fns
            .iter()
            .map(|function| 64 + function.path.len() as u64 + function.symbol.len() as u64)
            .sum::<u64>()
            + self
                .methods
                .iter()
                .map(|method| 80 + method.ty.len() as u64 + method.name.len() as u64 + method.symbol.len() as u64)
                .sum::<u64>()
            + self
                .trait_methods
                .iter()
                .map(|method| {
                    96 + method.trait_path.len() as u64
                        + method.self_ty.len() as u64
                        + method.name.len() as u64
                        + method.symbol.len() as u64
                })
                .sum::<u64>()
            + self
                .trait_impls
                .iter()
                .map(|item| {
                    80 + item.trait_path.len() as u64
                        + item.self_ty.len() as u64
                        + item.trait_args.iter().map(|ty| 24 + ty.encode().len() as u64).sum::<u64>()
                        + item.assoc.iter().map(|(name, ty)| 16 + name.len() as u64 + ty.encode().len() as u64).sum::<u64>()
                })
                .sum::<u64>()
            + self
                .consts
                .iter()
                .map(|constant| 64 + constant.path.len() as u64)
                .sum::<u64>()
            + self
                .structs
                .iter()
                .map(|structure| 64 + structure.path.len() as u64)
                .sum::<u64>()
            + self.modules.iter().map(|module| 64 + module.path.len() as u64).sum::<u64>()
            + self
                .traits
                .iter()
                .map(|trait_item| 80 + trait_item.path.len() as u64 + trait_item.methods.iter().map(|name| 32 + name.len() as u64).sum::<u64>())
                .sum::<u64>()
            + self.opaque.iter().map(|item| 72 + item.path.len() as u64).sum::<u64>()
            + self.aliases.iter().map(|alias| 88 + alias.path.len() as u64).sum::<u64>()
            + self.macros.iter().map(|mac| 48 + mac.name.len() as u64 + mac.body.len() as u64).sum::<u64>()
            + self
                .reexports
                .iter()
                .map(|item| 64 + item.path.len() as u64 + item.target.len() as u64)
                .sum::<u64>();
        (self.name.len() as u64 + 64 + self.touched_items as u64 * 48 + rows) as u64
    }
}

/// Read a rustc-format image. The version check comes first and fails by name:
/// a wrong-toolchain image is a diagnostic, never a best-effort decode.
pub fn read_rustc_meta(bytes: &[u8]) -> Result<MetaIndex, MetaError> {
    if bytes.is_empty() {
        return Err(MetaError::Corrupt);
    }
    Err(MetaError::NotBuilt)
}

/// The format this compiler writes for crates it compiled itself.
/// One declaration's own type parameters as the image writes them: `-` for one
/// that declares no default, a default's spelling for one that does, and an empty
/// field for a declaration with none. A `fn` record and both method records use
/// it, so a reader has one list shape to know.
fn encode_type_params(params: &[Option<MetaTy>]) -> String {
    params
        .iter()
        .map(|param| match param {
            None => "-".to_owned(),
            Some(ty) => ty.encode(),
        })
        .collect::<Vec<String>>()
        .join("|")
}

/// [`encode_type_params`]'s reader. An absent or empty field is a declaration
/// with no parameters, which is what an image written before this field existed
/// carries for every method.
fn decode_type_params(field: Option<&str>, line: &str) -> Result<Vec<Option<MetaTy>>, MetaError> {
    match field.unwrap_or("") {
        "" => Ok(Vec::new()),
        text => text
            .split('|')
            .map(|param| match param {
                "-" => Ok(None),
                ty => MetaTy::decode(ty).map(Some).ok_or_else(|| MetaError::Record(line.to_owned())),
            })
            .collect(),
    }
}

fn encode_const_params(params: &[bool]) -> String {
    params.iter().map(|is_const| if *is_const { "+" } else { "-" }).collect()
}

fn decode_const_params(field: Option<&str>, count: usize, line: &str) -> Result<Vec<bool>, MetaError> {
    match field.unwrap_or("") {
        "" => Ok(vec![false; count]),
        text if text.len() == count => text
            .chars()
            .map(|mark| match mark {
                '+' => Ok(true),
                '-' => Ok(false),
                _ => Err(MetaError::Record(line.to_owned())),
            })
            .collect(),
        _ => Err(MetaError::Record(line.to_owned())),
    }
}

pub fn write_meta(index: &MetaIndex) -> Vec<u8> {
    let mut out = String::new();
    out.push_str(MAGIC);
    out.push('\n');
    out.push_str("crate\t");
    out.push_str(&index.name);
    out.push('\n');
    for function in &index.fns {
        out.push_str("fn\t");
        out.push_str(&function.path);
        out.push('\t');
        out.push_str(&function.symbol);
        // The declaration's own parameters, before the signature that names them:
        // `-` is one that declares no default and the rest are the default's own
        // spelling, the same field a `struct` and a `trait` record carry. A
        // function with none writes the field empty.
        out.push('\t');
        out.push_str(&encode_type_params(&function.type_params));
        out.push('\t');
        out.push_str(&encode_const_params(&function.const_params));
        out.push('\t');
        out.push_str(&function.params.iter().map(MetaTy::encode).collect::<Vec<_>>().join(","));
        out.push('\t');
        out.push_str(&function.ret.encode());
        // The safety, last: `safe`/`unsafe` and never empty, so a reader cannot
        // lose it to the trailing-tab trim a record with an empty last field has.
        out.push('\t');
        out.push_str(if function.unsafety { "unsafe" } else { "safe" });
        out.push('\n');
    }
    for method in &index.methods {
        out.push_str("method\t");
        out.push_str(&method.ty);
        out.push('\t');
        out.push_str(&method.name);
        out.push('\t');
        out.push_str(&method.symbol);
        out.push('\t');
        out.push_str(&encode_type_params(&method.type_params));
        out.push('\t');
        out.push_str(method.receiver.encode());
        out.push('\t');
        out.push_str(&method.params.iter().map(MetaTy::encode).collect::<Vec<_>>().join(","));
        out.push('\t');
        out.push_str(&method.ret.encode());
        out.push('\t');
        out.push_str(if method.unsafety { "unsafe" } else { "safe" });
        out.push('\t');
        let groups: Vec<String> = method
            .bounds
            .iter()
            .map(|list| list.iter().map(MetaBound::encode).collect::<Vec<_>>().join("|"))
            .collect();
        out.push_str(&groups.join(";"));
        out.push('\t');
        let calls: Vec<String> = method
            .calls
            .iter()
            .map(|call| match call {
                None => "-".to_owned(),
                Some(call) => format!(
                    "{}:{}",
                    call.kind,
                    MetaTy::FnPtr { params: call.params.clone(), ret: Box::new(call.ret.clone()), unsafety: false }.encode()
                ),
            })
            .collect();
        out.push_str(&calls.join(";"));
        out.push('\n');
    }
    for item in &index.trait_impls {
        out.push_str("trait-impl\t");
        out.push_str(&item.trait_path);
        out.push('\t');
        out.push_str(&item.self_ty);
        out.push('\t');
        out.push_str(&item.trait_args.iter().map(MetaTy::encode).collect::<Vec<_>>().join("|"));
        out.push('\t');
        out.push_str(
            &item
                .assoc
                .iter()
                .map(|(name, ty)| format!("{name}={}", ty.encode()))
                .collect::<Vec<_>>()
                .join("|"),
        );
        out.push('\n');
    }
    for self_ty in &index.text_eq {
        out.push_str("text-eq\t");
        out.push_str(self_ty);
        out.push('\n');
    }
    for blanket in &index.blanket_impls {
        out.push_str("blanket\t");
        out.push_str(&blanket.trait_path);
        out.push('\t');
        out.push_str(&blanket.trait_args.iter().map(MetaTy::encode).collect::<Vec<_>>().join("|"));
        out.push('\t');
        out.push_str(&blanket.bounds.iter().map(MetaBound::encode).collect::<Vec<_>>().join("|"));
        out.push('\n');
    }
    for item in &index.generic_impls {
        out.push_str("generic-impl\t");
        out.push_str(&item.trait_path);
        out.push('\t');
        out.push_str(&item.self_ty.encode());
        out.push('\t');
        out.push_str(&item.trait_args.iter().map(MetaTy::encode).collect::<Vec<_>>().join("|"));
        out.push('\t');
        out.push_str(
            &item
                .assoc
                .iter()
                .map(|(name, ty)| format!("{name}={}", ty.encode()))
                .collect::<Vec<_>>()
                .join("|"),
        );
        out.push('\t');
        let groups: Vec<String> = item
            .bounds
            .iter()
            .map(|list| {
                let encoded = list.iter().map(MetaBound::encode).collect::<Vec<_>>().join("|");
                if encoded.is_empty() { "-".to_owned() } else { encoded }
            })
            .collect();
        out.push_str(&groups.join(";"));
        out.push('\t');
        let calls: Vec<String> = item
            .calls
            .iter()
            .map(|call| match call {
                None => "-".to_owned(),
                Some(call) => format!(
                    "{}:{}",
                    call.kind,
                    MetaTy::FnPtr { params: call.params.clone(), ret: Box::new(call.ret.clone()), unsafety: false }.encode()
                ),
            })
            .collect();
        out.push_str(&calls.join(";"));
        out.push('\n');
    }
    for method in &index.generic_trait_methods {
        out.push_str("generic-trait-method\t");
        out.push_str(&match method.impl_ix {
            Some(at) => at.to_string(),
            None => "-".to_owned(),
        });
        out.push('\t');
        out.push_str(&method.trait_path);
        out.push('\t');
        out.push_str(&method.self_ty);
        out.push('\t');
        out.push_str(&method.name);
        out.push('\t');
        out.push_str(&method.symbol);
        out.push('\t');
        out.push_str(&encode_type_params(&method.type_params));
        out.push('\t');
        out.push_str(method.receiver.encode());
        out.push('\t');
        out.push_str(&method.params.iter().map(MetaTy::encode).collect::<Vec<_>>().join(","));
        out.push('\t');
        out.push_str(&method.ret.encode());
        out.push('\t');
        out.push_str(if method.unsafety { "unsafe" } else { "safe" });
        out.push('\n');
    }

    for method in &index.trait_methods {
        out.push_str("trait-method\t");
        // The impl record this method belongs to, by index. `-` is a method whose
        // impl the image did not carry: still answerable by trait and self type.
        out.push_str(&match method.impl_ix {
            Some(at) => at.to_string(),
            None => "-".to_owned(),
        });
        out.push('\t');
        out.push_str(&method.trait_path);
        out.push('\t');
        out.push_str(&method.self_ty);
        out.push('\t');
        out.push_str(&method.name);
        out.push('\t');
        out.push_str(&method.symbol);
        out.push('\t');
        out.push_str(&encode_type_params(&method.type_params));
        out.push('\t');
        out.push_str(method.receiver.encode());
        out.push('\t');
        out.push_str(&method.params.iter().map(MetaTy::encode).collect::<Vec<_>>().join(","));
        out.push('\t');
        out.push_str(&method.ret.encode());
        out.push('\t');
        out.push_str(if method.unsafety { "unsafe" } else { "safe" });
        out.push('\t');
        out.push_str(if method.sized_self { "sized" } else { "any" });
        out.push('\n');
    }
    for constant in &index.assoc_consts {
        out.push_str("assoc-const\t");
        out.push_str(&constant.ty);
        out.push('\t');
        out.push_str(constant.trait_path.as_deref().unwrap_or("-"));
        out.push('\t');
        out.push_str(&constant.name);
        out.push('\t');
        out.push_str(&constant.value_ty.encode());
        out.push('\t');
        out.push_str(&constant.value.encode());
        out.push('\n');
    }
    for constant in &index.consts {
        out.push_str("const\t");
        out.push_str(&constant.path);
        out.push('\t');
        out.push_str(&constant.ty.encode());
        out.push('\t');
        out.push_str(&constant.value.encode());
        out.push('\n');
    }
    for name in &index.deps {
        out.push_str("link\t");
        out.push_str(name);
        out.push('\n');
    }
    for structure in &index.structs {
        out.push_str(match structure.kind {
            MetaKind::Struct => "struct\t",
            MetaKind::Enum => "enum\t",
            MetaKind::Union => "union\t",
        });
        out.push_str(&structure.path);
        // The symbol is a record field of its own, ahead of the variants: a symbol
        // is `[A-Za-z0-9_]`, so it can never be read as a variant record.
        out.push('\t');
        out.push_str(&structure.symbol);
        // The parameters, ahead of the variants: `-` is one that declares no
        // default and the rest are the default's own spelling, the same encoding
        // the `trait` record uses. Empty is `""`, not a trailing field.
        out.push('\t');
        out.push_str(&structure.params.iter().map(MetaParam::encode).collect::<Vec<String>>().join("|"));
        // The layout attributes, ahead of the variants: `-` for a type that wrote
        // no `#[repr]`, else `c`, `t`, `a16` joined by `.`. A dependent builds the
        // type's layout from these, and a v12 record has no field here — its first
        // variant is what a v13 reader would take for one.
        out.push('\t');
        out.push_str(&structure.repr.encode());
        // Whether a dependent may build or exhaustively match it, ahead of the
        // variants for the same reason: `x` for a `#[non_exhaustive]` declaration,
        // `-` for one that is not.
        out.push('\t');
        out.push_str(if structure.non_exhaustive { "x" } else { "-" });
        for variant in &structure.variants {
            out.push('\t');
            out.push_str(&variant.name);
            // The tag value, before the brackets: `A=7`, `B=8(u8)`. An `=` cannot
            // appear in a variant name, and the fields' own `=` are inside the
            // brackets, so the name ends at the first `=`.
            out.push('=');
            out.push_str(&variant.discriminant.to_string());
            if variant.tuple {
                out.push('(');
            } else if variant.named || structure.kind.braces() {
                out.push('{');
            }
            // `+name=type|-name=type`: the three separators are outside the type
            // grammar (`[T;N]`, `a::B`, `Vec<T>`), so a field record can never be
            // split inside a type.
            let fields: Vec<String> = variant
                .fields
                .iter()
                .map(|field| {
                    format!(
                        "{}{}={}",
                        if field.public { '+' } else { '-' },
                        field.name,
                        field.ty.encode()
                    )
                })
                .collect();
            out.push_str(&fields.join("|"));
            if variant.tuple {
                out.push(')');
            } else if variant.named || structure.kind.braces() {
                out.push('}');
            }
        }
        out.push('\n');
    }
    for alias in &index.aliases {
        out.push_str("alias\t");
        out.push_str(&alias.path);
        // The parameters, ahead of the right-hand side, in the encoding the
        // `struct` and `trait` records use: `-` is one that declares no default,
        // and the rest are the default's own spelling.
        out.push('\t');
        out.push_str(
            &alias
                .params
                .iter()
                .map(|param| match param {
                    None => "-".to_owned(),
                    Some(ty) => ty.encode(),
                })
                .collect::<Vec<String>>()
                .join("|"),
        );
        out.push('\t');
        out.push_str(&alias.rhs.encode());
        out.push('\n');
    }
    // The paths a dependent can pass *through*, before the items that live at
    // them: a reader may build its module tree from these alone.
    for module in &index.modules {
        out.push_str("mod\t");
        out.push_str(&module.path);
        out.push('\n');
    }
    for trait_item in &index.traits {
        out.push_str("trait\t");
        out.push_str(&trait_item.path);
        // The parameters, before the names a dependent judges an `impl` by:
        // `-` is one that declares no default, and the rest are the default's
        // own spelling, so a use that omits the argument gets the type rustc
        // would have substituted.
        out.push('\t');
        out.push_str(&trait_item.params.iter().map(MetaParam::encode).collect::<Vec<String>>().join("|"));
        // `name|name`: a method name is an identifier, so `|` cannot appear in
        // one. An empty list is written as an empty field, not as a trailing one.
        // Five fields after the parameters: the methods, the provided subset of
        // them, the associated types, and whether the declaration was read whole.
        out.push('\t');
        out.push_str(&trait_item.methods.join("|"));
        out.push('\t');
        out.push_str(&trait_item.provided.join("|"));
        out.push('\t');
        out.push_str(&trait_item.assoc_types.join("|"));
        out.push('\t');
        out.push_str(if trait_item.whole { "whole" } else { "partial" });
        // The bounds written after the colon, then the marker bounds by name: the
        // two facts an `impl` of this trait in a dependent is now held to. A
        // bound's own encoding holds no `|`, so the list separator is safe.
        out.push('\t');
        out.push_str(&trait_item.supertraits.iter().map(MetaBound::encode).collect::<Vec<_>>().join("|"));
        out.push('\t');
        out.push_str(&trait_item.markers.join("|"));
        // The associated constants the declaration names, then the supertrait
        // bounds it wrote at a path no dependent can name: the two member facts an
        // `impl` of this trait in a dependent owes (`E0046`) or can never meet
        // (`E0277`). A constant's own encoding holds no `|`, so the separator is
        // safe in both lists.
        out.push('\t');
        out.push_str(&trait_item.assoc_consts.iter().map(MetaTraitConst::encode).collect::<Vec<_>>().join("|"));
        out.push('\t');
        out.push_str(&trait_item.private_supertraits.join("|"));
        // The safety, never empty: the fact an `impl` of this trait is held to,
        // and the one an `unsafe impl` of it is exempt for.
        out.push('\t');
        out.push_str(if trait_item.unsafety { "unsafe" } else { "safe" });
        // The bounds on each associated type, aligned with `assoc_types`: groups
        // separated by `;`, bounds within a group by `|`. A bound's own encoding
        // holds neither separator.
        out.push('\t');
        out.push_str(
            &trait_item
                .assoc_bounds
                .iter()
                .map(|bounds| bounds.iter().map(MetaBound::encode).collect::<Vec<_>>().join("|"))
                .collect::<Vec<_>>()
                .join(";"),
        );
        out.push('\n');
    }
    for item in &index.opaque {
        out.push_str("withheld\t");
        out.push_str(&item.path);
        out.push('\t');
        out.push_str(item.shape.encode());
        out.push('\n');
    }
    for (path, why) in &index.opaque_why {
        out.push_str("withheld-why\t");
        out.push_str(path);
        out.push('\t');
        out.push_str(&why.replace('\t', " ").replace('\n', " "));
        out.push('\n');
    }
    for mac in &index.macros {
        out.push_str("macro\t");
        out.push_str(&mac.name);
        out.push('\t');
        // The arms are token text, so they carry whatever a source may — a tab
        // between tokens, a newline inside a string literal, the backslashes of
        // that literal's escapes. The record separators are `\t` and `\n`, so
        // those three characters and the escape character itself are escaped;
        // nothing else is, so the text below is the source's own spelling.
        escape_into(&mac.body, &mut out);
        out.push('\n');
    }
    for item in &index.reexports {
        out.push_str("reexport\t");
        out.push_str(&item.path);
        out.push('\t');
        out.push_str(&item.target);
        out.push('\n');
    }
    for item in &index.proc_macro_reexports {
        out.push_str("proc-macro-reexport\t");
        out.push_str(&item.path);
        out.push('\t');
        out.push_str(&item.krate);
        out.push('\t');
        out.push_str(&item.name);
        out.push('\t');
        out.push_str(&item.dylib);
        out.push('\n');
    }
    for item in &index.macro_reexports {
        out.push_str("macro-reexport\t");
        out.push_str(&item.path);
        out.push('\t');
        out.push_str(&item.name);
        out.push('\n');
    }
    for item in &index.reexport_crates {
        out.push_str("reexport-crate\t");
        out.push_str(&item.path);
        out.push('\t');
        out.push_str(&item.krate);
        out.push('\n');
    }
    out.into_bytes()
}

pub fn read_meta(bytes: &[u8]) -> Result<MetaIndex, MetaError> {
    // rustc's image starts with its own magic (`rust\0…`, not UTF-8). Checked
    // before decoding so its refusal names the format rather than "corrupt".
    if bytes.is_empty() {
        return Err(MetaError::Corrupt);
    }
    if bytes.starts_with(b"rust") {
        return Err(MetaError::NotBuilt);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| MetaError::Corrupt)?;
    let mut lines = text.split('\n');
    let magic = lines.next().ok_or(MetaError::Corrupt)?;
    if magic != MAGIC {
        // rustc's image is a format this build does not read; an earlier version
        // of ours is refused by the version it names (cargo fingerprints on the
        // compiler's `-vV`, so a stale dependency is a rebuild, not a mystery);
        // anything else is not an image at all.
        return Err(match () {
            _ if bytes.starts_with(b"rust") => MetaError::NotBuilt,
            _ if magic.starts_with("BUSTYMETA") => MetaError::Version { found: magic.to_owned() },
            _ => MetaError::Corrupt,
        });
    }
    let mut index = MetaIndex::default();
    for line in lines {
        let line = line.trim_end();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split('\t');
        match parts.next() {
            Some("crate") => {
                index.name = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?.to_owned();
            }
            Some("fn") => {
                let path = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let symbol = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                // The declaration's parameters. Absent and empty are one record: a
                // function with none writes the field empty.
                let type_params = match parts.next().unwrap_or("") {
                    "" => Vec::new(),
                    text => text
                        .split('|')
                        .map(|param| match param {
                            "-" => Ok(None),
                            ty => MetaTy::decode(ty).map(Some).ok_or(MetaError::Record(line.to_owned())),
                        })
                        .collect::<Result<Vec<Option<MetaTy>>, MetaError>>()?,
                };
                let const_params = decode_const_params(parts.next(), type_params.len(), line)?;
                let params = parts.next().unwrap_or("");
                let ret = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let params = match params.is_empty() {
                    true => Vec::new(),
                    false => decode_ty_list(params).ok_or_else(|| MetaError::Record(line.to_owned()))?,
                };
                index.fns.push(MetaFn {
                    path: path.to_owned(),
                    symbol: symbol.to_owned(),
                    type_params,
                    const_params,
                    params,
                    ret: MetaTy::decode(ret).ok_or_else(|| MetaError::Record(line.to_owned()))?,
                    unsafety: read_safety(parts.next(), line)?,
                });
            }
            Some("method") => {
                let ty = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let name = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let symbol = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let type_params = decode_type_params(parts.next(), line)?;
                let receiver = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let params = parts.next().unwrap_or("");
                let ret = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let params = match params.is_empty() {
                    true => Vec::new(),
                    false => decode_ty_list(params).ok_or_else(|| MetaError::Record(line.to_owned()))?,
                };
                let unsafety = read_safety(parts.next(), line)?;
                let bounds = match parts.next().unwrap_or("") {
                    "" => Vec::new(),
                    text => text
                        .split(';')
                        .map(|group| {
                            if group.is_empty() {
                                return Ok(Vec::new());
                            }
                            group
                                .split('|')
                                .map(|bound| MetaBound::decode(bound).ok_or_else(|| MetaError::Record(line.to_owned())))
                                .collect::<Result<Vec<_>, _>>()
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                };
                let calls = match parts.next().unwrap_or("") {
                    "" => Vec::new(),
                    text => text
                        .split(';')
                        .map(|entry| {
                            if entry == "-" {
                                return Ok(None);
                            }
                            let (kind, sig) = entry.split_once(':').ok_or_else(|| MetaError::Record(line.to_owned()))?;
                            match MetaTy::decode(sig) {
                                Some(MetaTy::FnPtr { params, ret, .. }) => {
                                    Ok(Some(MetaCall { kind: kind.to_owned(), params, ret: *ret }))
                                }
                                _ => Err(MetaError::Record(line.to_owned())),
                            }
                        })
                        .collect::<Result<Vec<_>, MetaError>>()?,
                };
                index.methods.push(MetaMethod {
                    ty: ty.to_owned(),
                    name: name.to_owned(),
                    symbol: symbol.to_owned(),
                    type_params,
                    bounds,
                    calls,
                    receiver: MetaReceiver::decode(receiver).ok_or_else(|| MetaError::Record(line.to_owned()))?,
                    params,
                    ret: MetaTy::decode(ret).ok_or_else(|| MetaError::Record(line.to_owned()))?,
                    unsafety,
                });
            }
            Some("assoc-const") => {
                let ty = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let trait_path = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let name = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let value_ty = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let value = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                index.assoc_consts.push(MetaAssocConst {
                    ty: ty.to_owned(),
                    trait_path: match trait_path {
                        "-" => None,
                        path => Some(path.to_owned()),
                    },
                    name: name.to_owned(),
                    value_ty: MetaTy::decode(value_ty).ok_or_else(|| MetaError::Record(line.to_owned()))?,
                    value: MetaConstVal::decode(value).ok_or_else(|| MetaError::Record(line.to_owned()))?,
                });
            }
            Some("trait-impl") => {
                let trait_path = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let self_ty = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let trait_args = match parts.next().unwrap_or("") {
                    "" => Vec::new(),
                    text => text
                        .split('|')
                        .map(|arg| MetaTy::decode(arg).ok_or_else(|| MetaError::Record(line.to_owned())))
                        .collect::<Result<Vec<_>, _>>()?,
                };
                let assoc = match parts.next().unwrap_or("") {
                    "" => Vec::new(),
                    text => text
                        .split('|')
                        .map(|binding| match binding.split_once('=') {
                            Some((name, ty)) => MetaTy::decode(ty)
                                .map(|ty| (name.to_owned(), ty))
                                .ok_or_else(|| MetaError::Record(line.to_owned())),
                            None => Err(MetaError::Record(line.to_owned())),
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                };
                index.trait_impls.push(MetaImpl { trait_path: trait_path.to_owned(), self_ty: self_ty.to_owned(), trait_args, assoc });
            }
            Some("text-eq") => {
                let self_ty = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                index.text_eq.push(self_ty.to_owned());
            }
            Some("blanket") => {
                let trait_path = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let trait_args = match parts.next().unwrap_or("") {
                    "" => Vec::new(),
                    text => text
                        .split('|')
                        .map(|arg| MetaTy::decode(arg).ok_or_else(|| MetaError::Record(line.to_owned())))
                        .collect::<Result<Vec<_>, _>>()?,
                };
                let bounds = match parts.next().unwrap_or("") {
                    "" => Vec::new(),
                    text => text
                        .split('|')
                        .map(|bound| MetaBound::decode(bound).ok_or_else(|| MetaError::Record(line.to_owned())))
                        .collect::<Result<Vec<_>, _>>()?,
                };
                index.blanket_impls.push(MetaBlanket { trait_path: trait_path.to_owned(), trait_args, bounds });
            }
            Some("generic-impl") => {
                let trait_path = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let self_ty = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let trait_args = match parts.next().unwrap_or("") {
                    "" => Vec::new(),
                    text => text
                        .split('|')
                        .map(|arg| MetaTy::decode(arg).ok_or_else(|| MetaError::Record(line.to_owned())))
                        .collect::<Result<Vec<_>, _>>()?,
                };
                let assoc = match parts.next().unwrap_or("") {
                    "" => Vec::new(),
                    text => text
                        .split('|')
                        .map(|binding| match binding.split_once('=') {
                            Some((name, ty)) => MetaTy::decode(ty)
                                .map(|ty| (name.to_owned(), ty))
                                .ok_or_else(|| MetaError::Record(line.to_owned())),
                            None => Err(MetaError::Record(line.to_owned())),
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                };
                let bounds = match parts.next().unwrap_or("") {
                    "" => Vec::new(),
                    text => text
                        .split(';')
                        .map(|list| match list {
                            "" | "-" => Ok(Vec::new()),
                            text => text
                                .split('|')
                                .map(|bound| MetaBound::decode(bound).ok_or_else(|| MetaError::Record(line.to_owned())))
                                .collect::<Result<Vec<_>, _>>(),
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                };
                let calls = match parts.next().unwrap_or("") {
                    "" => Vec::new(),
                    text => text
                        .split(';')
                        .map(|entry| {
                            if entry == "-" {
                                return Ok(None);
                            }
                            let (kind, sig) = entry.split_once(':').ok_or_else(|| MetaError::Record(line.to_owned()))?;
                            match MetaTy::decode(sig) {
                                Some(MetaTy::FnPtr { params, ret, .. }) => {
                                    Ok(Some(MetaCall { kind: kind.to_owned(), params, ret: *ret }))
                                }
                                _ => Err(MetaError::Record(line.to_owned())),
                            }
                        })
                        .collect::<Result<Vec<_>, MetaError>>()?,
                };
                index.generic_impls.push(MetaGenericImpl {
                    trait_path: trait_path.to_owned(),
                    self_ty: MetaTy::decode(self_ty).ok_or_else(|| MetaError::Record(line.to_owned()))?,
                    trait_args,
                    assoc,
                    bounds,
                    calls,
                });
            }
            Some("generic-trait-method") => {
                let impl_ix = match parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))? {
                    "-" => None,
                    text => Some(text.parse::<usize>().map_err(|_| MetaError::Record(line.to_owned()))?),
                };
                let trait_path = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let self_ty = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let name = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let symbol = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let type_params = decode_type_params(parts.next(), line)?;
                let receiver = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let params = match parts.next().unwrap_or("") {
                    "" => Vec::new(),
                    text => decode_ty_list(text).ok_or_else(|| MetaError::Record(line.to_owned()))?,
                };
                let ret = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                index.generic_trait_methods.push(MetaTraitMethod {
                    impl_ix,
                    trait_path: trait_path.to_owned(),
                    self_ty: self_ty.to_owned(),
                    name: name.to_owned(),
                    symbol: symbol.to_owned(),
                    type_params,
                    receiver: MetaReceiver::decode(receiver).ok_or_else(|| MetaError::Record(line.to_owned()))?,
                    params,
                    ret: MetaTy::decode(ret).ok_or_else(|| MetaError::Record(line.to_owned()))?,
                    unsafety: read_safety(parts.next(), line)?,
                    sized_self: false,
                });
            }
            Some("trait-method") => {
                let impl_ix = match parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))? {
                    "-" => None,
                    text => Some(text.parse::<usize>().map_err(|_| MetaError::Record(line.to_owned()))?),
                };
                let trait_path = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let self_ty = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let name = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let symbol = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let type_params = decode_type_params(parts.next(), line)?;
                let receiver = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let params = parts.next().unwrap_or("");
                let ret = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let params = match params.is_empty() {
                    true => Vec::new(),
                    false => decode_ty_list(params).ok_or_else(|| MetaError::Record(line.to_owned()))?,
                };
                index.trait_methods.push(MetaTraitMethod {
                    impl_ix,
                    trait_path: trait_path.to_owned(),
                    self_ty: self_ty.to_owned(),
                    name: name.to_owned(),
                    symbol: symbol.to_owned(),
                    type_params,
                    receiver: MetaReceiver::decode(receiver).ok_or_else(|| MetaError::Record(line.to_owned()))?,
                    params,
                    ret: MetaTy::decode(ret).ok_or_else(|| MetaError::Record(line.to_owned()))?,
                    unsafety: read_safety(parts.next(), line)?,
                    // The last token: `sized` for a `where Self: Sized` method, `any`
                    // otherwise. A row written before this token existed reads as
                    // `any`, which is what every method a `dyn` value carries is.
                    sized_self: match parts.next() {
                        Some("sized") => true,
                        Some("any") | None => false,
                        Some(_) => return Err(MetaError::Record(line.to_owned())),
                    },
                });
            }
            Some("const") => {
                let path = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let ty = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let value = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                index.consts.push(MetaConst {
                    path: path.to_owned(),
                    ty: MetaTy::decode(ty).ok_or_else(|| MetaError::Record(line.to_owned()))?,
                    value: MetaConstVal::decode(value).ok_or_else(|| MetaError::Record(line.to_owned()))?,
                });
            }
            Some("link") => {
                index.deps.push(parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?.to_owned());
            }
            Some("mod") => {
                let path = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                index.modules.push(MetaModule { path: path.to_owned() });
            }
            Some("trait") => {
                let path = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                // A trait with no methods writes the field empty, and the line's
                // trailing tab is trimmed with the newline — so an absent field and
                // an empty one are the same record.
                let list = |field: Option<&str>| match field.unwrap_or("") {
                    "" => Vec::new(),
                    text => text.split('|').map(str::to_owned).collect(),
                };
                let params = match parts.next().unwrap_or("") {
                    "" => Vec::new(),
                    text => text
                        .split('|')
                        .map(|param| MetaParam::decode(param).ok_or_else(|| MetaError::Record(line.to_owned())))
                        .collect::<Result<Vec<MetaParam>, MetaError>>()?,
                };
                let methods = list(parts.next());
                let provided = list(parts.next());
                let assoc_types = list(parts.next());
                let whole = match parts.next().unwrap_or("whole") {
                    "whole" => true,
                    "partial" => false,
                    _ => return Err(MetaError::Record(line.to_owned())),
                };
                // The bounds after the colon. A v13 record always writes both
                // fields, so an absent one is a record this reader cannot answer
                // for rather than a trait that promised nothing.
                let supertraits = match parts.next() {
                    Some("") | None => Vec::new(),
                    Some(text) => text
                        .split('|')
                        .map(|bound| MetaBound::decode(bound).ok_or_else(|| MetaError::Record(line.to_owned())))
                        .collect::<Result<Vec<_>, _>>()?,
                };
                let markers = list(parts.next());
                let assoc_consts = match parts.next() {
                    Some("") | None => Vec::new(),
                    Some(text) => text
                        .split('|')
                        .map(|constant| MetaTraitConst::decode(constant).ok_or_else(|| MetaError::Record(line.to_owned())))
                        .collect::<Result<Vec<_>, _>>()?,
                };
                let private_supertraits = list(parts.next());
                let unsafety = read_safety(parts.next(), line)?;
                let assoc_bounds = match parts.next().unwrap_or("") {
                    "" => Vec::new(),
                    text => text
                        .split(';')
                        .map(|group| match group {
                            "" => Ok(Vec::new()),
                            group => group
                                .split('|')
                                .map(|bound| MetaBound::decode(bound).ok_or_else(|| MetaError::Record(line.to_owned())))
                                .collect::<Result<Vec<_>, _>>(),
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                };
                index.traits.push(MetaTrait {
                    path: path.to_owned(),
                    params,
                    methods,
                    provided,
                    assoc_types,
                    assoc_bounds,
                    supertraits,
                    markers,
                    whole,
                    unsafety,
                    assoc_consts,
                    private_supertraits,
                });
            }
            Some("withheld") => {
                let path = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let shape = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                index.opaque.push(MetaOpaque {
                    path: path.to_owned(),
                    // An unknown shape is a record this reader cannot answer for:
                    // the dependent's refusal has to name the shape, so guessing
                    // one would be a sentence about something else.
                    shape: MetaShape::decode(shape).ok_or_else(|| MetaError::Record(line.to_owned()))?,
                });
            }
            // The writer's own reason for a withholding, beside the shape. Absent
            // is a withheld item whose reason the shape already says.
            Some("withheld-why") => {
                let path = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let why = parts.next().unwrap_or("").to_owned();
                index.opaque_why.push((path.to_owned(), why));
            }
            Some("alias") => {
                let path = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let params = match parts.next().unwrap_or("") {
                    "" => Vec::new(),
                    text => text
                        .split('|')
                        .map(|param| match param {
                            "-" => Some(None),
                            spelling => MetaTy::decode(spelling).map(Some),
                        })
                        .collect::<Option<Vec<Option<MetaTy>>>>()
                        .ok_or_else(|| MetaError::Record(line.to_owned()))?,
                };
                let rhs = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                index.aliases.push(MetaAlias {
                    path: path.to_owned(),
                    params,
                    rhs: MetaTy::decode(rhs).ok_or_else(|| MetaError::Record(line.to_owned()))?,
                });
            }
            Some("macro") => {
                let name = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let body = parts.next().unwrap_or("");
                index.macros.push(MetaMacro { name: name.to_owned(), body: unescape(body) });
            }
            Some("reexport") => {
                let path = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let target = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                index.reexports.push(MetaReexport { path: path.to_owned(), target: target.to_owned() });
            }
            Some("proc-macro-reexport") => {
                let path = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let krate = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let name = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let dylib = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                index.proc_macro_reexports.push(MetaProcMacroReexport {
                    path: path.to_owned(),
                    krate: krate.to_owned(),
                    name: name.to_owned(),
                    dylib: dylib.to_owned(),
                });
            }
            Some("macro-reexport") => {
                let path = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let name = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                index.macro_reexports.push(MetaMacroReexport { path: path.to_owned(), name: name.to_owned() });
            }
            Some("reexport-crate") => {
                let path = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let krate = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                index.reexport_crates.push(MetaReexportCrate { path: path.to_owned(), krate: krate.to_owned() });
            }
            Some(kind @ ("struct" | "enum" | "union")) => {
                let path = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let symbol = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let params = match parts.next().unwrap_or("") {
                    "" => Vec::new(),
                    text => text
                        .split('|')
                        .map(MetaParam::decode)
                        .collect::<Option<Vec<MetaParam>>>()
                        .ok_or_else(|| MetaError::Record(line.to_owned()))?,
                };
                let repr = parts
                    .next()
                    .and_then(MetaRepr::decode)
                    .ok_or_else(|| MetaError::Record(line.to_owned()))?;
                // `x` for a `#[non_exhaustive]` declaration and `-` for one that is
                // not: a record whose field is neither is one this reader cannot
                // answer for, because reading it as "constructible" is the wrong
                // acceptance this field exists to end.
                let non_exhaustive = match parts.next() {
                    Some("x") => true,
                    Some("-") => false,
                    _ => return Err(MetaError::Record(line.to_owned())),
                };
                let mut structure = MetaStruct {
                    path: path.to_owned(),
                    symbol: symbol.to_owned(),
                    params,
                    repr,
                    non_exhaustive,
                    kind: match kind {
                        "struct" => MetaKind::Struct,
                        "enum" => MetaKind::Enum,
                        _ => MetaKind::Union,
                    },
                    variants: Vec::new(),
                };
                for variant in parts {
                    structure
                        .variants
                        .push(read_variant(variant).ok_or_else(|| MetaError::Record(line.to_owned()))?);
                }
                index.structs.push(structure);
            }
            // A record kind a later writer adds: refused by name, never skipped,
            // because skipping one would compile a crate against a surface the
            // image says it has.
            Some(_) => return Err(MetaError::Record(line.to_owned())),
            None => {}
        }
    }
    Ok(index)
}

/// Append `text` to `out` with the record separators and the escape character
/// itself escaped, so one record is still one line.
fn escape_into(text: &str, out: &mut String) {
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
}

/// The text one [`escape_into`] wrote. An escape this reader does not know is
/// kept as written rather than dropped: the text is token text, and a `\q` in it
/// is a macro's own spacing, not a record this reader has to answer for.
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// The safety field a `fn`, `method`, `trait-method` or `trait` record ends with.
/// `safe` and `unsafe` are the only two spellings, and anything else is a record
/// this reader cannot answer for: a call — or an `impl` — the image does not say
/// is unsafe must not be taken as one that is safe by accident.
fn read_safety(field: Option<&str>, line: &str) -> Result<bool, MetaError> {
    match field {
        Some("safe") => Ok(false),
        Some("unsafe") => Ok(true),
        _ => Err(MetaError::Record(line.to_owned())),
    }
}

fn read_variant(text: &str) -> Option<MetaVariant> {
    // The name runs to the first bracket, whichever it is; the bracket chooses the
    // shape and the body runs to the matching close. A field *type* may contain a
    // `(`, so only the first bracket at the top level decides.
    let brace = text.find('{');
    let paren = text.find('(');
    let (open, close, tuple, named) = match (brace, paren) {
        (Some(b), Some(p)) if p < b => (p, ')', true, false),
        (Some(b), _) => (b, '}', false, true),
        (None, Some(p)) => (p, ')', true, false),
        (None, None) => (text.len(), '\0', false, false),
    };
    // Every variant record carries its tag value: `A=7`, `B=8(u8)`. A record
    // without one is a shape this reader does not know — v13 writes it for every
    // variant, so its absence is not a variant whose value can be guessed from its
    // position.
    let (name, discriminant) = text[..open].rsplit_once('=')?;
    let discriminant = discriminant.parse::<i128>().ok()?;
    if open == text.len() {
        return Some(MetaVariant { name: name.to_owned(), tuple: false, named: false, fields: Vec::new(), discriminant });
    }
    let body = text.get(open + 1..text.len().checked_sub(1)?)?;
    if !text.ends_with(close) {
        return None;
    }
    let mut variant = MetaVariant { name: name.to_owned(), tuple, named, fields: Vec::new(), discriminant };
    if body.is_empty() {
        return Some(variant);
    }
    for field in body.split('|') {
        let (vis, rest) = match field.split_at_checked(1)? {
            ("+", rest) => (true, rest),
            ("-", rest) => (false, rest),
            _ => return None,
        };
        let (field_name, ty) = rest.split_once('=')?;
        variant.fields.push(MetaField {
            name: field_name.to_owned(),
            ty: MetaTy::decode(ty)?,
            public: vis,
        });
    }
    Some(variant)
}

// -------------------------------------------------------------- the body file

/// The magic of the **side body file**, which is a different format from the image
/// and lives beside it (`lib<stem>.bmeta` next to `lib<stem>.rmeta`).
///
/// A body is not a record the image carries, and the reason is the one the 10x
/// peak-memory block gives: an image is read by **every** dependent that links the
/// crate, so a body in the image is paid for by dependents that never instantiate
/// it. A side file is read only when a crate instantiates a template it names, so a
/// crate with a hundred generic items costs nothing until one of them is called.
///
/// The format is a symbolic body: types are [`MetaTy`] (`param:<pos>` for one the
/// declaration's own parameters fill), places are local indices, and the only
/// statements this version spells are a whole-local move or copy, a call to a
/// method a **declared bound** promised, and a return of one local. Everything
/// else is `withheld` **by name and by reason** — never silently dropped, because a
/// body that lost a statement would compile a shorter function than the library
/// wrote and print something rustc does not.
///
/// `BUSTYBODY2` added the `bound` operation: `x.m()` where `x: T: A` calls a row of
/// `A`'s declaration rather than any body an `impl` emitted, so the row is named by
/// the trait's path and the method's name and the type the dispatch is made at is
/// carried as the body's own parameter.
///
/// `BUSTYBODY4` is `BUSTYBODY3` with a `call` record that carries the type
/// arguments its callee is instantiated at. **`BUSTYBODY3` is refused as stale and
/// not read**: its `call` record's third field is an *argument* list, which sits
/// exactly where this version reads a *type-argument* list, so a reader heuristic
/// would misparse every call that has an argument — and a guess that usually works
/// is the wrong-answer class.
///
/// `BUSTYBODY3` is a body of **blocks**: each block's statements are followed by
/// its terminator — a return, a jump, or the two-way branch an `if` lowers to — so
/// a body with a branch is carried rather than withheld, and the block control
/// converges on is the one more than one jump names. A `BUSTYBODY2` file still
/// reads, as the single block it was: its statements and its `return` are block 0,
/// which is the same body this version spells with an explicit `block 0` record.
///
/// `BUSTYBODY5` adds the two statements a body that hands a **field** to a call is
/// made of: `borrow`, `to = &(*from).field`, and `read`, `to = (*from).field`. A
/// whole-local borrow folded into the call it serves was already carried — the
/// record names the local and the reader forms the borrow — but a borrow of a
/// *projected* place was not, so `local = &mut (*self).field; call(local, …)` — the
/// body of `proc_macro2`'s `TokenStream::extend` — was withheld with "an rvalue of
/// shape borrow". `MetaTy::Ref` cannot spell a reference to a field, which is why
/// the place is carried as the record rather than a reference local.
///
/// `BUSTYBODY6` adds **a local that needs a destructor**: the three statements a
/// release is made of — `drop`, one place's glue; `dropvec`, a buffer's elements
/// and its allocation from a cursor; `movevec`, three words handed to another
/// local — and, on the body record, one `release` row per local the frame frees.
/// A row carries the local, the **flag** that says the value is still there (a
/// value moved out on the path that reached the exit is not) and the **cursor** a
/// buffer's release advances. Without them a body holding a `String` was withheld
/// with "a body with a drop flag or a release cursor": the record could say a local
/// was a parameter's, and nothing about a local this frame ends owning.
///
/// `BUSTYBODY8` adds one record, `boundtys`: a call to a method a **declared bound**
/// promised, where that method declares type parameters of its own and the call site
/// fills them (`self.inner.extend(iter)` over `Extend::extend<I>`). `bound` cannot
/// carry it — its fields are already the receiver borrow and the arguments — and a
/// reader that read a type where a local goes would place the call silently wrong.
/// A `7` file has no such record and reads unchanged.
///
/// `BUSTYBODY39` adds the trait's own type arguments to `bound` and `boundtys`, as
/// a trailing field. A type can implement one trait twice with different arguments
/// (`Extend<TokenTree>` beside `Extend<TokenStream>` for `TokenStream`), and the
/// method name alone selected the first. A file from before the field reads it as
/// empty, which is the old selection.
///
/// A `5` file still reads, and for the same reason `4` does: `6` **adds** records
/// and spells no existing one differently. A body written before `6` has no
/// `release` row and no drop statement, which is exactly a body that releases
/// nothing.
///
/// `BUSTYBODY7` widens one **token**: an ADT path may now carry `{name}` for a
/// segment the crate does not publish — `{private}::Priv`. A body that dispatches
/// on a struct behind a private module has to name the type it dispatches on, and
/// the identity is what a method table is keyed by, so `opaque:<size>/<align>`
/// cannot say it: two distinct types of one layout would key one table. The braces
/// are the spelling a sealed trait already crosses by — they cannot appear in an
/// identifier, so the type is publishable and unnameable at once, and the declaring
/// crate publishes the record the body names or withholds the body. No record is
/// added and none is spelled differently, so a `BUSTYBODY6` file still reads; the
/// only new thing a `7` file may contain is that token.
///
/// `BUSTYBODY9` adds **a closure a body builds**: its signature, its own nested
/// body as one `closure` record, a `closureval` operation that makes the value
/// (`dest = { shim, env }`), and one new type token, `closure:<id>`, for a local
/// whose type is the closure itself. Both are additions: a `BUSTYBODY8` file has no
/// such record and no such token and reads unchanged.
///
/// `BUSTYBODY10` adds the option and `inert` records and the `assoc:` token.
///
/// `BUSTYBODY11` adds one record, `disc`: a match's tag read,
/// `to = discriminant((*from).field)`. It carries the place in the same spelling
/// `borrow` and `read` use, so a body that matches on an enum it was handed — or a
/// field holding one — crosses with the switch on the tag local. A `BUSTYBODY10`
/// file has no such record and reads unchanged.
///
/// `BUSTYBODY12` adds one record, `assoccall`: a call to an **associated function**
/// of a type (`TokenStream::new()`), which has no receiver local and is named on
/// its type, its type arguments and its arguments. A `BUSTYBODY11` file has no such
/// record and reads unchanged.
/// `BUSTYBODY14` adds the three records a `.collect()` into a `FromIterator`
/// collection is made of: `vecnew` (an empty vector at its element type), `push`
/// (one item appended to a vector local) and `traitassoc` (a call to a **trait's**
/// associated function, which has no receiver but dispatches through the trait).
/// All three are additions: a `BUSTYBODY12` file has none of them and reads
/// unchanged.
/// `BUSTYBODY14` adds what a carried closure's **captures** need: a capture row on
/// the closure record, `closureenv`/`capref` type tokens for the environment
/// struct and the address of a captured place, `store` for writing a capture into
/// the environment, `closureenvval` for a closure value that carries one, and the
/// place/assignment records a body's iterator loop and enum construction use
/// (`len`, `index`, `aggregate`, `borrowp`).
///
/// `BUSTYBODY15` adds the `App` type token (`core::iter::Once<TokenTree>`): a
/// shipped generic application whose arguments travel with its path. A
/// `BUSTYBODY14` file has no such token and reads unchanged.
///
/// `BUSTYBODY16` adds `assocconst`: an associated constant read on an open type
/// parameter inside a carried body (`I::MAX_STR_LEN`), resolved from the concrete
/// impl at its instantiation. A `BUSTYBODY15` file has no such record and reads
/// unchanged.
/// `BUSTYBODY17` adds the two vector-mutation records `insert` and `remove`,
/// which carry a splice lowering's item insertion and removal in one op each.
/// `BUSTYBODY18` adds `deref`: reading through a pointer local (`*p`), the one
/// rvalue a default trait body's receiver deref uses.
/// `BUSTYBODY19` adds the `dyn:<path>` reference token: a carried body's
/// coercion of a borrow of a type parameter to a trait object, whose table the
/// dependent builds at its instantiation.
/// `BUSTYBODY20` adds `strlit` and `strview`: a string literal and a `String`
/// viewed as text, so a provided trait body that formats a value crosses.
/// `BUSTYBODY21` adds `vecwithcap`: a vector built with a capacity, carrying
/// the capacity operand beside the element type.
/// `BUSTYBODY22` adds `storepath`: a store into a place with more than one field.
/// `BUSTYBODY23` adds `global`: a static value carried with the body that names it.
/// `BUSTYBODY24` adds `slicerange`: a slice range over a carried place.
/// `BUSTYBODY25` adds `elementref`: a bounds-checked element address over a carried place.
/// `BUSTYBODY26` adds `unary`: a unary operator over a carried operand.
/// `BUSTYBODY27` adds `byteslit`: a byte-string literal carried with its body.
/// `BUSTYBODY28` adds `constlit`: a constant value carried with its type and data.
/// `BUSTYBODY29` adds `arraylit`: a fixed array literal carried with its operands.
/// `BUSTYBODY30` adds `makeslice`: a slice view over a carried array place.
/// `BUSTYBODY39` adds the trait's own type arguments to the `bound` and
/// `boundtys` records, so a call through `Extend` reaches the impl the arg matches.
/// `BUSTYBODY38` adds `btreewalknew`: a BTreeMap or BTreeSet walk value built
/// from the table's block and length, so a generic impl's `iter()` method can
/// cross a crate boundary.
/// `BUSTYBODY37` adds the `fnaddr` record: a function item address stored into a
/// local, which a carried body hands to a call taking a closure.
/// `BUSTYBODY36` adds the `f<path>` operand: a function item handed to a call.
///
/// `BUSTYBODY35` adds `panicframe` and `panicnote`, the frame and backtrace
/// note a formatted panic writes.
///
/// `BUSTYBODY34` adds `freebox`, releasing a box's allocation after its payload
/// moved out.
///
/// `BUSTYBODY33` adds `inertpath`, a move out of a place beyond the two-part
/// spelling.
/// `BUSTYBODY32` adds `heap` and `optionasref`, and carries a trait object's
/// arguments and ownership flags on the `dyn:` token.
pub const BODY_MAGIC: &str = "BUSTYBODY39";

/// What this reader does with one version of the side body file.
#[derive(Clone, Copy)]
enum BodyVersion {
    /// The version this build writes.
    Current,
    /// A version whose records this reader spells exactly as it writes them, so the
    /// file still reads: `BUSTYBODY5` **adds** `borrow` and `read` and `BUSTYBODY6`
    /// adds `drop`, `dropvec`, `movevec` and the `release` row, and a file written
    /// before them simply lacks those records rather than spelling any record
    /// differently. Reading it is the correct answer — refusing a file this reader can
    /// read would withhold bodies a dependent used to have.
    Reads,
    /// The one-block layout: statements and `return` with no `block` record, read as
    /// block 0.
    OneBlock,
    /// A layout this reader cannot read without guessing, and what that version wrote:
    /// refused **as stale**, naming both versions, rather than by a heuristic.
    Stale(&'static str),
}

/// Every magic this reader answers for — one row per version, added by the bump that
/// makes the row necessary. The point of the table rather than a chain of `match` arms
/// is that a bump cannot forget it: a version with no row is [`MetaError::Corrupt`]
/// ("the bytes are not this format"), which names neither version and tells a
/// dependent's user nothing. `BUSTYBODY4` had no row until this table existed, so a
/// file from the immediately previous compiler was called corrupt.
const BODY_VERSIONS: [(&str, BodyVersion); 31] = [
    (BODY_MAGIC, BodyVersion::Current),
    ("BUSTYBODY38", BodyVersion::Reads),
    ("BUSTYBODY36", BodyVersion::Reads),
    ("BUSTYBODY35", BodyVersion::Reads),
    ("BUSTYBODY29", BodyVersion::Reads),
    ("BUSTYBODY28", BodyVersion::Reads),
    ("BUSTYBODY27", BodyVersion::Reads),
    ("BUSTYBODY26", BodyVersion::Reads),
    ("BUSTYBODY25", BodyVersion::Reads),
    ("BUSTYBODY24", BodyVersion::Reads),
    ("BUSTYBODY23", BodyVersion::Reads),
    ("BUSTYBODY22", BodyVersion::Reads),
    ("BUSTYBODY21", BodyVersion::Reads),
    ("BUSTYBODY20", BodyVersion::Reads),
    ("BUSTYBODY18", BodyVersion::Reads),
    ("BUSTYBODY17", BodyVersion::Reads),
    ("BUSTYBODY16", BodyVersion::Reads),
    ("BUSTYBODY15", BodyVersion::Reads),
    ("BUSTYBODY14", BodyVersion::Reads),
    ("BUSTYBODY13", BodyVersion::Reads),
    ("BUSTYBODY12", BodyVersion::Reads),
    ("BUSTYBODY11", BodyVersion::Reads),
    ("BUSTYBODY10", BodyVersion::Reads),
    ("BUSTYBODY9", BodyVersion::Reads),
    ("BUSTYBODY8", BodyVersion::Reads),
    ("BUSTYBODY7", BodyVersion::Reads),
    ("BUSTYBODY6", BodyVersion::Reads),
    ("BUSTYBODY5", BodyVersion::Reads),
    ("BUSTYBODY4", BodyVersion::Reads),
    ("BUSTYBODY3", BodyVersion::Stale("before a call's type arguments crossed, so its `call` record's argument list sits where this version reads a type-argument list")),
    ("BUSTYBODY2", BodyVersion::OneBlock),
];

/// One generic item's body, as much of it as this format spells.
/// A static's initial value in the side file: an integer, scalar or aggregate.
#[derive(Clone, Debug, PartialEq)]
pub enum MetaData {
    Int(String, i128),
    Bool(bool),
    Char(u32),
    Unit,
    Float(f64),
    Bytes(Vec<u8>),
    Agg(Vec<MetaData>),
    Variant(u32, Vec<MetaData>),
    Repeat(Box<MetaData>, u64),
    Option(Option<Box<MetaData>>),
}

impl MetaData {
    pub fn encode(&self) -> String {
        match self {
            MetaData::Int(name, value) => format!("I{name}:{value}"),
            MetaData::Bool(true) => "B1".to_owned(),
            MetaData::Bool(false) => "B0".to_owned(),
            MetaData::Char(value) => format!("C{value}"),
            MetaData::Unit => "U".to_owned(),
            MetaData::Float(value) => format!("F{:016x}", value.to_bits()),
            MetaData::Bytes(bytes) => format!("S{}", hex_encode(bytes)),
            MetaData::Agg(items) => format!("A[{}]", items.iter().map(MetaData::encode).collect::<Vec<_>>().join(",")),
            MetaData::Variant(index, items) => {
                format!("V{index}[{}]", items.iter().map(MetaData::encode).collect::<Vec<_>>().join(","))
            }
            MetaData::Repeat(value, len) => format!("R{len}{{{}}}", value.encode()),
            MetaData::Option(Some(value)) => format!("O{{{}}}", value.encode()),
            MetaData::Option(None) => "N".to_owned(),
        }
    }

    pub fn decode(text: &str) -> Option<MetaData> {
        if let Some(rest) = text.strip_prefix('I') {
            let (name, value) = rest.split_once(':')?;
            return Some(MetaData::Int(name.to_owned(), value.parse::<i128>().ok()?));
        }
        if text == "B1" {
            return Some(MetaData::Bool(true));
        }
        if text == "B0" {
            return Some(MetaData::Bool(false));
        }
        if let Some(rest) = text.strip_prefix('C') {
            return Some(MetaData::Char(rest.parse::<u32>().ok()?));
        }
        if text == "U" {
            return Some(MetaData::Unit);
        }
        if let Some(rest) = text.strip_prefix('F') {
            return Some(MetaData::Float(f64::from_bits(u64::from_str_radix(rest, 16).ok()?)));
        }
        if let Some(rest) = text.strip_prefix('S') {
            return Some(MetaData::Bytes(hex_decode(rest)?));
        }
        if let Some(rest) = text.strip_prefix("A[") {
            let inner = rest.strip_suffix(']')?;
            let items = if inner.is_empty() { Vec::new() } else { split_top_level(inner, ',')?.into_iter().map(MetaData::decode).collect::<Option<Vec<_>>>()? };
            return Some(MetaData::Agg(items));
        }
        if let Some(rest) = text.strip_prefix('V') {
            let (idx, rest) = rest.split_once('[')?;
            let inner = rest.strip_suffix(']')?;
            let items = if inner.is_empty() { Vec::new() } else { split_top_level(inner, ',')?.into_iter().map(MetaData::decode).collect::<Option<Vec<_>>>()? };
            return Some(MetaData::Variant(idx.parse::<u32>().ok()?, items));
        }
        if let Some(rest) = text.strip_prefix('R') {
            let (len, rest) = rest.split_once('{')?;
            let inner = rest.strip_suffix('}')?;
            return Some(MetaData::Repeat(Box::new(MetaData::decode(inner)?), len.parse::<u64>().ok()?));
        }
        if let Some(rest) = text.strip_prefix("O{") {
            let inner = rest.strip_suffix('}')?;
            return Some(MetaData::Option(Some(Box::new(MetaData::decode(inner)?))));
        }
        if text == "N" {
            return Some(MetaData::Option(None));
        }
        None
    }
}

/// One static a carried body names, by its local index and initial value.
#[derive(Clone, Debug, PartialEq)]
pub struct CarriedGlobal {
    pub local: u32,
    pub data: MetaData,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CarriedBody {
    /// The path the image publishes the item under, `module::path::name`.
    pub path: String,
    /// How many parameters the item declares, which is also how many leading
    /// [`CarriedBody::locals`] entries are parameters.
    pub params: u32,
    pub ret: MetaTy,
    /// One entry per local, in index order, parameters first.
    pub locals: Vec<MetaTy>,
    /// The body's blocks, in index order, block 0 first. Every block ends in a
    /// [`BodyTerm`], so which blocks exist and how control reaches each is the
    /// whole of the body's shape.
    pub blocks: Vec<CarriedBlock>,
    /// Every local a **panic unwinding through this frame** releases, newest first —
    /// the rows this body's own drop statements cannot cover, because the statement
    /// is on one path and the unwind may happen on another. A `BUSTYBODY5` file has
    /// none, which is a body whose frame owns nothing.
    pub releases: Vec<CarriedRelease>,
    /// The closures this body builds, in the order its `closureval` operations name
    /// them. A `BUSTYBODY8` file has none.
    pub closures: Vec<CarriedClosure>,
    /// The statics this body names, by local index.
    pub globals: Vec<CarriedGlobal>,
}

/// One closure a carried body builds: the shape of its shim, and the shim's own
/// body as a carried body in its own right.
///
/// It is a body of its own for the reason rustc gives a closure its own function:
/// the value in this frame is a pointer to it, and a dependent that instantiates
/// this body must emit the shim's object under its own symbol. The nested body's
/// parameters are the closure's own — a capturing closure is withheld, so there is
/// no environment parameter in front of them.
#[derive(Clone, Debug, PartialEq)]
pub struct CarriedClosure {
    /// `Fn`, `FnMut` or `FnOnce`, the kind the declaring crate inferred.
    pub kind: String,
    /// The environment fields, in struct order: each capture's type and whether
    /// the field holds the address of the captured place.
    pub captures: Vec<CarriedCapture>,
    pub body: CarriedBody,
}

/// One field of a closure's environment: the captured type, and whether the
/// field holds its address (`by_ref`) rather than the value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CarriedCapture {
    pub ty: MetaTy,
    pub by_ref: bool,
    pub mutable: bool,
}

/// One local a panic releases, and the two locals that say how much of it is left.
///
/// `flag` is the local that says the value is still there: a body that moves a
/// value out on one path and leaves it live on the other writes it, and the release
/// reads it. `from` is the cursor a buffer's release advances, so an interrupted
/// release resumes rather than freeing elements that already left. `None` for a
/// local whose type has no flag or cursor — nothing here is one a library had to
/// invent; both are locals the declaring crate's own lowering made, and they cross
/// as locals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CarriedRelease {
    pub local: u32,
    pub flag: Option<u32>,
    pub from: Option<u32>,
}

/// One block of a carried body: its statements, and where control goes after
/// them.
#[derive(Clone, Debug, PartialEq)]
pub struct CarriedBlock {
    pub ops: Vec<BodyOp>,
    pub term: BodyTerm,
}

/// Where a carried block goes when its statements are done.
///
/// This is the vocabulary a body with more than one block needs: a block that
/// hands control to another, a block that picks between two by a condition the
/// body has already computed into a local, and the block control converges on —
/// which is not a record of its own but the block more than one `Goto` names.
#[derive(Clone, Debug, PartialEq)]
pub enum BodyTerm {
    /// Leave the frame with this operand, or with `()` for `None`.
    Return(Option<BodyOp>),
    Goto(u32),
    /// `if cond { then } else { else }`: `cond` is a local holding the condition,
    /// which the block's own statements computed.
    Switch { cond: u32, then_bb: u32, else_bb: u32 },
    /// A block no path reaches — `panic!`'s block, or a branch whose arms both
    /// leave. The reader emits it as the terminator it says it is rather than as
    /// a return, because a body that claimed to return there would print a value
    /// the library never computes.
    Unreachable,
}

/// One operation a carried body spells: a value moved or copied from a local into
/// a local, a call to a method a declared bound promised, and the return's own
/// operand in the first shape.
#[derive(Clone, Debug, PartialEq)]
pub enum BodyOp {
    Copy { to: u32, from: u32 },
    /// `to = move from`: a **buffer's** three words changed hands, leaving the source
    /// empty, so only one slot can free the allocation. It is the record of
    /// `let moved = owned;` and of the value a call takes by value; a reader that
    /// copied instead would leave two owners of one buffer.
    Move { to: u32, from: u32 },
    /// `to = &(*from).field` — the address of a **projected** place. A whole-local
    /// borrow that only serves a call is folded into that call instead; this is the
    /// one a body cannot fold, because the field is not the receiver itself.
    Borrow { to: u32, from: u32, deref: bool, field: Option<u32> },
    /// `to = (*from).field` — a value read out of a projected place.
    Read { to: u32, from: u32, deref: bool, field: Option<u32> },
    /// `to = *from`: read the value a pointer local addresses.
    Deref { to: u32, from: u32 },
    /// `to = discriminant((*from).field)` — the tag of an enum value, read out of
    /// the same place a `read` names. A `match` on an enum lowers to this read and
    /// a switch on the local, so a body that matches a value it was handed crosses.
    Disc { to: u32, from: u32, deref: bool, field: Option<u32> },
    /// `drop (*from).field [from <cursor>]`: release the place. With no cursor it is
    /// the place's glue — a struct's `Drop::drop` and its fields', a `Box`'s `free` —
    /// which is the statement a body that ends owning a value is made of. With one it
    /// is a **buffer's** release: the live elements and the allocation, resuming at
    /// the index a release a panicking destructor interrupted left off at, written
    /// with the release's start. A `String` is a buffer here, so a dropped `String`
    /// carries a cursor.
    ///
    /// The place crosses in the same spelling [`BodyOp::Borrow`] uses, so a field a
    /// body drops is carried as the field it is.
    Drop { from: u32, deref: bool, field: Option<u32>, cursor: Option<u32> },
    /// `to = <self_local>: <trait_path>::<method>(args…)`, where the method is a
    /// row in `trait_path`'s **declaration** and no `impl` in the declaring crate
    /// named a body for it: a parameter's declared bound is the only thing that
    /// promises the call, and the instantiation the body is finally compiled at
    /// resolves it to the impl that type has.
    ///
    /// `self_ty` is the type the dispatch is made at, spelled the body's own way
    /// (`param:0` for its first parameter). `autoref` is the borrow the
    /// declaration's `self` asks for: `None` for a by-value receiver, `Some(false)`
    /// for `&self` and `Some(true)` for `&mut self` — the value itself is
    /// `self_local`, so the reader forms the borrow at the instantiated type rather
    /// than carrying a reference local this format has no spelling for.
    BoundCall {
        to: u32,
        self_local: u32,
        trait_path: String,
        method: String,
        self_ty: MetaTy,
        autoref: Option<bool>,
        args: Vec<u32>,
        trait_args: Vec<MetaTy>,
    },
    /// The same call, at a method that **declares type parameters of its own**:
    /// `self.inner.extend(iter)` where `extend<I: IntoIterator>` is `Extend`'s, and
    /// `I` is filled by the body's own parameter.
    ///
    /// It is a record of its own rather than a field on `bound` because `bound`'s
    /// seventh field is already the receiver borrow and its eighth the arguments: a
    /// reader that read one as the other would place a type where a local goes and
    /// say nothing. A `BUSTYBODY7` file has no record of this shape and still reads,
    /// which is what makes this an addition rather than a change.
    BoundCallTys {
        to: u32,
        self_local: u32,
        trait_path: String,
        method: String,
        self_ty: MetaTy,
        type_args: Vec<MetaTy>,
        autoref: Option<bool>,
        args: Vec<MetaOperand>,
        trait_args: Vec<MetaTy>,
    },
    /// `to = <path>(<args…>)`: a call to an ordinary function the declaring crate
    /// publishes. The callee is named by the path its image publishes — the same
    /// spelling a local type carries — and its arguments are operands, so a
    /// dependent resolves the path in the declaring crate and calls the symbol the
    /// image already carries.
    ///
    /// A **bound** call is the other record: that one names a row of a trait's
    /// declaration and nothing in the image, because no `impl` wrote a body for it.
    ///
    /// `type_args` are the arguments the callee is instantiated at, spelled the
    /// body's own way — `param:0` where one of the body's parameters fills the
    /// slot, `prim:u64` where the declaring crate's checker settled a concrete one.
    /// They are **observed, never guessed**: the call was checked in the declaring
    /// crate before it was carried, so a type argument that settles nothing was
    /// already rustc's `E0282` there. An empty list is a monomorphic callee.
    Call { to: u32, path: String, type_args: Vec<MetaTy>, args: Vec<MetaOperand> },
    /// `to = <self_local>:<self_ty>::<method>(<args…>)`: a call to a **method of a
    /// type** — an inherent method, or one a trait provides where the declaring
    /// crate's checker already picked the impl over any inherent method of that
    /// name. It is the third kind of callee: a `bound` call names a row of a
    /// trait's *declaration* with no `DefId`, a `call` names a free function's
    /// published path, and this names a type and a method of it.
    ///
    /// `type_args` are the method's own arguments, observed as a `call`'s are.
    MethodCall { to: u32, self_local: u32, self_ty: MetaTy, method: String, type_args: Vec<MetaTy>, autoref: Option<bool>, args: Vec<MetaOperand> },
    /// `to = <self_ty>::<method>(<args…>)`: a call to an **associated function**
    /// of a type — `TokenStream::new()` — which has no receiver to read and is
    /// named on its type alone. `type_args` are the function's own arguments.
    AssocCall { to: u32, self_ty: MetaTy, method: String, type_args: Vec<MetaTy>, args: Vec<MetaOperand> },
    /// `to = <trait_path>::<method>(<type_args…>)(<args…>)`: a call to a **trait's**
    /// associated function — a method with no receiver (`FromIterator::from_iter`).
    /// It resolves to the impl `<self_ty> as <trait_path>` provides.
    TraitAssocCall { to: u32, trait_path: String, method: String, self_ty: MetaTy, type_args: Vec<MetaTy>, args: Vec<MetaOperand> },
    /// `to = <trait_path>::<name>`: an associated constant of a type parameter
    /// still open in the carried body, resolved to the concrete impl's value at
    /// its instantiation.
    AssocConst { to: u32, trait_path: String, name: String, self_ty: MetaTy, ty: MetaTy },
    /// `to = value as <ty>`: a conversion the body wrote (`*mut u8 as *mut
    /// I::Buffer`), carried as the conversion itself.
    Cast { to: u32, value: MetaOperand, ty: MetaTy },
    /// `to = <intrinsic>(<args…>)`: a call to one of the compiler's intrinsics
    /// (`slice::from_raw_parts`), carried by its stable numeric code.
    IntrinsicCall { to: u32, code: u8, args: Vec<MetaOperand> },
    /// `to = <from> as &str`: a slice's two words renamed to text.
    MakeStr { to: u32, from: u32, deref: bool, field: Option<u32> },
    /// `to = Vec::new()` at the element type the vector holds: the empty buffer a
    /// body that builds a collection starts from.
    VecNew { to: u32, elem: MetaTy },
    /// `to = <BTreeMap/BTreeSet>::iter()`: a walk value built from the table's
    /// block and length. `from`, `deref` and `field` name the table's place.
    BTreeWalkNew { to: u32, from: u32, deref: bool, field: Option<u32> },
    /// `to = Vec::with_capacity(cap)` at the element type and capacity operand.
    VecWithCapacity { to: u32, elem: MetaTy, cap: MetaOperand },
    /// `push <base>, <value>`: one item appended to a vector local.
    Push { base: u32, value: MetaOperand },
    /// `insert <base>, <index>, <value>`: an item inserted into a vector local.
    /// `index` is a local, or `u32::MAX` for the constant zero.
    VecInsert { base: u32, deref: bool, field: Option<u32>, index: u32, value: u32 },
    /// `to = remove <base>, <index>`: the item removed from a vector local.
    VecRemove { to: u32, base: u32, deref: bool, field: Option<u32>, index: u32 },
    /// `to = <base>[<start>..<end>]`, a slice range over a carried place.
    SliceRange { to: u32, base: u32, place: String, start: MetaOperand, end: MetaOperand, inclusive: bool },
    /// `to = &<base>[<index>]`, a bounds-checked element address.
    ElementRef { to: u32, base: u32, place: String, index: MetaOperand },
    /// `to = <op><value>`, a unary operator over a carried operand.
    Unary { to: u32, op: String, value: MetaOperand },
    /// `to = b"..."`: a byte-string literal, by its exact bytes.
    BytesLit { to: u32, hex: String },
    /// `to = <constant>`: a promoted constant by its type and value.
    ConstLit { to: u32, ty: MetaTy, data: MetaData },
    /// `to = [<items>]`: a fixed array literal.
    ArrayLit { to: u32, items: Vec<MetaOperand> },
    /// `to = &<base>[..<len>]`: a slice view over a carried array place.
    MakeSlice { to: u32, base: u32, place: String, elem: MetaTy, len: u64 },
    /// `to = <constant>`: a value a statement spells without a local — `let x = 5;`
    /// — or the value a **return** carries, which is what `return 7` is. It is the
    /// same operand an operator's constant side uses, so it keeps its type.
    ///
    /// A `bool` here is a **drop flag** being written: `true` where a binding takes
    /// a value and `false` where it gives one away. It is the same record as an
    /// integer's because it is the same statement, and its type is what tells a
    /// reader to write `true`/`false` rather than a number.
    Const { to: u32, value: i128, ty: MetaTy },
    /// `to = ()`: the value an `if` without an `else` assigns on the arm that
    /// falls through. It is the row a **bare `return` inside an arm** leaves
    /// behind — `if flag { return a; } b` — and the value owns nothing, so it is
    /// carried as itself rather than dropped as a statement the library did not
    /// write.
    Unit { to: u32 },
    /// `to = <left> <op> <right>`: an operator over two operands, which is the
    /// condition of nearly every `if` a body writes. `op` is the reader's own
    /// symbol (`==`, `<<`, `&&`), so the file carries no operator table of its own
    /// and an operator a reader does not know is refused rather than guessed.
    Binary { to: u32, op: String, left: MetaOperand, right: MetaOperand },
    /// `to = <value>.<op>([arg[, arg2]])`: a width's own integer method —
    /// `checked_add`, `wrapping_mul`, `swap_bytes` — with its arguments already
    /// lowered. `op` is the method name an `IntMethod` reads back from.
    IntMethod { to: u32, op: String, value: MetaOperand, arg: Option<MetaOperand>, arg2: Option<MetaOperand> },
    /// `to = panic!(<message>)`: a call to something that does not return
    /// normally. `at` is the place the library's own driver resolved for it —
    /// `<file>:<line>:<col>`, which rustc prints in the frame before the message —
    /// and `message` is the text the declaring crate wrote, byte for byte.
    ///
    /// Both are text and both cross in the side file: the frame a panic prints is
    /// the one thing a dependent cannot invent, because it is a fact about the
    /// library's source and not about this program's.
    Panic { to: u32, at: String, message: String },
    /// `to = panic frame`: the frame a formatted panic writes before its message.
    PanicFrame { to: u32 },
    /// `to = panic note`: the backtrace note a formatted panic writes after it.
    PanicNote { to: u32 },
    /// `to = { shim, env }`: a closure value the body builds, by its entry in the
    /// body's own `closures`. The shim is the nested body's symbol and the value has
    /// no environment here (a capturing closure is withheld).
    Closure { to: u32, id: u32 },
    /// `to = <callee>(args…)`: a call through a closure value the body holds in a
    /// local, whose type is that of the closure entry `id`.
    ClosureCall { to: u32, callee: u32, args: Vec<MetaOperand> },
    /// `to = <path>`: the address of a function item, a local the body passes
    /// where a closure value is expected.
    FnAddr { to: u32, path: String },
    /// `to = (*callee)(args)`: a call through a function pointer local.
    FnPtrCall { to: u32, callee: MetaOperand, args: Vec<MetaOperand> },
    /// `to = <Self as Trait>::name` as a function pointer: the address of a
    /// trait's associated function at the instantiation that settles `Self`.
    AssocFn { to: u32, trait_path: String, name: String, self_ty: MetaTy, ty: MetaTy },
    /// `to = Some(value)`: an option built around a value, which is what a `for`
    /// loop's `next` match binds.
    OptionSome { to: u32, value: MetaOperand },
    /// `to = Box::new(value)`: a heap allocation holding the value.
    Heap { to: u32, value: MetaOperand },
    /// `free_box <place>`: release a box's allocation after its payload moved out.
    FreeBox { from: u32, deref: bool, field: Option<u32> },
    /// `to = None`: the empty option of an element type.
    OptionNone { to: u32, elem: MetaTy },
    /// `to = <place> is Some`: the option's tag as a `bool` (negated for `None`).
    OptionTag { to: u32, from: u32, deref: bool, field: Option<u32>, negated: bool },
    /// `to = <place>'s payload`: the value a `Some` carries.
    OptionPayload { to: u32, from: u32, deref: bool, field: Option<u32> },
    /// `to = (&*place)` where the place is an `Option<T>`: a borrow of its payload.
    OptionAsRef { to: u32, from: u32, deref: bool, field: Option<u32> },
    /// `inert <place>`: the source of a move cut where it sits, so the frame
    /// releases only the value that took the words.
    Inert { from: u32, deref: bool, field: Option<u32> },
    /// `inert <place>` for a place whose projections do not fit the two-part
    /// spelling: a move out of a nested projection leaves the slot empty.
    InertPath { from: u32, place: String },
    /// `to = len((*from).field)`.
    Len { to: u32, from: u32, deref: bool, field: Option<u32> },
    /// `to = base[index]` over a sequence local.
    Index { to: u32, base: u32, deref: bool, field: Option<u32>, index: MetaOperand },
    /// `(*into).field = value`: one capture written into a closure's environment.
    Store { into: u32, deref: bool, field: Option<u32>, value: MetaOperand },
    /// `store` into a place with more than one field, by its path spelling.
    StorePath { into: u32, place: String, value: MetaOperand },
    /// `to = { shim, env }`: a closure value whose environment is a local.
    ClosureEnv { to: u32, id: u32, env: u32 },
    /// `to = <ty>::<variant>(fields…)`: a struct or enum variant value.
    Aggregate { to: u32, ty: MetaTy, variant: Option<u32>, fields: Vec<MetaOperand> },
    /// `to = &<from>.<projections>` for a place the two-part spelling cannot say.
    BorrowPath { to: u32, from: u32, place: String },
    /// `to = <from>.<projections>` for a read the two-part spelling cannot say.
    ReadPath { to: u32, from: u32, place: String },
    /// `push (*base).field, value`: one item appended to a vector behind a place.
    PushPath { base: u32, deref: bool, field: Option<u32>, value: MetaOperand },
    /// `to = <str literal>`: the bytes of a string literal as a `&str`.
    StrLit { to: u32, text: String },
    /// `to = <from>.as_str()`: a `String`'s buffer and length as text.
    StringView { to: u32, from: u32, deref: bool, field: Option<u32> },
    /// `to = <value>.to_owned()`: a `&str` copied into an owning `String`.
    StrToString { to: u32, value: MetaOperand },
}

/// One operand of a carried operator: a local the body keeps, or an integer
/// constant with the type it is.
///
/// The constant's type crosses because it is not always the other operand's: a
/// shift's right side may be a narrower integer than its left, so a reader that
/// typed the constant from its neighbour would compile a different program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MetaOperand {
    Local(u32),
    Int { value: i128, ty: MetaTy },
    Unit,
    FnAddr(String),
}

impl MetaOperand {
    /// `l<index>`, or `i<value>:<encoded ty>` — the type keeps its own colons, so a
    /// reader splits at the first one.
    fn encode(&self) -> String {
        match self {
            MetaOperand::Local(at) => format!("l{at}"),
            MetaOperand::Int { value, ty } => format!("i{value}:{}", ty.encode()),
            MetaOperand::Unit => "u".to_owned(),
            MetaOperand::FnAddr(path) => format!("f{path}"),
        }
    }

    fn decode(text: &str) -> Option<MetaOperand> {
        let mut chars = text.chars();
        match chars.next()? {
            'l' => Some(MetaOperand::Local(chars.as_str().parse().ok()?)),
            'i' => {
                let (value, ty) = chars.as_str().split_once(':')?;
                Some(MetaOperand::Int { value: value.parse().ok()?, ty: MetaTy::decode(ty)? })
            }
            'u' if chars.as_str().is_empty() => Some(MetaOperand::Unit),
            'f' => Some(MetaOperand::FnAddr(chars.as_str().to_owned())),
            _ => None,
        }
    }
}

/// A generic item whose body the declaring crate could not carry, and why. A
/// dependent that instantiates one is refused by name and by reason instead of
/// being handed a body the library never checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WithheldBody {
    pub path: String,
    pub why: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BodyFile {
    pub bodies: Vec<CarriedBody>,
    pub withheld: Vec<WithheldBody>,
}

impl BodyFile {
    pub fn body(&self, path: &str) -> Option<&CarriedBody> {
        self.bodies.iter().find(|body| body.path == path)
    }

    pub fn withheld(&self, path: &str) -> Option<&WithheldBody> {
        self.withheld.iter().find(|item| item.path == path)
    }

    pub fn is_empty(&self) -> bool {
        self.bodies.is_empty() && self.withheld.is_empty()
    }
}

pub fn write_bodies(file: &BodyFile) -> Vec<u8> {
    let mut out = String::new();
    out.push_str(BODY_MAGIC);
    out.push('\n');
    for item in &file.withheld {
        out.push_str("withheld\t");
        out.push_str(&item.path);
        out.push('\t');
        out.push_str(&item.why.replace('\t', " ").replace('\n', " "));
        out.push('\n');
    }
    for body in &file.bodies {
        write_body(&mut out, body);
    }
    out.into_bytes()
}

/// One body's records, and its closures' own bodies nested inside it. A closure's
/// body is written as a complete body file of its own and hex-encoded into one
/// `closure` line, so the nested reader is this same reader and a body nested any
/// number of levels deep needs no grammar of its own.
fn write_body(out: &mut String, body: &CarriedBody) {
    out.push_str("body\t");
    out.push_str(&body.path);
    out.push('\t');
    out.push_str(&body.params.to_string());
    out.push('\t');
    out.push_str(&body.ret.encode());
    out.push('\n');
    for local in &body.locals {
        out.push_str("local\t");
        out.push_str(&local.encode());
        out.push('\n');
    }
    for global in &body.globals {
        out.push_str("global\t");
        out.push_str(&global.local.to_string());
        out.push('\t');
        out.push_str(&global.data.encode());
        out.push('\n');
    }
    for release in &body.releases {
        out.push_str("release\t");
        out.push_str(&release.local.to_string());
        out.push('\t');
        out.push_str(&option_local(release.flag));
        out.push('\t');
        out.push_str(&option_local(release.from));
        out.push('\n');
    }
    for (at, block) in body.blocks.iter().enumerate() {
        out.push_str("block\t");
        out.push_str(&at.to_string());
        out.push('\n');
        write_ops(out, &block.ops);
        write_term(out, &block.term);
    }
    for closure in &body.closures {
        out.push_str("closure\t");
        out.push_str(&closure.kind);
        out.push('\t');
        let captures: Vec<String> = closure
            .captures
            .iter()
            .map(|capture| format!("{}|{}|{}", capture.ty.encode(), capture.by_ref as u8, capture.mutable as u8))
            .collect();
        out.push_str(&match captures.is_empty() {
            true => "-".to_owned(),
            false => captures.join(";"),
        });
        out.push('\t');
        let nested = write_bodies(&BodyFile { bodies: vec![closure.body.clone()], withheld: Vec::new() });
        out.push_str(&hex_encode(&nested));
        out.push('\n');
    }
}

/// One block's statements, in the order they run.
/// One place's spelling on a `borrow`/`read` line: `-` for a local alone, `d` for
/// one dereference, `f<index>` for one field, and the two joined by a dot for
/// `(*x).field`. A longer place is not spelled — the writer withholds it.
fn place_text(deref: bool, field: Option<u32>) -> String {
    let mut parts: Vec<String> = Vec::new();
    if deref {
        parts.push("d".to_owned());
    }
    if let Some(index) = field {
        parts.push(format!("f{index}"));
    }
    match parts.is_empty() {
        true => "-".to_owned(),
        false => parts.join("."),
    }
}

/// A local a release row names, or `-` for the one it does not have.
fn option_local(local: Option<u32>) -> String {
    match local {
        Some(at) => at.to_string(),
        None => "-".to_owned(),
    }
}

fn read_place(text: &str) -> Option<(bool, Option<u32>)> {
    if text == "-" {
        return Some((false, None));
    }
    let mut deref = false;
    let mut field = None;
    for part in text.split('.') {
        match part {
            "d" => deref = true,
            other => field = Some(other.strip_prefix('f')?.parse::<u32>().ok()?),
        }
    }
    Some((deref, field))
}

fn write_ops(out: &mut String, ops: &[BodyOp]) {
    for op in ops {
        match op {
                BodyOp::Copy { to, from } | BodyOp::Move { to, from } => {
                    out.push_str(match op_is_move(op) {
                        true => "move\t",
                        false => "copy\t",
                    });
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&from.to_string());
                    out.push('\n');
                }
                BodyOp::Borrow { to, from, deref, field } => {
                    out.push_str("borrow\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&from.to_string());
                    out.push('\t');
                    out.push_str(&place_text(*deref, *field));
                    out.push('\n');
                }
                BodyOp::Read { to, from, deref, field } => {
                    out.push_str("read\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&from.to_string());
                    out.push('\t');
                    out.push_str(&place_text(*deref, *field));
                    out.push('\n');
                }
                BodyOp::Deref { to, from } => {
                    out.push_str("deref\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&from.to_string());
                    out.push('\n');
                }
                BodyOp::Disc { to, from, deref, field } => {
                    out.push_str("disc\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&from.to_string());
                    out.push('\t');
                    out.push_str(&place_text(*deref, *field));
                    out.push('\n');
                }
                BodyOp::Drop { from, deref, field, cursor } => {
                    out.push_str("drop\t");
                    out.push_str(&from.to_string());
                    out.push('\t');
                    out.push_str(&place_text(*deref, *field));
                    out.push('\t');
                    out.push_str(&option_local(*cursor));
                    out.push('\n');
                }
                BodyOp::BoundCall { to, self_local, trait_path, method, self_ty, autoref, args, trait_args } => {
                    out.push_str("bound\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&self_local.to_string());
                    out.push('\t');
                    out.push_str(trait_path);
                    out.push('\t');
                    out.push_str(method);
                    out.push('\t');
                    out.push_str(&self_ty.encode());
                    out.push('\t');
                    out.push_str(match autoref {
                        None => "-",
                        Some(false) => "&",
                        Some(true) => "&mut",
                    });
                    out.push('\t');
                    let listed: Vec<String> = args.iter().map(u32::to_string).collect();
                    out.push_str(&listed.join(","));
                    let spelled: Vec<String> = trait_args.iter().map(MetaTy::encode).collect();
                    if !spelled.is_empty() {
                        out.push('\t');
                        out.push_str(&spelled.join(","));
                    }
                    out.push('\n');
                }
                BodyOp::BoundCallTys { to, self_local, trait_path, method, self_ty, type_args, autoref, args, trait_args } => {
                    out.push_str("boundtys\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&self_local.to_string());
                    out.push('\t');
                    out.push_str(trait_path);
                    out.push('\t');
                    out.push_str(method);
                    out.push('\t');
                    out.push_str(&self_ty.encode());
                    out.push('\t');
                    let typed: Vec<String> = type_args.iter().map(MetaTy::encode).collect();
                    out.push_str(&typed.join(","));
                    out.push('\t');
                    out.push_str(match autoref {
                        None => "-",
                        Some(false) => "&",
                        Some(true) => "&mut",
                    });
                    out.push('\t');
                    let listed: Vec<String> = args.iter().map(MetaOperand::encode).collect();
                    out.push_str(&listed.join(","));
                    let spelled: Vec<String> = trait_args.iter().map(MetaTy::encode).collect();
                    if !spelled.is_empty() {
                        out.push('\t');
                        out.push_str(&spelled.join(","));
                    }
                    out.push('\n');
                }
                BodyOp::Call { to, path, type_args, args } => {
                    out.push_str("call\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(path);
                    out.push('\t');
                    // `-` for a monomorphic callee: the same spelling a body with no
                    // parameters uses, so a reader never meets an empty field.
                    match type_args.is_empty() {
                        true => out.push('-'),
                        false => {
                            let typed: Vec<String> = type_args.iter().map(MetaTy::encode).collect();
                            out.push_str(&typed.join(","));
                        }
                    }
                    out.push('\t');
                    let listed: Vec<String> = args.iter().map(MetaOperand::encode).collect();
                    out.push_str(&listed.join(","));
                    out.push('\n');
                }
                BodyOp::Const { to, value, ty } => {
                    out.push_str("const\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&value.to_string());
                    out.push('\t');
                    out.push_str(&ty.encode());
                    out.push('\n');
                }
                BodyOp::MethodCall { to, self_local, self_ty, method, type_args, autoref, args } => {
                    out.push_str("methodcall\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&self_local.to_string());
                    out.push('\t');
                    out.push_str(&self_ty.encode());
                    out.push('\t');
                    out.push_str(method);
                    out.push('\t');
                    match type_args.is_empty() {
                        true => out.push('-'),
                        false => {
                            let typed: Vec<String> = type_args.iter().map(MetaTy::encode).collect();
                            out.push_str(&typed.join(","));
                        }
                    }
                    out.push('\t');
                    out.push_str(match autoref {
                        None => "-",
                        Some(false) => "&",
                        Some(true) => "&mut",
                    });
                    out.push('\t');
                    let listed: Vec<String> = args.iter().map(MetaOperand::encode).collect();
                    out.push_str(&listed.join(","));
                    out.push('\n');
                }
                BodyOp::AssocCall { to, self_ty, method, type_args, args } => {
                    out.push_str("assoccall\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&self_ty.encode());
                    out.push('\t');
                    out.push_str(method);
                    out.push('\t');
                    match type_args.is_empty() {
                        true => out.push('-'),
                        false => {
                            let typed: Vec<String> = type_args.iter().map(MetaTy::encode).collect();
                            out.push_str(&typed.join(","));
                        }
                    }
                    out.push('\t');
                    let listed: Vec<String> = args.iter().map(MetaOperand::encode).collect();
                    out.push_str(&listed.join(","));
                    out.push('\n');
                }
                BodyOp::Unit { to } => {
                    out.push_str("unit\t");
                    out.push_str(&to.to_string());
                    out.push('\n');
                }
                BodyOp::Binary { to, op, left, right } => {
                    out.push_str("binary\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(op);
                    out.push('\t');
                    out.push_str(&left.encode());
                    out.push('\t');
                    out.push_str(&right.encode());
                    out.push('\n');
                }
                BodyOp::IntMethod { to, op, value, arg, arg2 } => {
                    out.push_str("intmethod\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(op);
                    out.push('\t');
                    out.push_str(&value.encode());
                    out.push('\t');
                    match arg {
                        Some(arg) => out.push_str(&arg.encode()),
                        None => out.push('-'),
                    }
                    out.push('\t');
                    match arg2 {
                        Some(arg2) => out.push_str(&arg2.encode()),
                        None => out.push('-'),
                    }
                    out.push('\n');
                }
                BodyOp::PanicFrame { to } => {
                    out.push_str("panicframe\t");
                    out.push_str(&to.to_string());
                    out.push('\n');
                }
                BodyOp::PanicNote { to } => {
                    out.push_str("panicnote\t");
                    out.push_str(&to.to_string());
                    out.push('\n');
                }
                BodyOp::Panic { to, at, message } => {
                    out.push_str("panic\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    // A place is `<file>:<line>:<col>` and holds no tab, so it is
                    // written as itself; a message may hold anything at all, so it
                    // is hex, byte for byte.
                    out.push_str(&at.replace('\t', " ").replace('\n', " "));
                    out.push('\t');
                    out.push_str(&hex_encode(message.as_bytes()));
                    out.push('\n');
                }
                BodyOp::Closure { to, id } => {
                    out.push_str("closureval\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&id.to_string());
                    out.push('\n');
                }
                BodyOp::ClosureCall { to, callee, args } => {
                    out.push_str("closurecall\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&callee.to_string());
                    out.push('\t');
                    let listed: Vec<String> = args.iter().map(MetaOperand::encode).collect();
                    out.push_str(&listed.join(","));
                    out.push('\n');
                }
                BodyOp::FnAddr { to, path } => {
                    out.push_str("fnaddr\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(path);
                    out.push('\n');
                }
                BodyOp::FnPtrCall { to, callee, args } => {
                    out.push_str("fnptrcall\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&callee.encode());
                    out.push('\t');
                    let listed: Vec<String> = args.iter().map(MetaOperand::encode).collect();
                    out.push_str(&listed.join(","));
                    out.push('\n');
                }
                BodyOp::AssocFn { to, trait_path, name, self_ty, ty } => {
                    out.push_str("assocfn\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(trait_path);
                    out.push('\t');
                    out.push_str(name);
                    out.push('\t');
                    out.push_str(&self_ty.encode());
                    out.push('\t');
                    out.push_str(&ty.encode());
                    out.push('\n');
                }
                BodyOp::TraitAssocCall { to, trait_path, method, self_ty, type_args, args } => {
                    out.push_str("traitassoc\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(trait_path);
                    out.push('\t');
                    out.push_str(method);
                    out.push('\t');
                    out.push_str(&self_ty.encode());
                    out.push('\t');
                    match type_args.is_empty() {
                        true => out.push('-'),
                        false => {
                            let typed: Vec<String> = type_args.iter().map(MetaTy::encode).collect();
                            out.push_str(&typed.join(","));
                        }
                    }
                    out.push('\t');
                    let listed: Vec<String> = args.iter().map(MetaOperand::encode).collect();
                    out.push_str(&listed.join(","));
                    out.push('\n');
                }
                BodyOp::AssocConst { to, trait_path, name, self_ty, ty } => {
                    out.push_str("assocconst\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(trait_path);
                    out.push('\t');
                    out.push_str(name);
                    out.push('\t');
                    out.push_str(&self_ty.encode());
                    out.push('\t');
                    out.push_str(&ty.encode());
                    out.push('\n');
                }
                BodyOp::Cast { to, value, ty } => {
                    out.push_str("cast\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&value.encode());
                    out.push('\t');
                    out.push_str(&ty.encode());
                    out.push('\n');
                }
                BodyOp::IntrinsicCall { to, code, args } => {
                    out.push_str("intrinsic\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&code.to_string());
                    out.push('\t');
                    let listed: Vec<String> = args.iter().map(MetaOperand::encode).collect();
                    out.push_str(&listed.join(","));
                    out.push('\n');
                }
                BodyOp::StrLit { to, text } => {
                    out.push_str("strlit\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&hex_encode(text.as_bytes()));
                    out.push('\n');
                }
                BodyOp::StringView { to, from, deref, field } => {
                    out.push_str("strview\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&from.to_string());
                    out.push('\t');
                    out.push_str(&place_text(*deref, *field));
                    out.push('\n');
                }
                BodyOp::MakeStr { to, from, deref, field } => {
                    out.push_str("makestr\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&from.to_string());
                    out.push('\t');
                    out.push_str(if *deref { "d" } else { "-" });
                    out.push('\t');
                    match field {
                        Some(at) => out.push_str(&at.to_string()),
                        None => out.push('-'),
                    }
                    out.push('\n');
                }
                BodyOp::VecNew { to, elem } => {
                    out.push_str("vecnew\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&elem.encode());
                    out.push('\n');
                }
                BodyOp::VecWithCapacity { to, elem, cap } => {
                    out.push_str("vecwithcap\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&elem.encode());
                    out.push('\t');
                    out.push_str(&cap.encode());
                    out.push('\n');
                }
                BodyOp::Push { base, value } => {
                    out.push_str("push\t");
                    out.push_str(&base.to_string());
                    out.push('\t');
                    out.push_str(&value.encode());
                    out.push('\n');
                }
                BodyOp::VecInsert { base, deref, field, index, value } => {
                    out.push_str("insert\t");
                    out.push_str(&base.to_string());
                    out.push('\t');
                    out.push_str(&place_text(*deref, *field));
                    out.push('\t');
                    out.push_str(&index.to_string());
                    out.push('\t');
                    out.push_str(&value.to_string());
                    out.push('\n');
                }
                BodyOp::VecRemove { to, base, deref, field, index } => {
                    out.push_str("remove\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&base.to_string());
                    out.push('\t');
                    out.push_str(&place_text(*deref, *field));
                    out.push('\t');
                    out.push_str(&index.to_string());
                    out.push('\n');
                }
                BodyOp::StrToString { to, value } => {
                    out.push_str("strtostring\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&value.encode());
                    out.push('\n');
                }
                BodyOp::SliceRange { to, base, place, start, end, inclusive } => {
                    out.push_str("slicerange\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&base.to_string());
                    out.push('\t');
                    out.push_str(place);
                    out.push('\t');
                    out.push_str(&start.encode());
                    out.push('\t');
                    out.push_str(&end.encode());
                    out.push('\t');
                    out.push_str(if *inclusive { "1" } else { "0" });
                    out.push('\n');
                }
                BodyOp::ElementRef { to, base, place, index } => {
                    out.push_str("elementref\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&base.to_string());
                    out.push('\t');
                    out.push_str(place);
                    out.push('\t');
                    out.push_str(&index.encode());
                    out.push('\n');
                }
                BodyOp::Unary { to, op, value } => {
                    out.push_str("unary\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(op);
                    out.push('\t');
                    out.push_str(&value.encode());
                    out.push('\n');
                }
                BodyOp::BytesLit { to, hex } => {
                    out.push_str("byteslit\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(hex);
                    out.push('\n');
                }
                BodyOp::ConstLit { to, ty, data } => {
                    out.push_str("constlit\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&ty.encode());
                    out.push('\t');
                    out.push_str(&data.encode());
                    out.push('\n');
                }
                BodyOp::ArrayLit { to, items } => {
                    out.push_str("arraylit\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&items.iter().map(MetaOperand::encode).collect::<Vec<_>>().join("|"));
                    out.push('\n');
                }
                BodyOp::MakeSlice { to, base, place, elem, len } => {
                    out.push_str("makeslice\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&base.to_string());
                    out.push('\t');
                    out.push_str(place);
                    out.push('\t');
                    out.push_str(&elem.encode());
                    out.push('\t');
                    out.push_str(&len.to_string());
                    out.push('\n');
                }
                BodyOp::OptionSome { to, value } => {
                    out.push_str("optionsome\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&value.encode());
                    out.push('\n');
                }
                BodyOp::Heap { to, value } => {
                    out.push_str("heap\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&value.encode());
                    out.push('\n');
                }
                BodyOp::FreeBox { from, deref, field } => {
                    out.push_str("freebox\t");
                    out.push_str(&from.to_string());
                    out.push('\t');
                    out.push_str(&place_text(*deref, *field));
                    out.push('\n');
                }
                BodyOp::OptionNone { to, elem } => {
                    out.push_str("optionnone\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&elem.encode());
                    out.push('\n');
                }
                BodyOp::OptionTag { to, from, deref, field, negated } => {
                    out.push_str("optiontag\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&from.to_string());
                    out.push('\t');
                    out.push_str(&place_text(*deref, *field));
                    out.push('\t');
                    out.push_str(match negated {
                        true => "1",
                        false => "0",
                    });
                    out.push('\n');
                }
                BodyOp::OptionPayload { to, from, deref, field } => {
                    out.push_str("optionpayload\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&from.to_string());
                    out.push('\t');
                    out.push_str(&place_text(*deref, *field));
                    out.push('\n');
                }
                BodyOp::OptionAsRef { to, from, deref, field } => {
                    out.push_str("optionasref\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&from.to_string());
                    out.push('\t');
                    out.push_str(&place_text(*deref, *field));
                    out.push('\n');
                }
                BodyOp::Inert { from, deref, field } => {
                    out.push_str("inert\t");
                    out.push_str(&from.to_string());
                    out.push('\t');
                    out.push_str(&place_text(*deref, *field));
                    out.push('\n');
                }
                BodyOp::InertPath { from, place } => {
                    out.push_str("inertpath\t");
                    out.push_str(&from.to_string());
                    out.push('\t');
                    out.push_str(place);
                    out.push('\n');
                }
                BodyOp::Len { to, from, deref, field } => {
                    out.push_str("len\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&from.to_string());
                    out.push('\t');
                    out.push_str(&place_text(*deref, *field));
                    out.push('\n');
                }
                BodyOp::BTreeWalkNew { to, from, deref, field } => {
                    out.push_str("btreewalknew\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&from.to_string());
                    out.push('\t');
                    out.push_str(&place_text(*deref, *field));
                    out.push('\n');
                }
                BodyOp::Index { to, base, deref, field, index } => {
                    out.push_str("index\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&base.to_string());
                    out.push('\t');
                    out.push_str(&place_text(*deref, *field));
                    out.push('\t');
                    out.push_str(&index.encode());
                    out.push('\n');
                }
                BodyOp::Store { into, deref, field, value } => {
                    out.push_str("store\t");
                    out.push_str(&into.to_string());
                    out.push('\t');
                    out.push_str(&place_text(*deref, *field));
                    out.push('\t');
                    out.push_str(&value.encode());
                    out.push('\n');
                }
                BodyOp::StorePath { into, place, value } => {
                    out.push_str("storepath\t");
                    out.push_str(&into.to_string());
                    out.push('\t');
                    out.push_str(place);
                    out.push('\t');
                    out.push_str(&value.encode());
                    out.push('\n');
                }
                BodyOp::ClosureEnv { to, id, env } => {
                    out.push_str("closureenvval\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&id.to_string());
                    out.push('\t');
                    out.push_str(&env.to_string());
                    out.push('\n');
                }
                BodyOp::Aggregate { to, ty, variant, fields } => {
                    out.push_str("aggregate\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&match variant {
                        Some(v) => v.to_string(),
                        None => "-".to_owned(),
                    });
                    out.push('\t');
                    out.push_str(&ty.encode());
                    out.push('\t');
                    let listed: Vec<String> = fields.iter().map(MetaOperand::encode).collect();
                    out.push_str(&listed.join(","));
                    out.push('\n');
                }
                BodyOp::BorrowPath { to, from, place } => {
                    out.push_str("borrowp\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&from.to_string());
                    out.push('\t');
                    out.push_str(place);
                    out.push('\n');
                }
                BodyOp::ReadPath { to, from, place } => {
                    out.push_str("readp\t");
                    out.push_str(&to.to_string());
                    out.push('\t');
                    out.push_str(&from.to_string());
                    out.push('\t');
                    out.push_str(place);
                    out.push('\n');
                }
                BodyOp::PushPath { base, deref, field, value } => {
                    out.push_str("pushpath\t");
                    out.push_str(&base.to_string());
                    out.push('\t');
                    out.push_str(&place_text(*deref, *field));
                    out.push('\t');
                    out.push_str(&value.encode());
                    out.push('\n');
                }
        }
    }
}

/// A byte string as lowercase hex: the one spelling this format has for text that
/// may hold a tab, a newline or a byte that is not UTF-8 at all.
fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from_digit((byte >> 4) as u32, 16).expect("a nibble"));
        out.push(char::from_digit((byte & 0xf) as u32, 16).expect("a nibble"));
    }
    out
}

fn hex_decode(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 {
        return None;
    }
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(text.len() / 2);
    for pair in bytes.chunks(2) {
        let high = (pair[0] as char).to_digit(16)?;
        let low = (pair[1] as char).to_digit(16)?;
        out.push((high * 16 + low) as u8);
    }
    Some(out)
}

/// Where the block goes, in the one record kind it is.
fn write_term(out: &mut String, term: &BodyTerm) {
    match term {
        BodyTerm::Return(None) => out.push_str("return\t-\n"),
        BodyTerm::Return(Some(op)) => {
            out.push_str("return\t");
            if let BodyOp::Const { value, ty, .. } = op {
                out.push_str(&format!("const\t{value}:{}\n", ty.encode()));
                return;
            }
            out.push_str(match op {
                BodyOp::Copy { .. } => "copy",
                BodyOp::Move { .. } => "move",
                // A return operand is a local, and the reader only ever writes
                // those two shapes; anything else is a body this writer should
                // not have been handed.
                BodyOp::Borrow { .. } | BodyOp::Read { .. } | BodyOp::Deref { .. } | BodyOp::Disc { .. } | BodyOp::BoundCall { .. } | BodyOp::BoundCallTys { .. }
                | BodyOp::Binary { .. }
                | BodyOp::IntMethod { .. }
                | BodyOp::Unit { .. }
                | BodyOp::Call { .. }
                | BodyOp::MethodCall { .. }
                | BodyOp::Const { .. }
                | BodyOp::Drop { .. }
                | BodyOp::Panic { .. }
                | BodyOp::PanicFrame { .. }
                | BodyOp::PanicNote { .. }
                | BodyOp::Closure { .. }
                | BodyOp::ClosureCall { .. }
                | BodyOp::FnAddr { .. }
                | BodyOp::AssocCall { .. }
                | BodyOp::TraitAssocCall { .. }
                | BodyOp::AssocConst { .. }
        | BodyOp::FnPtrCall { .. }
        | BodyOp::AssocFn { .. }
                | BodyOp::FnPtrCall { .. }
                | BodyOp::AssocFn { .. }
                | BodyOp::Cast { .. }
                | BodyOp::IntrinsicCall { .. }
                | BodyOp::MakeStr { .. }
                | BodyOp::VecNew { .. }
                | BodyOp::VecWithCapacity { .. }
                | BodyOp::Push { .. }
                | BodyOp::VecInsert { .. }
                | BodyOp::VecRemove { .. }
                | BodyOp::SliceRange { .. }
                | BodyOp::ElementRef { .. }
                | BodyOp::Unary { .. }
                | BodyOp::BytesLit { .. }
                | BodyOp::ConstLit { .. }
                | BodyOp::ArrayLit { .. }
                | BodyOp::MakeSlice { .. }
                | BodyOp::OptionSome { .. }
        | BodyOp::Heap { .. }
                | BodyOp::FreeBox { .. }
                | BodyOp::OptionNone { .. }
                | BodyOp::OptionTag { .. }
                | BodyOp::OptionPayload { .. }
        | BodyOp::OptionAsRef { .. }
                | BodyOp::Inert { .. }
                | BodyOp::InertPath { .. }
                | BodyOp::Len { .. }
                | BodyOp::BTreeWalkNew { .. }
                | BodyOp::Index { .. }
                | BodyOp::Store { .. }
                | BodyOp::StorePath { .. }
                | BodyOp::ClosureEnv { .. }
                | BodyOp::Aggregate { .. }
                | BodyOp::BorrowPath { .. }
                | BodyOp::ReadPath { .. }
                | BodyOp::PushPath { .. } | BodyOp::StrLit { .. } | BodyOp::StringView { .. } | BodyOp::StrToString { .. } => "",
            });
            out.push('\t');
            out.push_str(&op_from(op).to_string());
            out.push('\n');
        }
        BodyTerm::Goto(bb) => {
            out.push_str("goto\t");
            out.push_str(&bb.to_string());
            out.push('\n');
        }
        BodyTerm::Switch { cond, then_bb, else_bb } => {
            out.push_str("switch\t");
            out.push_str(&cond.to_string());
            out.push('\t');
            out.push_str(&then_bb.to_string());
            out.push('\t');
            out.push_str(&else_bb.to_string());
            out.push('\n');
        }
        BodyTerm::Unreachable => out.push_str("unreachable\n"),
    }
}

fn op_is_move(op: &BodyOp) -> bool {
    matches!(op, BodyOp::Move { .. })
}

fn op_from(op: &BodyOp) -> u32 {
    match op {
        BodyOp::Copy { from, .. } | BodyOp::Move { from, .. } => *from,
        // `op_from` is asked about a return operand, which this writer only ever
        // spells as a copy or a move.
        BodyOp::Borrow { .. } | BodyOp::Read { .. } | BodyOp::Deref { .. } | BodyOp::Disc { .. } | BodyOp::BoundCall { .. } | BodyOp::BoundCallTys { .. }
        | BodyOp::Binary { .. }
        | BodyOp::IntMethod { .. }
        | BodyOp::Unit { .. }
        | BodyOp::Call { .. }
        | BodyOp::MethodCall { .. }
        | BodyOp::Const { .. }
        | BodyOp::Drop { .. }
        | BodyOp::Panic { .. }
                | BodyOp::PanicFrame { .. }
                | BodyOp::PanicNote { .. }
        | BodyOp::Closure { .. }
        | BodyOp::ClosureCall { .. }
        | BodyOp::FnAddr { .. }
        | BodyOp::AssocCall { .. }
        | BodyOp::TraitAssocCall { .. }
        | BodyOp::AssocConst { .. }
        | BodyOp::FnPtrCall { .. }
        | BodyOp::AssocFn { .. }
        | BodyOp::Cast { .. }
        | BodyOp::IntrinsicCall { .. }
        | BodyOp::MakeStr { .. }
        | BodyOp::VecNew { .. }
        | BodyOp::VecWithCapacity { .. }
        | BodyOp::Push { .. }
        | BodyOp::VecInsert { .. }
        | BodyOp::VecRemove { .. }
        | BodyOp::SliceRange { .. }
        | BodyOp::ElementRef { .. }
        | BodyOp::Unary { .. }
        | BodyOp::BytesLit { .. }
        | BodyOp::ConstLit { .. }
        | BodyOp::ArrayLit { .. }
        | BodyOp::MakeSlice { .. }
        | BodyOp::OptionSome { .. }
        | BodyOp::Heap { .. }
                | BodyOp::FreeBox { .. }
        | BodyOp::OptionNone { .. }
        | BodyOp::OptionTag { .. }
        | BodyOp::OptionPayload { .. }
        | BodyOp::OptionAsRef { .. }
        | BodyOp::Inert { .. }
                | BodyOp::InertPath { .. }
        | BodyOp::Len { .. }
                | BodyOp::BTreeWalkNew { .. }
        | BodyOp::Index { .. }
        | BodyOp::Store { .. }
        | BodyOp::StorePath { .. }
        | BodyOp::ClosureEnv { .. }
        | BodyOp::Aggregate { .. }
        | BodyOp::BorrowPath { .. }
        | BodyOp::ReadPath { .. }
        | BodyOp::PushPath { .. } | BodyOp::StrLit { .. } | BodyOp::StringView { .. } | BodyOp::StrToString { .. } => u32::MAX,
    }
}

/// One body while its records are being read: its blocks are pairs until the body
/// ends, because a block whose terminator never arrives is a body this reader must
/// refuse rather than one it can hand a reader a block for.
struct BodyBuilder {
    path: String,
    params: u32,
    ret: MetaTy,
    locals: Vec<MetaTy>,
    releases: Vec<CarriedRelease>,
    blocks: Vec<(Vec<BodyOp>, Option<BodyTerm>)>,
    closures: Vec<CarriedClosure>,
    globals: Vec<CarriedGlobal>,
}

/// End the body being read: every block has its terminator, and every terminator
/// names a block and a local this body has.
///
/// The ranges are checked here rather than at the instantiation because a reader
/// that indexed past its own tables would crash the compiler over a corrupt file,
/// and a compiler that crashes on a dependency is worse than one that refuses it.
fn seal(open: &mut Option<BodyBuilder>, file: &mut BodyFile) -> Result<(), MetaError> {
    let Some(builder) = open.take() else { return Ok(()) };
    let path = builder.path.clone();
    let block_count = builder.blocks.len();
    let broken = |why: &str| MetaError::Record(format!("body `{path}` ({block_count} blocks): {why}"));
    let count = builder.blocks.len() as u32;
    let locals = builder.locals.len() as u32;
    let mut blocks = Vec::with_capacity(builder.blocks.len());
    for (ops, term) in builder.blocks {
        let term = term.ok_or_else(|| broken("a block whose terminator never arrives"))?;
        let placed = match &term {
            BodyTerm::Return(None) | BodyTerm::Unreachable => true,
            BodyTerm::Return(Some(op)) => match op {
                BodyOp::Copy { from, .. } | BodyOp::Move { from, .. } => *from < locals,
                // A constant names no local, so there is no range to check.
                BodyOp::Const { .. } => true,
                BodyOp::Borrow { .. } | BodyOp::Read { .. } | BodyOp::Deref { .. } | BodyOp::Disc { .. } | BodyOp::BoundCall { .. } | BodyOp::BoundCallTys { .. }
                | BodyOp::Binary { .. }
                | BodyOp::IntMethod { .. }
                | BodyOp::Unit { .. }
                | BodyOp::Call { .. }
                | BodyOp::MethodCall { .. }
                | BodyOp::Drop { .. }
                | BodyOp::Panic { .. }
                | BodyOp::PanicFrame { .. }
                | BodyOp::PanicNote { .. }
                | BodyOp::Closure { .. }
                | BodyOp::ClosureCall { .. }
                | BodyOp::FnAddr { .. }
                | BodyOp::AssocCall { .. }
                | BodyOp::TraitAssocCall { .. }
                | BodyOp::AssocConst { .. }
        | BodyOp::FnPtrCall { .. }
        | BodyOp::AssocFn { .. }
                | BodyOp::FnPtrCall { .. }
                | BodyOp::AssocFn { .. }
                | BodyOp::Cast { .. }
                | BodyOp::IntrinsicCall { .. }
                | BodyOp::MakeStr { .. }
                | BodyOp::VecNew { .. }
                | BodyOp::VecWithCapacity { .. }
                | BodyOp::Push { .. }
                | BodyOp::VecInsert { .. }
                | BodyOp::VecRemove { .. }
                | BodyOp::SliceRange { .. }
                | BodyOp::ElementRef { .. }
                | BodyOp::Unary { .. }
                | BodyOp::BytesLit { .. }
                | BodyOp::ConstLit { .. }
                | BodyOp::ArrayLit { .. }
                | BodyOp::MakeSlice { .. }
                | BodyOp::OptionSome { .. }
        | BodyOp::Heap { .. }
                | BodyOp::FreeBox { .. }
                | BodyOp::OptionNone { .. }
                | BodyOp::OptionTag { .. }
                | BodyOp::OptionPayload { .. }
        | BodyOp::OptionAsRef { .. }
                | BodyOp::Inert { .. }
                | BodyOp::InertPath { .. }
                | BodyOp::Len { .. }
                | BodyOp::BTreeWalkNew { .. }
                | BodyOp::Index { .. }
                | BodyOp::Store { .. }
                | BodyOp::StorePath { .. }
                | BodyOp::ClosureEnv { .. }
                | BodyOp::Aggregate { .. }
                | BodyOp::BorrowPath { .. }
                | BodyOp::ReadPath { .. }
                | BodyOp::PushPath { .. } | BodyOp::StrLit { .. } | BodyOp::StringView { .. } | BodyOp::StrToString { .. } => false,
            },
            BodyTerm::Goto(bb) => *bb < count,
            BodyTerm::Switch { cond, then_bb, else_bb } => *cond < locals && *then_bb < count && *else_bb < count,
        };
        if !placed {
            return Err(broken("a jump or a branch that names a block or a local this body does not have"));
        }
        blocks.push(CarriedBlock { ops, term });
    }
    // A release row names a local this body has, and the two locals it reads are
    // locals of the body as well: a row pointing outside the table is a file this
    // reader can only refuse.
    for release in &builder.releases {
        let inside = |at: Option<u32>| at.is_none_or(|at| at < locals);
        if release.local >= locals || !inside(release.flag) || !inside(release.from) {
            return Err(broken("a release that names a local this body does not have"));
        }
    }
    file.bodies.push(CarriedBody {
        path: builder.path,
        params: builder.params,
        ret: builder.ret,
        locals: builder.locals,
        blocks,
        releases: builder.releases,
        closures: builder.closures,
        globals: builder.globals,
    });
    Ok(())
}

/// The block a statement record belongs to, opened implicitly for a one-block file
/// and never for this version: a `BUSTYBODY4` statement before its `block` record
/// is a file whose blocks this reader cannot place.
fn current<'a>(
    open: &'a mut Option<BodyBuilder>,
    one_block: bool,
    line: &str,
) -> Result<&'a mut (Vec<BodyOp>, Option<BodyTerm>), MetaError> {
    let body = open.as_mut().ok_or_else(|| MetaError::Record(line.to_owned()))?;
    if body.blocks.is_empty() {
        if !one_block {
            return Err(MetaError::Record(line.to_owned()));
        }
        body.blocks.push((Vec::new(), None));
    }
    Ok(body.blocks.last_mut().expect("a block was just opened"))
}

pub fn read_bodies(bytes: &[u8]) -> Result<BodyFile, MetaError> {
    let text = std::str::from_utf8(bytes).map_err(|_| MetaError::Corrupt)?;
    let mut lines = text.lines();
    let magic = lines.next().ok_or(MetaError::Corrupt)?;
    // The previous version's file is one block whose statements and `return` this
    // reader still spells exactly: it is the same body with `block 0` left implicit.
    let one_block = match BODY_VERSIONS.iter().find(|(written, _)| *written == magic) {
        Some((_, BodyVersion::Current | BodyVersion::Reads)) => false,
        Some((_, BodyVersion::OneBlock)) => true,
        Some((_, BodyVersion::Stale(wrote))) => {
            return Err(MetaError::Record(format!(
                "the file is `{magic}`, written {wrote}, and this reader is `{BODY_MAGIC}`: it is refused as stale rather than guessed at"
            )))
        }
        None => return Err(MetaError::Corrupt),
    };
    let mut file = BodyFile::default();
    let mut open: Option<BodyBuilder> = None;
    // The physical line, so a reader looking at the file finds it: the magic is
    // line 1 and an empty line still advances the count.
    let mut line_no = 1usize;
    for line in lines {
        line_no += 1;
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split('\t');
        match parts.next() {
            Some("withheld") => {
                seal(&mut open, &mut file)?;
                let path = parts.next().ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let why = parts.next().unwrap_or("").to_owned();
                file.withheld.push(WithheldBody { path: path.to_owned(), why });
            }
            Some("body") => {
                seal(&mut open, &mut file)?;
                let path = parts.next().ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let params = parts
                    .next()
                    .and_then(|text| text.parse::<u32>().ok())
                    .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let ret = MetaTy::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                open = Some(BodyBuilder {
                    path: path.to_owned(),
                    params,
                    ret,
                    locals: Vec::new(),
                    releases: Vec::new(),
                    blocks: Vec::new(),
                    closures: Vec::new(),
                    globals: Vec::new(),
                });
            }
            Some("local") => {
                let body = open.as_mut().ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let ty = MetaTy::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                body.locals.push(ty);
            }
            Some("block") => {
                let at = parts
                    .next()
                    .and_then(|text| text.parse::<u32>().ok())
                    .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let body = open.as_mut().ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                // Blocks are written in index order and never skip one: a file
                // that names block 3 as its second block has blocks this reader
                // cannot place.
                if at as usize != body.blocks.len() {
                    return Err(MetaError::Record(format!("line {line_no}: {line}")));
                }
                body.blocks.push((Vec::new(), None));
            }
            Some("global") => {
                let local = parts.next().and_then(|text| text.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let data = MetaData::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let body = open.as_mut().ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                body.globals.push(CarriedGlobal { local, data });
            }
            Some("release") => {
                let number = |parts: &mut std::str::Split<'_, char>| {
                    parts.next().and_then(|text| text.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))
                };
                let local = number(&mut parts)?;
                let optional = |parts: &mut std::str::Split<'_, char>| match parts.next() {
                    Some("-") | None => Some(None),
                    Some(text) => text.parse::<u32>().ok().map(Some),
                };
                let flag = optional(&mut parts).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let from = optional(&mut parts).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let body = open.as_mut().ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                body.releases.push(CarriedRelease { local, flag, from });
            }
            Some("drop") => {
                let from = parts
                    .next()
                    .and_then(|text| text.parse::<u32>().ok())
                    .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (deref, field) =
                    read_place(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let cursor = match parts.next().unwrap_or("-") {
                    "-" => None,
                    text => Some(text.parse::<u32>().map_err(|_| MetaError::Record(format!("line {line_no}: {line}")))?),
                };
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::Drop { from, deref, field, cursor });
            }
            Some("bound") => {
                let field = |parts: &mut std::str::Split<'_, char>| parts.next().map(str::to_owned);
                let mut parts = line.split('\t');
                parts.next();
                let number = |parts: &mut std::str::Split<'_, char>, line: &str| {
                    parts.next().and_then(|text| text.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))
                };
                let to = number(&mut parts, line)?;
                let self_local = number(&mut parts, line)?;
                let trait_path = field(&mut parts).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let method = field(&mut parts).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let self_ty = MetaTy::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let autoref = match parts.next().unwrap_or("") {
                    "-" => None,
                    "&" => Some(false),
                    "&mut" => Some(true),
                    _ => return Err(MetaError::Record(format!("line {line_no}: {line}"))),
                };
                let listed = parts.next().unwrap_or("");
                let mut args = Vec::new();
                for text in listed.split(',') {
                    if text.is_empty() {
                        continue;
                    }
                    args.push(text.parse::<u32>().map_err(|_| MetaError::Record(format!("line {line_no}: {line}")))?);
                }
                let trait_args = match parts.next().unwrap_or("-") {
                    "-" => Vec::new(),
                    field => decode_ty_list(field).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?,
                };
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::BoundCall { to, self_local, trait_path, method, self_ty, autoref, args, trait_args });
            }
            Some("boundtys") => {
                let field = |parts: &mut std::str::Split<'_, char>| parts.next().map(str::to_owned);
                let number = |parts: &mut std::str::Split<'_, char>| {
                    parts.next().and_then(|text| text.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))
                };
                let to = number(&mut parts)?;
                let self_local = number(&mut parts)?;
                let trait_path = field(&mut parts).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let method = field(&mut parts).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let self_ty = MetaTy::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let type_args = match parts.next().unwrap_or("-") {
                    "-" => Vec::new(),
                    field => decode_ty_list(field).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?,
                };
                let autoref = match parts.next().unwrap_or("") {
                    "-" => None,
                    "&" => Some(false),
                    "&mut" => Some(true),
                    _ => return Err(MetaError::Record(format!("line {line_no}: {line}"))),
                };
                let mut args = Vec::new();
                for text in parts.next().unwrap_or("").split(',') {
                    if text.is_empty() {
                        continue;
                    }
                    args.push(MetaOperand::decode(text).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?);
                }
                let trait_args = match parts.next().unwrap_or("-") {
                    "-" => Vec::new(),
                    field => decode_ty_list(field).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?,
                };
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::BoundCallTys { to, self_local, trait_path, method, self_ty, type_args, autoref, args, trait_args });
            }
            Some("closure") => {
                // A closure's own body, as a hex-encoded body file of its own: the
                // nested read is this reader, so nesting needs no second grammar.
                let kind = parts.next().ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?.to_owned();
                let first = parts.next().unwrap_or("").to_owned();
                let (capture_text, payload_text) = match parts.next() {
                    Some(payload) => (first, payload.to_owned()),
                    None => ("-".to_owned(), first),
                };
                let mut captures = Vec::new();
                if capture_text != "-" {
                    for entry in capture_text.split(';') {
                        let mut pieces = entry.split('|');
                        let ty = MetaTy::decode(pieces.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                        let by_ref = pieces.next().unwrap_or("0") == "1";
                        let mutable = pieces.next().unwrap_or("0") == "1";
                        captures.push(CarriedCapture { ty, by_ref, mutable });
                    }
                }
                let payload = hex_decode(&payload_text).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let nested = read_bodies(&payload).map_err(|_| MetaError::Record(format!("line {line_no}: {line}")))?;
                if nested.bodies.len() != 1 || !nested.withheld.is_empty() {
                    return Err(MetaError::Record(format!("line {line_no}: {line}")));
                }
                let mut nested = nested;
                let body = nested.bodies.remove(0);
                let closure = CarriedClosure { kind, captures, body };
                let open = open.as_mut().ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                open.closures.push(closure);
            }
            Some("closureval") => {
                let number = |parts: &mut std::str::Split<'_, char>| {
                    parts.next().and_then(|text| text.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))
                };
                let to = number(&mut parts)?;
                let id = number(&mut parts)?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::Closure { to, id });
            }
            Some("closurecall") => {
                let number = |parts: &mut std::str::Split<'_, char>| {
                    parts.next().and_then(|text| text.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))
                };
                let to = number(&mut parts)?;
                let callee = number(&mut parts)?;
                let mut args = Vec::new();
                for text in parts.next().unwrap_or("").split(',') {
                    if text.is_empty() {
                        continue;
                    }
                    args.push(MetaOperand::decode(text).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?);
                }
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::ClosureCall { to, callee, args });
            }
            Some("strtostring") => {
                let to = parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let value = MetaOperand::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::StrToString { to, value });
            }
            Some("slicerange") => {
                let number = |parts: &mut std::str::Split<'_, char>| {
                    parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))
                };
                let to = number(&mut parts)?;
                let base = number(&mut parts)?;
                let place = parts.next().unwrap_or("-").to_owned();
                let start = MetaOperand::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let end = MetaOperand::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let inclusive = match parts.next().unwrap_or("0") {
                    "1" => true,
                    "0" => false,
                    _ => return Err(MetaError::Record(format!("line {line_no}: {line}"))),
                };
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::SliceRange { to, base, place, start, end, inclusive });
            }
            Some("elementref") => {
                let number = |parts: &mut std::str::Split<'_, char>| {
                    parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))
                };
                let to = number(&mut parts)?;
                let base = number(&mut parts)?;
                let place = parts.next().unwrap_or("-").to_owned();
                let index = MetaOperand::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::ElementRef { to, base, place, index });
            }
            Some("unary") => {
                let to = parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let op = parts.next().unwrap_or("").to_owned();
                let value = MetaOperand::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::Unary { to, op, value });
            }
            Some("byteslit") => {
                let to = parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let hex = parts.next().unwrap_or("").to_owned();
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::BytesLit { to, hex });
            }
            Some("constlit") => {
                let to = parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let ty = MetaTy::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let data = MetaData::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::ConstLit { to, ty, data });
            }
            Some("arraylit") => {
                let to = parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let items_field = parts.next().unwrap_or("");
                let items = if items_field.is_empty() {
                    Vec::new()
                } else {
                    items_field
                        .split('|')
                        .map(|item| MetaOperand::decode(item).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}"))))
                        .collect::<Result<Vec<_>, _>>()?
                };
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::ArrayLit { to, items });
            }
            Some("makeslice") => {
                let number = |parts: &mut std::str::Split<'_, char>| {
                    parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))
                };
                let to = number(&mut parts)?;
                let base = number(&mut parts)?;
                let place = parts.next().unwrap_or("-").to_owned();
                let elem = MetaTy::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let len = parts.next().and_then(|t| t.parse::<u64>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::MakeSlice { to, base, place, elem, len });
            }
            Some("optionsome") => {
                let to = parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let value = MetaOperand::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::OptionSome { to, value });
            }
            Some("heap") => {
                let to = parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let value = MetaOperand::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::Heap { to, value });
            }
            Some("optionnone") => {
                let to = parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let elem = MetaTy::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::OptionNone { to, elem });
            }
            Some("optionasref") => {
                let number = |parts: &mut std::str::Split<'_, char>| {
                    parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))
                };
                let to = number(&mut parts)?;
                let from = number(&mut parts)?;
                let (deref, field) = read_place(parts.next().unwrap_or("-")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::OptionAsRef { to, from, deref, field });
            }
            Some("optiontag") | Some("optionpayload") => {
                let tag = line.starts_with("optiontag");
                let number = |parts: &mut std::str::Split<'_, char>| {
                    parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))
                };
                let to = number(&mut parts)?;
                let from = number(&mut parts)?;
                let (deref, field) = read_place(parts.next().unwrap_or("-")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                if tag {
                    let negated = match parts.next().unwrap_or("0") {
                        "1" => true,
                        "0" => false,
                        _ => return Err(MetaError::Record(format!("line {line_no}: {line}"))),
                    };
                    ops.push(BodyOp::OptionTag { to, from, deref, field, negated });
                } else {
                    ops.push(BodyOp::OptionPayload { to, from, deref, field });
                }
            }
            Some("inert") => {
                let from = parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (deref, field) = read_place(parts.next().unwrap_or("-")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::Inert { from, deref, field });
            }
            Some("inertpath") => {
                let from = parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let place = parts.next().unwrap_or("-").to_owned();
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::InertPath { from, place });
            }
            Some("freebox") => {
                let from = parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (deref, field) = read_place(parts.next().unwrap_or("-")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::FreeBox { from, deref, field });
            }
            Some("len") => {
                let number = |parts: &mut std::str::Split<'_, char>| {
                    parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))
                };
                let to = number(&mut parts)?;
                let from = number(&mut parts)?;
                let (deref, field) = read_place(parts.next().unwrap_or("-")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::Len { to, from, deref, field });
            }
            Some("btreewalknew") => {
                let number = |parts: &mut std::str::Split<'_, char>| {
                    parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))
                };
                let to = number(&mut parts)?;
                let from = number(&mut parts)?;
                let (deref, field) = read_place(parts.next().unwrap_or("-")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::BTreeWalkNew { to, from, deref, field });
            }
            Some("index") => {
                let number = |parts: &mut std::str::Split<'_, char>| {
                    parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))
                };
                let to = number(&mut parts)?;
                let base = number(&mut parts)?;
                let (deref, field) = read_place(parts.next().unwrap_or("-")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let index = MetaOperand::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::Index { to, base, deref, field, index });
            }
            Some("store") => {
                let into = parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (deref, field) = read_place(parts.next().unwrap_or("-")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let value = MetaOperand::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::Store { into, deref, field, value });
            }
            Some("storepath") => {
                let into = parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let place = parts.next().unwrap_or("-").to_owned();
                let value = MetaOperand::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::StorePath { into, place, value });
            }
            Some("closureenvval") => {
                let number = |parts: &mut std::str::Split<'_, char>| {
                    parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))
                };
                let to = number(&mut parts)?;
                let id = number(&mut parts)?;
                let env = number(&mut parts)?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::ClosureEnv { to, id, env });
            }
            Some("aggregate") => {
                let number = |parts: &mut std::str::Split<'_, char>| {
                    parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))
                };
                let to = number(&mut parts)?;
                let variant = match parts.next().unwrap_or("-") {
                    "-" => None,
                    text => Some(text.parse::<u32>().map_err(|_| MetaError::Record(format!("line {line_no}: {line}")))?),
                };
                let ty = MetaTy::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let mut fields = Vec::new();
                for text in parts.next().unwrap_or("").split(',') {
                    if text.is_empty() {
                        continue;
                    }
                    fields.push(MetaOperand::decode(text).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?);
                }
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::Aggregate { to, ty, variant, fields });
            }
            Some("borrowp") | Some("readp") => {
                let number = |parts: &mut std::str::Split<'_, char>| {
                    parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))
                };
                let to = number(&mut parts)?;
                let from = number(&mut parts)?;
                let place = parts.next().unwrap_or("").to_owned();
                let (ops, _) = current(&mut open, one_block, line)?;
                if line.starts_with("borrowp") {
                    ops.push(BodyOp::BorrowPath { to, from, place });
                } else {
                    ops.push(BodyOp::ReadPath { to, from, place });
                }
            }
            Some("pushpath") => {
                let base = parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (deref, field) = read_place(parts.next().unwrap_or("-")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let value = MetaOperand::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::PushPath { base, deref, field, value });
            }
            Some("copy") | Some("move") => {
                let copy = line.starts_with("copy");
                let to = parts
                    .next()
                    .and_then(|text| text.parse::<u32>().ok())
                    .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let from = parts
                    .next()
                    .and_then(|text| text.parse::<u32>().ok())
                    .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(match copy {
                    true => BodyOp::Copy { to, from },
                    false => BodyOp::Move { to, from },
                });
            }
            Some("call") => {
                let to = parts
                    .next()
                    .and_then(|text| text.parse::<u32>().ok())
                    .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let path = parts.next().ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?.to_owned();
                // `-` for a monomorphic callee. A three-field record is a
                // `BUSTYBODY3` file's, and that magic is refused before this reader
                // ever sees one: the field is an argument list there.
                let type_args = match parts.next() {
                    Some("-") => Vec::new(),
                    Some(field) => decode_ty_list(field).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?,
                    None => return Err(MetaError::Record(format!("line {line_no}: {line}"))),
                };
                let listed = parts.next().unwrap_or("");
                let mut args = Vec::new();
                for text in listed.split(',') {
                    if text.is_empty() {
                        continue;
                    }
                    args.push(MetaOperand::decode(text).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?);
                }
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::Call { to, path, type_args, args });
            }
            Some("methodcall") => {
                let number = |parts: &mut std::str::Split<'_, char>| {
                    parts.next().and_then(|text| text.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))
                };
                let to = number(&mut parts)?;
                let self_local = number(&mut parts)?;
                let self_ty = MetaTy::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let method = parts.next().ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?.to_owned();
                let type_args = match parts.next().unwrap_or("-") {
                    "-" => Vec::new(),
                    field => decode_ty_list(field).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?,
                };
                let autoref = match parts.next().unwrap_or("") {
                    "-" => None,
                    "&" => Some(false),
                    "&mut" => Some(true),
                    _ => return Err(MetaError::Record(format!("line {line_no}: {line}"))),
                };
                let mut args = Vec::new();
                for text in parts.next().unwrap_or("").split(',') {
                    if text.is_empty() {
                        continue;
                    }
                    args.push(MetaOperand::decode(text).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?);
                }
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::MethodCall { to, self_local, self_ty, method, type_args, autoref, args });
            }
            Some("traitassoc") => {
                let number = |parts: &mut std::str::Split<'_, char>| {
                    parts.next().and_then(|text| text.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))
                };
                let to = number(&mut parts)?;
                let trait_path = parts.next().ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?.to_owned();
                let method = parts.next().ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?.to_owned();
                let self_ty = MetaTy::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let type_args = match parts.next().unwrap_or("-") {
                    "-" => Vec::new(),
                    field => decode_ty_list(field).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?,
                };
                let mut args = Vec::new();
                for text in parts.next().unwrap_or("").split(',') {
                    if text.is_empty() {
                        continue;
                    }
                    args.push(MetaOperand::decode(text).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?);
                }
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::TraitAssocCall { to, trait_path, method, self_ty, type_args, args });
            }
            Some("fnaddr") => {
                let to = parts
                    .next()
                    .and_then(|text| text.parse::<u32>().ok())
                    .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let path = parts.next().ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?.to_owned();
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::FnAddr { to, path });
            }
            Some("fnptrcall") => {
                let number = |parts: &mut std::str::Split<'_, char>| {
                    parts.next().and_then(|text| text.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))
                };
                let to = number(&mut parts)?;
                let callee = MetaOperand::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let mut args = Vec::new();
                for text in parts.next().unwrap_or("").split(',') {
                    if text.is_empty() {
                        continue;
                    }
                    args.push(MetaOperand::decode(text).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?);
                }
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::FnPtrCall { to, callee, args });
            }
            Some("assocfn") => {
                let to = parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let trait_path = parts.next().ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?.to_owned();
                let name = parts.next().ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?.to_owned();
                let self_ty = MetaTy::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let ty = MetaTy::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::AssocFn { to, trait_path, name, self_ty, ty });
            }
            Some("assocconst") => {
                let to = parts
                    .next()
                    .and_then(|text| text.parse::<u32>().ok())
                    .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let trait_path = parts.next().ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?.to_owned();
                let name = parts.next().ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?.to_owned();
                let self_ty = MetaTy::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let ty = MetaTy::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::AssocConst { to, trait_path, name, self_ty, ty });
            }
            Some("cast") => {
                let to = parts
                    .next()
                    .and_then(|text| text.parse::<u32>().ok())
                    .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let value = MetaOperand::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let ty = MetaTy::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::Cast { to, value, ty });
            }
            Some("intrinsic") => {
                let to = parts
                    .next()
                    .and_then(|text| text.parse::<u32>().ok())
                    .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let code = parts
                    .next()
                    .and_then(|text| text.parse::<u8>().ok())
                    .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let mut args = Vec::new();
                for text in parts.next().unwrap_or("").split(',') {
                    if text.is_empty() {
                        continue;
                    }
                    args.push(MetaOperand::decode(text).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?);
                }
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::IntrinsicCall { to, code, args });
            }
            Some("strlit") => {
                let to = parts
                    .next()
                    .and_then(|text| text.parse::<u32>().ok())
                    .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let bytes = hex_decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let text = String::from_utf8(bytes).map_err(|_| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::StrLit { to, text });
            }
            Some("strview") => {
                let to = parts
                    .next()
                    .and_then(|text| text.parse::<u32>().ok())
                    .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let from = parts
                    .next()
                    .and_then(|text| text.parse::<u32>().ok())
                    .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (deref, field) = read_place(parts.next().unwrap_or("-")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::StringView { to, from, deref, field });
            }
            Some("makestr") => {
                let to = parts
                    .next()
                    .and_then(|text| text.parse::<u32>().ok())
                    .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let from = parts
                    .next()
                    .and_then(|text| text.parse::<u32>().ok())
                    .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let deref = match parts.next().unwrap_or("-") {
                    "d" => true,
                    "-" => false,
                    _ => return Err(MetaError::Record(format!("line {line_no}: {line}"))),
                };
                let field = match parts.next().unwrap_or("-") {
                    "-" => None,
                    text => Some(text.parse::<u32>().map_err(|_| MetaError::Record(format!("line {line_no}: {line}")))?),
                };
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::MakeStr { to, from, deref, field });
            }
            Some("vecnew") => {
                let to = parts
                    .next()
                    .and_then(|text| text.parse::<u32>().ok())
                    .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let elem = MetaTy::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::VecNew { to, elem });
            }
            Some("vecwithcap") => {
                let to = parts
                    .next()
                    .and_then(|text| text.parse::<u32>().ok())
                    .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let elem = MetaTy::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let cap = MetaOperand::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::VecWithCapacity { to, elem, cap });
            }
            Some("push") => {
                let base = parts
                    .next()
                    .and_then(|text| text.parse::<u32>().ok())
                    .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let value = MetaOperand::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::Push { base, value });
            }
            Some("insert") => {
                let number = |parts: &mut std::str::Split<'_, char>| {
                    parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))
                };
                let base = number(&mut parts)?;
                let (deref, field) = read_place(parts.next().unwrap_or("-")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let index = number(&mut parts)?;
                let value = number(&mut parts)?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::VecInsert { base, deref, field, index, value });
            }
            Some("remove") => {
                let number = |parts: &mut std::str::Split<'_, char>| {
                    parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))
                };
                let to = number(&mut parts)?;
                let base = number(&mut parts)?;
                let (deref, field) = read_place(parts.next().unwrap_or("-")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let index = number(&mut parts)?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::VecRemove { to, base, deref, field, index });
            }
            Some("assoccall") => {
                let to = parts
                    .next()
                    .and_then(|text| text.parse::<u32>().ok())
                    .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let self_ty = MetaTy::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let method = parts.next().ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?.to_owned();
                let type_args = match parts.next().unwrap_or("-") {
                    "-" => Vec::new(),
                    field => decode_ty_list(field).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?,
                };
                let mut args = Vec::new();
                for text in parts.next().unwrap_or("").split(',') {
                    if text.is_empty() {
                        continue;
                    }
                    args.push(MetaOperand::decode(text).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?);
                }
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::AssocCall { to, self_ty, method, type_args, args });
            }
            Some("const") => {
                let to = parts
                    .next()
                    .and_then(|text| text.parse::<u32>().ok())
                    .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let value = parts
                    .next()
                    .and_then(|text| text.parse::<i128>().ok())
                    .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let ty = MetaTy::decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::Const { to, value, ty });
            }
            Some("unit") => {
                let to = parts
                    .next()
                    .and_then(|text| text.parse::<u32>().ok())
                    .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::Unit { to });
            }
            Some("binary") => {
                let number = |parts: &mut std::str::Split<'_, char>| {
                    parts.next().and_then(|text| text.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))
                };
                let to = number(&mut parts)?;
                let op = parts.next().ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?.to_owned();
                let left = MetaOperand::decode(parts.next().ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?)
                    .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let right = MetaOperand::decode(parts.next().ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?)
                    .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::Binary { to, op, left, right });
            }
            Some("intmethod") => {
                let number = |parts: &mut std::str::Split<'_, char>| {
                    parts.next().and_then(|text| text.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))
                };
                let to = number(&mut parts)?;
                let op = parts.next().ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?.to_owned();
                let value = MetaOperand::decode(parts.next().ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?)
                    .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let optional = |parts: &mut std::str::Split<'_, char>| -> Result<Option<MetaOperand>, MetaError> {
                    let field = parts.next().ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                    match field {
                        "-" => Ok(None),
                        other => MetaOperand::decode(other)
                            .map(Some)
                            .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}"))),
                    }
                };
                let arg = optional(&mut parts)?;
                let arg2 = optional(&mut parts)?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::IntMethod { to, op, value, arg, arg2 });
            }
            Some("panic") => {
                let to = parts
                    .next()
                    .and_then(|text| text.parse::<u32>().ok())
                    .ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let at = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?.to_owned();
                let message = hex_decode(parts.next().unwrap_or("")).ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let message = String::from_utf8(message).map_err(|_| MetaError::Record(line.to_owned()))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::Panic { to, at, message });
            }
            Some("panicframe") => {
                let to = parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::PanicFrame { to });
            }
            Some("panicnote") => {
                let to = parts.next().and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::PanicNote { to });
            }
            Some("borrow") | Some("read") => {
                let borrow = line.starts_with("borrow");
                let number = |parts: &mut std::str::Split<'_, char>| {
                    parts.next().and_then(|text| text.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))
                };
                let to = number(&mut parts)?;
                let from = number(&mut parts)?;
                let (deref, field) = read_place(parts.next().unwrap_or("-")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(match borrow {
                    true => BodyOp::Borrow { to, from, deref, field },
                    false => BodyOp::Read { to, from, deref, field },
                });
            }
            Some("deref") => {
                let to = parts
                    .next()
                    .and_then(|text| text.parse::<u32>().ok())
                    .ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let from = parts
                    .next()
                    .and_then(|text| text.parse::<u32>().ok())
                    .ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::Deref { to, from });
            }
            Some("disc") => {
                let number = |parts: &mut std::str::Split<'_, char>| {
                    parts.next().and_then(|text| text.parse::<u32>().ok()).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))
                };
                let to = number(&mut parts)?;
                let from = number(&mut parts)?;
                let (deref, field) = read_place(parts.next().unwrap_or("-")).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                let (ops, _) = current(&mut open, one_block, line)?;
                ops.push(BodyOp::Disc { to, from, deref, field });
            }
            // The four terminators. Each closes a block, and a block closes once:
            // a second terminator is a file whose control flow cannot be read.
            Some(kind @ ("return" | "goto" | "switch" | "unreachable")) => {
                let term = match kind {
                    "return" => match parts.next().unwrap_or("-") {
                        "-" => BodyTerm::Return(None),
                        "const" => {
                            let field = parts.next().ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                            let (value, ty) = field.split_once(':').ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                            let value = value.parse::<i128>().map_err(|_| MetaError::Record(format!("line {line_no}: {line}")))?;
                            let ty = MetaTy::decode(ty).ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                            BodyTerm::Return(Some(BodyOp::Const { to: 0, value, ty }))
                        }
                        copy @ ("copy" | "move") => {
                            let from = parts
                                .next()
                                .and_then(|text| text.parse::<u32>().ok())
                                .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                            // The target of a return operand is the frame's own
                            // value, so its index is whatever the reader gives it:
                            // the shape records only where the value comes from.
                            let operand = match copy {
                                "copy" => BodyOp::Copy { to: 0, from },
                                _ => BodyOp::Move { to: 0, from },
                            };
                            BodyTerm::Return(Some(operand))
                        }
                        _ => return Err(MetaError::Record(format!("line {line_no}: {line}"))),
                    },
                    "unreachable" => BodyTerm::Unreachable,
                    "goto" => {
                        let bb = parts
                            .next()
                            .and_then(|text| text.parse::<u32>().ok())
                            .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                        BodyTerm::Goto(bb)
                    }
                    _ => {
                        let cond = parts
                            .next()
                            .and_then(|text| text.parse::<u32>().ok())
                            .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                        let then_bb = parts
                            .next()
                            .and_then(|text| text.parse::<u32>().ok())
                            .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                        let else_bb = parts
                            .next()
                            .and_then(|text| text.parse::<u32>().ok())
                            .ok_or_else(|| MetaError::Record(format!("line {line_no}: {line}")))?;
                        BodyTerm::Switch { cond, then_bb, else_bb }
                    }
                };
                let (_, open_term) = current(&mut open, one_block, line)?;
                if open_term.replace(term).is_some() {
                    return Err(MetaError::Record(format!("line {line_no}: {line}")));
                }
            }
            Some(_) => return Err(MetaError::Record(format!("line {line_no}: {line}"))),
            None => {}
        }
    }
    seal(&mut open, &mut file)?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The side body file round-trips: a carried body keeps its path, its parameter
    /// list, its locals and its operations, and a withheld one keeps its reason —
    /// because a dependent that reads a body it cannot run, or one that cannot read a
    /// body it can, is a refusal that names the wrong thing.
    #[test]
    fn a_carried_body_round_trips_through_the_side_file() {
        let body = CarriedBody {
            path: "ident".to_owned(),
            params: 1,
            ret: MetaTy::Param(0),
            locals: vec![MetaTy::Param(0)],
            blocks: vec![CarriedBlock { ops: Vec::new(), term: BodyTerm::Return(Some(BodyOp::Copy { to: 0, from: 0 })) }],
            releases: Vec::new(),
            closures: Vec::new(),
            globals: Vec::new(),
        };
        let file = BodyFile {
            bodies: vec![body.clone()],
            withheld: vec![WithheldBody { path: "make_pair".to_owned(), why: "a tuple".to_owned() }],
        };
        let read = read_bodies(&write_bodies(&file)).expect("round trip");
        assert_eq!(read.bodies, vec![body]);
        assert_eq!(read.withheld("make_pair").expect("carried").why, "a tuple");
        assert!(read.body("ident").is_some());
        assert!(read.body("make_pair").is_none());
    }

    /// A bound call — `x.m()` where `x: T: A` — crosses with the trait's path, the
    /// method's name, the type the dispatch is made at and the borrow the
    /// declaration's `self` asks for: the callee is a row in a declaration and not a
    /// `DefId`, so those four are the whole of it.
    ///
    /// The receiver is the local it is **read from** and never a reference: `&T` has
    /// no spelling in this format, so the borrow temporary the MIR builds for a
    /// `&self` call is folded into this record.
    #[test]
    fn a_bound_call_round_trips_with_its_trait_its_method_and_its_borrow() {
        let body = CarriedBody {
            path: "direct".to_owned(),
            params: 1,
            ret: MetaTy::Primitive("u8".to_owned()),
            locals: vec![MetaTy::Param(0), MetaTy::Primitive("u8".to_owned())],
            blocks: vec![CarriedBlock {
                ops: vec![BodyOp::BoundCall {
                    to: 1,
                    self_local: 0,
                    trait_path: "A".to_owned(),
                    method: "m".to_owned(),
                    self_ty: MetaTy::Param(0),
                    autoref: Some(false),
                    args: vec![0],
                    trait_args: Vec::new(),
                }],
                term: BodyTerm::Return(Some(BodyOp::Copy { to: 0, from: 1 })),
            }],
            releases: Vec::new(),
            closures: Vec::new(),
            globals: Vec::new(),
        };
        let file = BodyFile { bodies: vec![body.clone()], withheld: Vec::new() };
        let written = write_bodies(&file);
        let text = String::from_utf8(written.clone()).expect("text");
        assert!(text.contains("bound\t1\t0\tA\tm\tparam:0\t&\t0\n"), "the record names each of its four parts: {text}");
        let read = read_bodies(&written).expect("round trip");
        assert_eq!(read.bodies, vec![body]);
    }

    /// A `BUSTYBODY1` file is refused rather than half-read: this version's record
    /// kinds mean something else to it, and a dependent that read a `bound` row as
    /// a `copy` would compile a call to a local.
    #[test]
    fn the_previous_body_format_is_refused_by_its_magic() {
        let bytes = write_bodies(&BodyFile::default());
        assert!(bytes.starts_with(b"BUSTYBODY39\n"));
        let mut old = b"BUSTYBODY1\n".to_vec();
        old.extend_from_slice(&bytes[12..]);
        assert!(read_bodies(&old).is_err());
    }

    /// A body with a branch is blocks, a switch and a jump, and it round-trips as
    /// exactly that: the arm that leaves on each side and the block they converge on.
    ///
    /// The shape is the one `zmij`'s `Buffer::format` is — `if cond { a } else { b }`
    /// where both arms compute into the same local and the join returns it.
    #[test]
    fn a_body_with_a_branch_round_trips_with_its_blocks_and_its_switch() {
        let body = CarriedBody {
            path: "format".to_owned(),
            params: 2,
            ret: MetaTy::Str,
            locals: vec![MetaTy::Param(0), MetaTy::Param(1), MetaTy::Bool, MetaTy::Str],
            blocks: vec![
                CarriedBlock {
                    ops: vec![BodyOp::BoundCall {
                        to: 2,
                        self_local: 1,
                        trait_path: "Float".to_owned(),
                        method: "is_nonfinite".to_owned(),
                        self_ty: MetaTy::Param(1),
                        autoref: None,
                        args: Vec::new(),
                        trait_args: Vec::new(),
                    }],
                    term: BodyTerm::Switch { cond: 2, then_bb: 1, else_bb: 2 },
                },
                CarriedBlock { ops: Vec::new(), term: BodyTerm::Goto(3) },
                CarriedBlock { ops: Vec::new(), term: BodyTerm::Goto(3) },
                CarriedBlock { ops: Vec::new(), term: BodyTerm::Return(Some(BodyOp::Copy { to: 0, from: 3 })) },
            ],
            releases: Vec::new(),
            closures: Vec::new(),
            globals: Vec::new(),
        };
        let file = BodyFile { bodies: vec![body.clone()], withheld: Vec::new() };
        let written = write_bodies(&file);
        let text = String::from_utf8(written.clone()).expect("text");
        for record in ["block\t0\n", "block\t1\n", "switch\t2\t1\t2\n", "goto\t3\n", "return\tcopy\t3\n"] {
            assert!(text.contains(record), "the file spells `{record}`: {text}");
        }
        let read = read_bodies(&written).expect("round trip");
        assert_eq!(read.bodies, vec![body]);
    }

    /// A call to an ordinary function round-trips with its path and its operands,
    /// and it is a different record from a bound call: that one names a row of a
    /// trait's declaration and no `DefId` at all.
    #[test]
    fn a_call_round_trips_with_its_path_and_its_operands() {
        let body = CarriedBody {
            path: "via".to_owned(),
            params: 1,
            ret: MetaTy::Primitive("u64".to_owned()),
            locals: vec![MetaTy::Param(0), MetaTy::Primitive("u64".to_owned()), MetaTy::Primitive("u64".to_owned())],
            blocks: vec![CarriedBlock {
                ops: vec![
                    BodyOp::Call {
                        to: 1,
                        path: "twice".to_owned(),
                        type_args: Vec::new(),
                        args: vec![MetaOperand::Local(0)],
                    },
                    BodyOp::Call {
                        to: 2,
                        path: "inner::scale".to_owned(),
                        type_args: vec![MetaTy::Primitive("u64".to_owned())],
                        args: vec![MetaOperand::Local(1), MetaOperand::Int { value: 3, ty: MetaTy::Primitive("u64".to_owned()) }],
                    },
                ],
                term: BodyTerm::Return(Some(BodyOp::Copy { to: 0, from: 2 })),
            }],
            releases: Vec::new(),
            closures: Vec::new(),
            globals: Vec::new(),
        };
        let file = BodyFile { bodies: vec![body.clone()], withheld: Vec::new() };
        let written = write_bodies(&file);
        let text = String::from_utf8(written.clone()).expect("text");
        assert!(text.contains("call\t1\ttwice\t-\tl0\n"), "the record names the callee and its operand: {text}");
        assert!(
            text.contains("call\t2\tinner::scale\tu64\tl1,i3:u64\n"),
            "and a path may be qualified, with a type argument and a constant operand: {text}"
        );
        let read = read_bodies(&written).expect("round trip");
        assert_eq!(read.bodies, vec![body]);
    }

    /// A call to a method of a type round-trips with its receiver, its type, the
    /// method's name and its own type arguments — the third kind of callee.
    #[test]
    fn a_method_call_round_trips_with_its_receiver_and_its_type() {
        let body = CarriedBody {
            path: "through".to_owned(),
            params: 1,
            ret: MetaTy::Primitive("u64".to_owned()),
            locals: vec![MetaTy::Param(0), MetaTy::Primitive("u64".to_owned()), MetaTy::Adt("Pair".to_owned())],
            blocks: vec![CarriedBlock {
                ops: vec![BodyOp::MethodCall {
                    to: 1,
                    self_local: 2,
                    self_ty: MetaTy::Adt("Pair".to_owned()),
                    method: "scale".to_owned(),
                    type_args: vec![MetaTy::Primitive("u64".to_owned())],
                    autoref: Some(false),
                    args: vec![MetaOperand::Local(1)],
                }],
                term: BodyTerm::Return(Some(BodyOp::Copy { to: 0, from: 1 })),
            }],
            releases: Vec::new(),
            closures: Vec::new(),
            globals: Vec::new(),
        };
        let file = BodyFile { bodies: vec![body.clone()], withheld: Vec::new() };
        let written = write_bodies(&file);
        let text = String::from_utf8(written.clone()).expect("text");
        assert!(
            text.contains("methodcall\t1\t2\tPair\tscale\tu64\t&\tl1\n"),
            "the record names the receiver, the type, the method and its argument: {text}"
        );
        let read = read_bodies(&written).expect("round trip");
        assert_eq!(read.bodies, vec![body]);
    }

    /// The unit an `if` without an `else` falls through with round-trips as itself:
    /// it is the row a bare `return` inside an arm leaves behind, and dropping it
    /// would compile a body the library did not write.
    #[test]
    fn a_unit_assignment_round_trips() {
        let body = CarriedBody {
            path: "early".to_owned(),
            params: 3,
            ret: MetaTy::Param(0),
            locals: vec![MetaTy::Bool, MetaTy::Param(0), MetaTy::Param(0), MetaTy::Unit],
            blocks: vec![
                CarriedBlock { ops: Vec::new(), term: BodyTerm::Switch { cond: 0, then_bb: 1, else_bb: 2 } },
                CarriedBlock { ops: Vec::new(), term: BodyTerm::Return(Some(BodyOp::Copy { to: 0, from: 1 })) },
                CarriedBlock { ops: vec![BodyOp::Unit { to: 3 }], term: BodyTerm::Goto(3) },
                CarriedBlock { ops: Vec::new(), term: BodyTerm::Return(Some(BodyOp::Copy { to: 0, from: 2 })) },
            ],
            releases: Vec::new(),
            closures: Vec::new(),
            globals: Vec::new(),
        };
        let file = BodyFile { bodies: vec![body.clone()], withheld: Vec::new() };
        let written = write_bodies(&file);
        let text = String::from_utf8(written.clone()).expect("text");
        assert!(text.contains("unit\t3\n"), "the record names its destination: {text}");
        let read = read_bodies(&written).expect("round trip");
        assert_eq!(read.bodies, vec![body]);
    }

    /// An operator over two operands round-trips: the local side and the constant
    /// side keep what they are, and the constant keeps its own type, because a
    /// shift's right side is not always its left's.
    #[test]
    fn an_operator_round_trips_with_a_local_and_a_constant_operand() {
        let body = CarriedBody {
            path: "above".to_owned(),
            params: 2,
            ret: MetaTy::Bool,
            locals: vec![MetaTy::Primitive("i64".to_owned()), MetaTy::Param(0), MetaTy::Bool],
            blocks: vec![CarriedBlock {
                ops: vec![BodyOp::Binary {
                    to: 2,
                    op: ">".to_owned(),
                    left: MetaOperand::Local(0),
                    right: MetaOperand::Int { value: 5, ty: MetaTy::Primitive("i64".to_owned()) },
                }],
                term: BodyTerm::Return(Some(BodyOp::Copy { to: 0, from: 2 })),
            }],
            releases: Vec::new(),
            closures: Vec::new(),
            globals: Vec::new(),
        };
        let file = BodyFile { bodies: vec![body.clone()], withheld: Vec::new() };
        let written = write_bodies(&file);
        let text = String::from_utf8(written.clone()).expect("text");
        assert!(text.contains("binary\t2\t>\tl0\ti5:i64\n"), "the record spells both sides: {text}");
        let read = read_bodies(&written).expect("round trip");
        assert_eq!(read.bodies, vec![body]);
    }

    /// `BUSTYBODY5` **adds** two records and changes none, so a file from the version
    /// before it still reads — and it must: refusing a file this reader spells would
    /// withhold bodies a dependent's library already carried.
    ///
    /// The table is what makes this true for `BUSTYBODY4` at all. Before it, a version
    /// with no `match` arm fell to `Corrupt` — "the bytes are not this format" — which
    /// is true, names neither version, and sends the reader looking at the wrong thing.
    #[test]
    fn a_file_from_the_version_before_borrow_and_read_still_reads() {
        let text = "BUSTYBODY4\nbody\tf\t2\tu64\nlocal\tparam:0\nlocal\tu64\nblock\t0\ncopy\t1\t0\nreturn\tcopy\t1\n";
        let file = read_bodies(text.as_bytes()).expect("the previous version's records are this version's");
        let body = file.body("f").expect("the body reads");
        let block = body.blocks.first().expect("one block");
        assert_eq!(block.ops, vec![BodyOp::Copy { to: 1, from: 0 }]);
        assert_eq!(block.term, BodyTerm::Return(Some(BodyOp::Copy { to: 0, from: 1 })));
    }

    /// `BUSTYBODY6` **adds** the three statements a release is made of and the body's
    /// `release` rows, and spells no existing record differently — so a `BUSTYBODY5`
    /// file still reads, as a body that releases nothing, which is what a body written
    /// before the release existed is.
    #[test]
    fn a_five_file_still_reads_as_a_body_that_releases_nothing() {
        let text = "BUSTYBODY5\nbody\tf\t2\tu64\nlocal\tparam:0\nlocal\tu64\nblock\t0\ncopy\t1\t0\nreturn\tcopy\t1\n";
        let file = read_bodies(text.as_bytes()).expect("the previous version's records are this version's");
        let body = file.body("f").expect("the body reads");
        assert!(body.releases.is_empty(), "a file written before the release existed releases nothing");
        assert_eq!(body.blocks.len(), 1);
    }

    /// A body that ends owning a value round-trips with everything a release needs:
    /// the statements, the flag it writes, the cursor a buffer resumes at, and the
    /// rows the frame's unwind walk reads.
    #[test]
    fn a_release_round_trips_with_its_flag_and_its_cursor() {
        let body = CarriedBody {
            path: "vec_beside".to_owned(),
            params: 2,
            ret: MetaTy::Primitive("u64".to_owned()),
            locals: vec![
                MetaTy::Param(0),
                MetaTy::Vec { elem: Box::new(MetaTy::Primitive("u64".to_owned())) },
                MetaTy::Bool,
                MetaTy::Primitive("usize".to_owned()),
                MetaTy::Primitive("u64".to_owned()),
            ],
            blocks: vec![
                CarriedBlock {
                    ops: vec![
                        BodyOp::Const { to: 3, value: 0, ty: MetaTy::Primitive("usize".to_owned()) },
                        BodyOp::Const { to: 2, value: 1, ty: MetaTy::Bool },
                    ],
                    term: BodyTerm::Switch { cond: 2, then_bb: 1, else_bb: 2 },
                },
                CarriedBlock {
                    ops: vec![
                        BodyOp::Const { to: 3, value: 0, ty: MetaTy::Primitive("usize".to_owned()) },
                        BodyOp::Drop { from: 1, deref: false, field: None, cursor: Some(3) },
                        BodyOp::Const { to: 2, value: 0, ty: MetaTy::Bool },
                    ],
                    term: BodyTerm::Goto(2),
                },
                CarriedBlock {
                    ops: vec![BodyOp::Move { to: 4, from: 1 }, BodyOp::Drop { from: 4, deref: false, field: None, cursor: None }],
                    term: BodyTerm::Return(Some(BodyOp::Const { to: 0, value: 9, ty: MetaTy::Primitive("u64".to_owned()) })),
                },
            ],
            releases: vec![CarriedRelease { local: 1, flag: Some(2), from: Some(3) }],
            closures: Vec::new(),
            globals: Vec::new(),
        };
        let file = BodyFile { bodies: vec![body.clone()], withheld: Vec::new() };
        let written = write_bodies(&file);
        let text = String::from_utf8(written.clone()).expect("text");
        assert!(text.contains("\nrelease\t1\t2\t3\n"), "the row names the local, its flag and its cursor: {text}");
        assert!(text.contains("\ndrop\t1\t-\t3\n"), "the release spells its place and its cursor: {text}");
        assert!(text.contains("\nmove\t4\t1\n"), "and a move of a buffer is a record: {text}");
        assert!(text.contains("\ndrop\t4\t-\t-\n"), "as is one place's glue: {text}");
        assert!(text.contains("\nconst\t2\t1\tbool\n"), "a drop flag is a constant with its own type: {text}");
        let read = read_bodies(&written).expect("round trip");
        assert_eq!(read.bodies, vec![body]);
    }

    /// A release that names a local the body does not have is refused where the file
    /// is read, not where it is used: a reader that indexed past its own tables would
    /// crash the compiler over a corrupt file.
    #[test]
    fn a_release_outside_the_local_table_is_refused() {
        let text = "BUSTYBODY6\nbody\tf\t1\tparam:0\nlocal\tparam:0\nrelease\t7\t-\t-\nblock\t0\nreturn\t-\n";
        let why = read_bodies(text.as_bytes()).expect_err("a release past the table is refused");
        match why {
            MetaError::Record(said) => assert!(said.contains("a release that names a local this body does not have"), "{said}"),
            other => panic!("the refusal names the record: {other:?}"),
        }
    }

    /// `BUSTYBODY7` **widens one token** — an ADT path may carry `{name}` for a
    /// segment the crate does not publish — and adds no record, so a `BUSTYBODY6`
    /// file still reads. This is the rule the table exists for: a bump that only
    /// adds is read by the version after it, and refusing the older file would
    /// withhold bodies a dependent already had.
    #[test]
    fn a_six_file_still_reads() {
        let text = "BUSTYBODY6\nbody\tf\t2\tu64\nlocal\tparam:0\nlocal\tu64\nblock\t0\ncopy\t1\t0\nreturn\tcopy\t1\n";
        let file = read_bodies(text.as_bytes()).expect("the previous version's records are this version's");
        let body = file.body("f").expect("the body reads");
        assert_eq!(body.locals, vec![MetaTy::Param(0), MetaTy::Primitive("u64".to_owned())]);
    }

    /// A path whose private segments are `{name}` is a token this reader spells:
    /// it is the one way a body dispatches on a type no source can write, and a
    /// token refused here fails the whole side file at every dependent.
    #[test]
    fn a_path_with_a_braced_segment_round_trips() {
        let ty = MetaTy::Adt("{private}::Held".to_owned());
        assert_eq!(ty.encode(), "{private}::Held");
        assert_eq!(MetaTy::decode(&ty.encode()), Some(ty));
        // The braces are the *only* widening: a token that is not a path at all —
        // a space, a comma, an operator — is still refused, so a record this reader
        // cannot place cannot be mistaken for one it can.
        assert_eq!(MetaTy::decode("a b"), None);
        assert_eq!(MetaTy::decode("Vec<"), None);
    }

    /// `BUSTYBODY8` **adds** one record, `boundtys`, and spells no existing one
    /// differently, so a `BUSTYBODY7` file still reads — as a body whose bound calls
    /// declare no type parameters of their own, which is what one written before the
    /// record existed has.
    #[test]
    fn a_seven_file_still_reads() {
        let text = "BUSTYBODY7\nbody\tf\t2\tu64\nlocal\tparam:0\nlocal\tu64\nblock\t0\n\
                    bound\t1\t0\tA\tm\tparam:0\t&\t0\nreturn\tcopy\t1\n";
        let file = read_bodies(text.as_bytes()).expect("the previous version's records are this version's");
        let body = file.body("f").expect("the body reads");
        assert_eq!(body.blocks.len(), 1);
        assert!(matches!(body.blocks[0].ops[0], BodyOp::BoundCall { .. }), "a `bound` record is still `bound`");
    }

    /// `BUSTYBODY10` **adds** the option and inert records and the `assoc:` token
    /// and spells no existing one differently, so a `BUSTYBODY9` file still reads.
    #[test]
    fn a_nine_file_still_reads() {
        let text = "BUSTYBODY9\nbody\tf\t2\tu64\nlocal\tparam:0\nlocal\tu64\nblock\t0\ncopy\t1\t0\nreturn\tcopy\t1\n";
        let file = read_bodies(text.as_bytes()).expect("the previous version's records are this version's");
        assert!(file.body("f").is_some(), "the body reads");
    }

    /// `BUSTYBODY9` **adds** the closure records and spells no existing record
    /// differently, so a `BUSTYBODY8` file still reads — as a body with no
    /// closures, which is what one written before the records existed has.
    #[test]
    fn an_eight_file_still_reads() {
        let text = "BUSTYBODY8\nbody\tf\t2\tu64\nlocal\tparam:0\nlocal\tu64\nblock\t0\n\
                    boundtys\t1\t0\tA\tm\tparam:0\tparam:0\t&\tl0\nreturn\tcopy\t1\n";
        let file = read_bodies(text.as_bytes()).expect("the previous version's records are this version's");
        let body = file.body("f").expect("the body reads");
        assert!(body.closures.is_empty(), "a body written before closures were borne has none");
        assert!(matches!(body.blocks[0].ops[0], BodyOp::BoundCallTys { .. }), "a `boundtys` record is still `boundtys`");
    }

    /// `BUSTYBODY11` **adds** one record, `disc`, and spells no existing one
    /// differently, so a `BUSTYBODY10` file still reads — as a body that never reads
    /// a tag, which is what one written before the record existed has.
    #[test]
    fn a_ten_file_still_reads() {
        let text = "BUSTYBODY10\nbody\tf\t2\tu64\nlocal\tparam:0\nlocal\tu64\nblock\t0\ncopy\t1\t0\nreturn\tcopy\t1\n";
        let file = read_bodies(text.as_bytes()).expect("the previous version's records are this version's");
        let body = file.body("f").expect("the body reads");
        assert_eq!(body.blocks.len(), 1, "a body written before the tag read has no tag record");
    }

    /// The `disc` record round-trips with the place it reads, and the reader
    /// refuses a place it cannot spell rather than guessing one.
    #[test]
    fn a_disc_record_round_trips() {
        let body = CarriedBody {
            path: "f".to_owned(),
            params: 1,
            ret: MetaTy::Primitive("u64".to_owned()),
            locals: vec![MetaTy::Param(0), MetaTy::Primitive("u64".to_owned()), MetaTy::Primitive("i32".to_owned())],
            blocks: vec![CarriedBlock {
                ops: vec![
                    BodyOp::Disc { to: 2, from: 0, deref: true, field: Some(1) },
                    BodyOp::Disc { to: 2, from: 0, deref: false, field: None },
                ],
                term: BodyTerm::Return(Some(BodyOp::Copy { to: 0, from: 1 })),
            }],
            releases: Vec::new(),
            closures: Vec::new(),
            globals: Vec::new(),
        };
        let bytes = write_bodies(&BodyFile { bodies: vec![body.clone()], withheld: Vec::new() });
        let read = read_bodies(&bytes).expect("a written body reads");
        assert_eq!(read.body("f"), Some(&body));
    }

    /// `BUSTYBODY12` **adds** the `assoccall` record and spells no existing record
    /// differently, so a `BUSTYBODY11` file still reads, and the new record
    /// round-trips with its type, name, type arguments and arguments.
    #[test]
    fn an_eleven_file_still_reads() {
        let text = "BUSTYBODY11\nbody\tf\t2\tu64\nlocal\tparam:0\nlocal\tu64\nblock\t0\ncopy\t1\t0\nreturn\tcopy\t1\n";
        let file = read_bodies(text.as_bytes()).expect("the previous version's records are this version's");
        assert_eq!(file.body("f").expect("the body reads").blocks.len(), 1);
        let body = CarriedBody {
            path: "f".to_owned(),
            params: 1,
            ret: MetaTy::Adt("Tag".to_owned()),
            locals: vec![MetaTy::Param(0), MetaTy::Adt("Tag".to_owned())],
            blocks: vec![CarriedBlock {
                ops: vec![BodyOp::AssocCall {
                    to: 1,
                    self_ty: MetaTy::Adt("Tag".to_owned()),
                    method: "new".to_owned(),
                    type_args: Vec::new(),
                    args: vec![MetaOperand::Local(0)],
                }],
                term: BodyTerm::Return(Some(BodyOp::Copy { to: 0, from: 1 })),
            }],
            releases: Vec::new(),
            closures: Vec::new(),
            globals: Vec::new(),
        };
        let bytes = write_bodies(&BodyFile { bodies: vec![body.clone()], withheld: Vec::new() });
        let text = String::from_utf8(bytes.clone()).expect("text");
        assert!(text.contains("assoccall\t1\tTag\tnew\t-\tl0\n"), "the record names its type, name and arguments: {text}");
        assert_eq!(read_bodies(&bytes).expect("round trip").bodies, vec![body]);
    }

    /// `BUSTYBODY14` **adds** the three records a `.collect()` body is made of and
    /// spells no existing record differently, so a `BUSTYBODY12` file still reads.
    #[test]
    fn a_twelve_file_still_reads() {
        let text = "BUSTYBODY12\nbody\tf\t2\tu64\nlocal\tparam:0\nlocal\tu64\nblock\t0\ncopy\t1\t0\nreturn\tcopy\t1\n";
        let file = read_bodies(text.as_bytes()).expect("the previous version's records are this version's");
        assert!(file.body("f").is_some(), "the body reads");
    }

    /// `BUSTYBODY14` adds closure environments and the iterator/place records and
    /// spells no existing record differently, so a `BUSTYBODY13` file still reads.
    #[test]
    fn a_thirteen_file_still_reads() {
        let text = "BUSTYBODY13
body	f	2	u64
local	param:0
local	u64
block	0
copy	1	0
return	copy	1
";
        let file = read_bodies(text.as_bytes()).expect("the previous version's records are this version's");
        assert!(file.body("f").is_some(), "the body reads");
    }

    /// The three records a collection body is made of round-trip through the file.
    #[test]
    fn the_collection_records_round_trip() {
        let body = CarriedBody {
            path: "f".to_owned(),
            params: 1,
            ret: MetaTy::Adt("Bag".to_owned()),
            locals: vec![
                MetaTy::Param(0),
                MetaTy::Vec { elem: Box::new(MetaTy::Primitive("u64".to_owned())) },
                MetaTy::Adt("Bag".to_owned()),
            ],
            releases: Vec::new(),
            blocks: vec![CarriedBlock {
                ops: vec![
                    BodyOp::VecNew { to: 1, elem: MetaTy::Primitive("u64".to_owned()) },
                    BodyOp::Push { base: 1, value: MetaOperand::Local(0) },
                    BodyOp::TraitAssocCall {
                        to: 2,
                        trait_path: "FromIterator".to_owned(),
                        method: "from_iter".to_owned(),
                        self_ty: MetaTy::Adt("Bag".to_owned()),
                        type_args: vec![MetaTy::Primitive("u64".to_owned())],
                        args: vec![MetaOperand::Local(1)],
                    },
                ],
                term: BodyTerm::Return(Some(BodyOp::Copy { to: 0, from: 2 })),
            }],
            closures: Vec::new(),
            globals: Vec::new(),
        };
        let written = write_bodies(&BodyFile { bodies: vec![body.clone()], withheld: Vec::new() });
        let read = read_bodies(&written).expect("round trip");
        assert_eq!(read.bodies, vec![body]);
    }

    /// A magic with no row at all is the one answer left: `Corrupt`, because this
    /// reader has nothing to say about it.
    #[test]
    fn a_magic_the_table_does_not_name_is_corrupt() {
        let text = "BUSTYBODY999\nbody\tf\t2\tu64\n";
        assert!(matches!(read_bodies(text.as_bytes()), Err(MetaError::Corrupt)));
    }

    /// A file written before a `call`'s type arguments crossed is refused **as
    /// stale**, naming both versions: its third field is an argument list where this
    /// version reads a type-argument list, and guessing which it is would be the
    /// wrong-answer class.
    #[test]
    fn a_file_from_the_version_before_type_arguments_is_refused_as_stale() {
        let text = "BUSTYBODY3\nbody\tf\t2\tu64\nlocal\tparam:0\nlocal\tu64\nblock\t0\ncall\t1\tadd_one\ti1:u8\nreturn\tcopy\t1\n";
        let why = read_bodies(text.as_bytes()).expect_err("a stale file is refused");
        let said = why.to_string();
        assert!(said.contains("BUSTYBODY3") && said.contains(BODY_MAGIC), "both versions are named: {said}");
        assert!(said.contains("stale"), "and that it is stale rather than broken: {said}");
    }

    /// A record the reader cannot place refuses the **file**, so the sentence has
    /// to say which record and where: from a dependent's side a body written by a
    /// newer compiler and a body this build misreads are the same bare refusal, and
    /// the item it names is not the cause.
    #[test]
    fn a_record_the_reader_cannot_place_names_its_line() {
        let text = "BUSTYBODY5\nbody\tf\t1\tparam:0\nlocal\tparam:0\nblocc\t0\n";
        let why = read_bodies(text.as_bytes()).expect_err("an unknown record refuses the file");
        let said = why.to_string();
        assert!(said.contains("line 4"), "the sentence names the physical line: {said}");
        assert!(said.contains("blocc"), "and quotes the record: {said}");
        let unterminated = "BUSTYBODY5\nbody\tf\t1\tparam:0\nlocal\tparam:0\nblock\t0\n";
        let why = read_bodies(unterminated.as_bytes()).expect_err("an unterminated block refuses the file");
        assert!(why.to_string().contains("body `f`"), "and a body names itself: {why}");
    }

    /// A **`BUSTYBODY2`** file still reads: its statements are block 0 and its
    /// `return` is that block's terminator. A dependent compiled against an older
    /// library's side file meets the body it always had, not a refusal.
    #[test]
    fn a_one_block_file_from_the_previous_version_reads_as_one_block() {
        let text = "BUSTYBODY2\n\
                    body\tident\t1\tparam:0\n\
                    local\tparam:0\n\
                    copy\t0\t0\n\
                    return\tcopy\t0\n";
        let read = read_bodies(text.as_bytes()).expect("a one-block file reads");
        let body = read.body("ident").expect("carried");
        assert_eq!(body.blocks.len(), 1);
        assert_eq!(body.blocks[0].ops, vec![BodyOp::Copy { to: 0, from: 0 }]);
        assert_eq!(body.blocks[0].term, BodyTerm::Return(Some(BodyOp::Copy { to: 0, from: 0 })));
    }

    /// A block whose terminator never arrives, and a jump that names no block, are
    /// refused: the alternative is an instantiation that indexes past its own
    /// blocks, which crashes the compiler over a corrupt file.
    #[test]
    fn a_block_without_a_terminator_or_with_a_bad_target_is_refused() {
        let unterminated = "BUSTYBODY4\n\
                            body\tf\t1\tparam:0\n\
                            local\tparam:0\n\
                            block\t0\n\
                            copy\t0\t0\n";
        assert!(read_bodies(unterminated.as_bytes()).is_err(), "a block with no terminator is not a body");
        let bad_target = "BUSTYBODY4\n\
                          body\tf\t1\tparam:0\n\
                          local\tparam:0\n\
                          block\t0\n\
                          goto\t4\n";
        assert!(read_bodies(bad_target.as_bytes()).is_err(), "a jump past the last block is not a body");
    }

    fn function(path: &str) -> MetaFn {
        MetaFn {
            path: path.to_owned(),
            symbol: "busty_dep_4".to_owned(),
            type_params: Vec::new(),
            const_params: Vec::new(),
            params: vec![MetaTy::Primitive("i64".to_owned()), MetaTy::Str, MetaTy::Slice { elem: Box::new(MetaTy::Primitive("u8".to_owned())), mutable: true }],
            ret: MetaTy::Adt("Point".to_owned()),
            unsafety: true,
        }
    }

    /// A method's **own** type parameters cross on its record, and the writer's
    /// reason for withholding an item travels beside the shape.
    ///
    /// Both are fields this format gained together, and both exist for one wall:
    /// `proc-macro2`'s `fn extend<I: IntoIterator<Item = TokenTree>>(&mut self, tokens: I)`
    /// is a method a dependent cannot even write a call to unless the image says it
    /// takes a parameter of its own — and one whose body it may have to be told about,
    /// because the reason is a statement of the body and not a property of `generic`.
    #[test]
    fn a_methods_own_type_parameters_and_a_withheld_reason_cross() {
        let mut index = MetaIndex { name: "proc-macro2".to_owned(), ..MetaIndex::default() };
        index.trait_methods.push(MetaTraitMethod {
            impl_ix: None,
            trait_path: "core::iter::Extend".to_owned(),
            self_ty: "TokenStream".to_owned(),
            name: "extend".to_owned(),
            symbol: String::new(),
            type_params: vec![None],
            receiver: MetaReceiver::MutRef,
            params: vec![MetaTy::Param(0)],
            ret: MetaTy::Unit,
            unsafety: false,
            sized_self: false,
        });
        index.methods.push(MetaMethod {
            ty: "Tag".to_owned(),
            name: "plain".to_owned(),
            symbol: "busty_dep_1".to_owned(),
            type_params: Vec::new(),
            bounds: Vec::new(),
            calls: Vec::new(),
                    receiver: MetaReceiver::Ref,
            params: vec![MetaTy::Ref { path: "Tag".to_owned(), mutable: false }],
            ret: MetaTy::Unit,
            unsafety: false,
        });
        index.opaque.push(MetaOpaque { path: "TokenStream::extend".to_owned(), shape: MetaShape::Generic });
        index.opaque_why.push(("TokenStream::extend".to_owned(), "a `for` loop over `{type parameter}`".to_owned()));
        let read = read_meta(&write_meta(&index)).expect("the image reads back");
        assert_eq!(read, index);
        // The parameter list is positional, so a record that lost it would read as a
        // method with none — the shape that made the call unwritable.
        assert_eq!(read.trait_methods[0].type_params, vec![None]);
        assert!(read.methods[0].type_params.is_empty(), "a method with none writes an empty field, not a field of one");
        assert_eq!(read.withheld("TokenStream::extend"), Some(MetaShape::Generic));
        assert_eq!(read.withheld_why("TokenStream::extend"), Some("a `for` loop over `{type parameter}`"));
    }

    /// A trait impl's method crosses beside the impl it came from: the trait's
    /// path, a self type that is a bare `str` (which no `MetaTy` spells), and the
    /// receiver written into the first parameter, so a dependent that imports the
    /// trait resolves the call through the dependency's own body.
    #[test]
    fn trait_methods_round_trip_under_their_trait() {
        let mut index = MetaIndex { name: "heck".to_owned(), ..MetaIndex::default() };
        index.trait_methods.push(MetaTraitMethod {
            impl_ix: Some(0),
            trait_path: "ToKebabCase".to_owned(),
            self_ty: "str".to_owned(),
            name: "to_kebab_case".to_owned(),
            symbol: "busty_heck_12".to_owned(),
            type_params: Vec::new(),
            receiver: MetaReceiver::Ref,
            params: vec![MetaTy::Str],
            ret: MetaTy::String,
            unsafety: false,
            sized_self: false,
        });
        index.trait_methods.push(MetaTraitMethod {
            impl_ix: None,
            trait_path: "Doubling".to_owned(),
            self_ty: "u32".to_owned(),
            name: "doubled".to_owned(),
            symbol: "busty_heck_13".to_owned(),
            type_params: Vec::new(),
            receiver: MetaReceiver::Ref,
            params: vec![MetaTy::Str],
            ret: MetaTy::Primitive("u32".to_owned()),
            unsafety: false,
            sized_self: false,
        });
        // A **declaration's** own method: no impl, the self type written `Self`, and
        // the `where Self: Sized` flag that keeps it out of a trait object's table. The
        // row is what a dependent types a `dyn` call from, so the flag has to survive
        // the line — a reader that lost it would place the next method in a slot the
        // declaring crate never wrote.
        index.trait_methods.push(MetaTraitMethod {
            impl_ix: None,
            trait_path: "Doubling".to_owned(),
            self_ty: "Self".to_owned(),
            name: "sized_only".to_owned(),
            symbol: "-".to_owned(),
            type_params: Vec::new(),
            receiver: MetaReceiver::Ref,
            params: Vec::new(),
            ret: MetaTy::Unit,
            unsafety: false,
            sized_self: true,
        });
        let bytes = write_meta(&index);
        let read = read_meta(&bytes).unwrap();
        assert_eq!(read, index);
        assert_eq!(read.trait_methods_of("str").map(|row| row.name.as_str()).collect::<Vec<_>>(), ["to_kebab_case"]);
        let declared = read
            .trait_methods
            .iter()
            .find(|row| row.self_ty == "Self")
            .expect("the declaration's own row");
        assert!(declared.sized_self, "a `where Self: Sized` method must cross as one");
        assert_eq!(declared.impl_ix, None);
    }

    /// A trait impl crosses as a row of its own: the trait, the arguments the
    /// header wrote after its name, the self type, and the associated types the
    /// block binds. This is the row an obligation (`A: Into<B>`,
    /// `It: Iterator<Item = u8>`) is answered from, and the row that says a
    /// dependent's `impl From<A> for B` must not answer `B: From<C>`.
    #[test]
    fn trait_impls_round_trip_with_their_arguments_and_bindings() {
        let mut index = MetaIndex { name: "dep".to_owned(), ..MetaIndex::default() };
        index.trait_impls.push(MetaImpl {
            trait_path: "core::convert::From".to_owned(),
            self_ty: "B".to_owned(),
            trait_args: vec![MetaTy::Adt("A".to_owned())],
            assoc: Vec::new(),
        });
        index.trait_impls.push(MetaImpl {
            trait_path: "core::iter::Iterator".to_owned(),
            self_ty: "CounterIter".to_owned(),
            trait_args: Vec::new(),
            assoc: vec![
                ("Item".to_owned(), MetaTy::Primitive("u8".to_owned())),
                ("IntoIter".to_owned(), MetaTy::Adt("CounterIter".to_owned())),
            ],
        });
        // A parameterised associated type: `type Item = &'a str`'s argument shapes
        // are the ones an `Iterator` binding in the tree actually carries.
        index.trait_impls.push(MetaImpl {
            trait_path: "core::iter::IntoIterator".to_owned(),
            self_ty: "str".to_owned(),
            trait_args: Vec::new(),
            assoc: vec![("Item".to_owned(), MetaTy::Ref { path: "Text".to_owned(), mutable: false })],
        });
        let bytes = write_meta(&index);
        let read = read_meta(&bytes).unwrap();
        assert_eq!(read, index);
        assert_eq!(read.trait_impls_of("CounterIter").map(|item| item.trait_path.as_str()).collect::<Vec<_>>(), [
            "core::iter::Iterator"
        ]);
        assert_eq!(read.trait_impls_of("B").next().map(|item| item.trait_args.len()), Some(1));
    }

    #[test]
    fn const_type_arguments_round_trip() {
        let ty = MetaTy::App { path: "__private::HasIterator".to_owned(), args: vec![MetaTy::Const(1)] };
        assert_eq!(MetaTy::decode(&ty.encode()), Some(ty));
    }

    #[test]
    fn generic_container_impls_round_trip_with_bounds_and_methods() {
        let mut index = MetaIndex { name: "quote".to_owned(), ..MetaIndex::default() };
        index.generic_impls.push(MetaGenericImpl {
            trait_path: "ToTokens".to_owned(),
            self_ty: MetaTy::Option { elem: Box::new(MetaTy::Param(0)) },
            trait_args: Vec::new(),
            assoc: Vec::new(),
            bounds: vec![vec![MetaBound {
                path: "ToTokens".to_owned(),
                args: Some(Vec::new()),
                bindings: Vec::new(),
            }]],
            calls: vec![Some(MetaCall {
                kind: "FnOnce".to_owned(),
                params: vec![MetaTy::Param(0)],
                ret: MetaTy::Unit,
            })],
        });
        index.generic_impls.push(MetaGenericImpl {
            trait_path: "From".to_owned(),
            self_ty: MetaTy::Adt("Resettable".to_owned()),
            trait_args: vec![MetaTy::Param(0)],
            assoc: Vec::new(),
            bounds: vec![Vec::new()],
            calls: Vec::new(),
        });
        index.generic_trait_methods.push(MetaTraitMethod {
            impl_ix: Some(0),
            trait_path: "ToTokens".to_owned(),
            self_ty: "Option<param:0>".to_owned(),
            name: "to_tokens".to_owned(),
            symbol: "busty_quote_1".to_owned(),
            type_params: Vec::new(),
            receiver: MetaReceiver::Ref,
            params: vec![MetaTy::Ref { path: "TokenStream".to_owned(), mutable: true }],
            ret: MetaTy::Unit,
            unsafety: false,
            sized_self: false,
        });
        let bytes = write_meta(&index);
        let read = read_meta(&bytes).unwrap();
        assert_eq!(read, index);
        assert_eq!(read.generic_impls[0].self_ty.encode(), "Option<param:0>");
        assert_eq!(read.generic_impls[1].bounds, vec![Vec::new()]);
        assert_eq!(read.generic_trait_methods_of("Option<param:0>").map(|row| row.name.as_str()).collect::<Vec<_>>(), ["to_tokens"]);
    }

    #[test]
    fn our_own_format_round_trips() {
        let mut index = MetaIndex { name: "dep".to_owned(), touched_items: 0, deps: vec!["libleaf-1a.rlib".to_owned()], ..MetaIndex::default() };
        index.fns.push(function("add"));
        index.consts.push(MetaConst { path: "LIMIT".to_owned(), ty: MetaTy::Primitive("u32".to_owned()), value: MetaConstVal::Int(1000) });
        index.consts.push(MetaConst { path: "FLAG".to_owned(), ty: MetaTy::Bool, value: MetaConstVal::Bool(true) });
        index.structs.push(MetaStruct {
            path: "Point".to_owned(),
            symbol: "busty_test".to_owned(),
            params: Vec::new(),
            kind: MetaKind::Struct,
            repr: MetaRepr::default(),
            non_exhaustive: false,
            variants: vec![MetaVariant {
                name: "Point".to_owned(),
                tuple: false,
                named: true,
                fields: vec![
                    MetaField { name: "x".to_owned(), ty: MetaTy::Primitive("i64".to_owned()), public: true },
                    MetaField { name: "y".to_owned(), ty: MetaTy::Primitive("i64".to_owned()), public: false },
                ],
                discriminant: 0,
            }],
        });
        let bytes = write_meta(&index);
        assert_eq!(read_meta(&bytes).unwrap(), index);
    }

    /// A type's inherent methods cross the image as their own record, keyed by
    /// the type's path: every receiver shape, an associated function whose first
    /// argument happens to be the type, and a method whose return type is the
    /// type itself all round-trip.
    #[test]
    fn inherent_methods_round_trip_under_their_type() {
        let mut index = MetaIndex { name: "dep".to_owned(), ..MetaIndex::default() };
        let point = MetaTy::Adt("Point".to_owned());
        let point_ref = MetaTy::Ref { path: "Point".to_owned(), mutable: false };
        index.methods.push(MetaMethod {
            ty: "Point".to_owned(),
            name: "new".to_owned(),
            symbol: "busty_dep_1".to_owned(),
            type_params: Vec::new(),
            bounds: Vec::new(),
            calls: Vec::new(),
                    receiver: MetaReceiver::None,
            params: vec![MetaTy::Primitive("i64".to_owned()), MetaTy::Primitive("i64".to_owned())],
            ret: point.clone(),
            unsafety: false,
        });
        index.methods.push(MetaMethod {
            ty: "Point".to_owned(),
            name: "sum".to_owned(),
            symbol: "busty_dep_2".to_owned(),
            type_params: Vec::new(),
            bounds: Vec::new(),
            calls: Vec::new(),
                    receiver: MetaReceiver::Ref,
            params: vec![point_ref.clone()],
            ret: MetaTy::Primitive("i64".to_owned()),
            unsafety: false,
        });
        index.methods.push(MetaMethod {
            ty: "Point".to_owned(),
            name: "shift".to_owned(),
            symbol: "busty_dep_3".to_owned(),
            type_params: Vec::new(),
            bounds: Vec::new(),
            calls: Vec::new(),
                    receiver: MetaReceiver::MutRef,
            params: vec![MetaTy::Ref { path: "Point".to_owned(), mutable: true }, MetaTy::Primitive("i64".to_owned())],
            ret: point.clone(),
            unsafety: false,
        });
        // An associated function whose first argument is the type it hangs from:
        // it carries no receiver, and a reader that guessed one from the first
        // parameter would let `p.abs()` reach it.
        index.methods.push(MetaMethod {
            ty: "Point".to_owned(),
            name: "abs".to_owned(),
            symbol: "busty_dep_4".to_owned(),
            type_params: Vec::new(),
            bounds: Vec::new(),
            calls: Vec::new(),
                    receiver: MetaReceiver::None,
            params: vec![point.clone()],
            ret: point.clone(),
            unsafety: false,
        });
        let bytes = write_meta(&index);
        assert_eq!(read_meta(&bytes).unwrap(), index);
        let decoded = read_meta(&bytes).unwrap();
        assert_eq!(decoded.methods_of("Point").count(), 4);
        assert_eq!(decoded.methods_of("Triangle").count(), 0);
        assert!(decoded.fns.is_empty(), "a method is not a module-level function record");
    }

    /// A raw pointer survives as its pointee and its mood: the token a dependent
    /// rebuilds the exact type from, not an opaque word.
    #[test]
    fn a_raw_pointer_carries_its_pointee_and_mood() {
        let mutable = MetaTy::Ptr { mutable: true, pointee: Box::new(MetaTy::Primitive("u8".to_owned())) };
        let constant = MetaTy::Ptr { mutable: false, pointee: Box::new(mutable.clone()) };
        assert_eq!(mutable.encode(), "*mut u8");
        assert_eq!(constant.encode(), "*const *mut u8");
        assert_eq!(MetaTy::decode("*mut u8"), Some(mutable));
        assert_eq!(MetaTy::decode("*const *mut u8"), Some(constant));
        // A pointer to a carried type spells that type's path, so the reader can
        // rebuild the same pointer rather than a pointer to nothing.
        let to_adt = MetaTy::Ptr { mutable: true, pointee: Box::new(MetaTy::Array {
            elem: Box::new(MetaTy::Adt("Point".to_owned())),
            len: 4,
        }) };
        assert_eq!(to_adt.encode(), "*mut [Point;4]");
        assert_eq!(MetaTy::decode("*mut [Point;4]"), Some(to_adt));
    }

    /// A private field whose type has no spelling crosses as its layout, and the
    /// struct that holds it is carried rather than withheld: `ryu::Buffer`'s
    /// `bytes: [MaybeUninit<u8>; 24]` is the case, and 24/1 is the whole of what
    /// a dependent needs to place it.
    #[test]
    fn an_opaque_private_field_round_trips_as_its_layout() {
        let mut index = MetaIndex { name: "dep".to_owned(), ..MetaIndex::default() };
        index.structs.push(MetaStruct {
            path: "Buffer".to_owned(),
            symbol: "busty_test".to_owned(),
            params: Vec::new(),
            kind: MetaKind::Struct,
            repr: MetaRepr::default(),
            non_exhaustive: false,
            variants: vec![MetaVariant {
                name: "Buffer".to_owned(),
                tuple: false,
                named: true,
                fields: vec![MetaField {
                    name: "bytes".to_owned(),
                    ty: MetaTy::Opaque { size: 24, align: 1 },
                    public: false,
                }],
                discriminant: 0,
            }],
        });
        let bytes = write_meta(&index);
        assert_eq!(read_meta(&bytes).unwrap(), index);
        // The spelling is one token: no space, no comma, so it cannot be split by
        // the field or parameter separators.
        assert_eq!(MetaTy::Opaque { size: 24, align: 1 }.encode(), "opaque:24/1");
        assert_eq!(MetaTy::decode("opaque:24/1"), Some(MetaTy::Opaque { size: 24, align: 1 }));
        assert_eq!(MetaTy::decode("opaque:24"), None);
    }

    /// A field's type may itself contain the field record's old separators:
    /// `[i64;4]` has a `;` and `a::B` has `:`. The encoding keeps them apart.
    #[test]
    fn a_field_type_cannot_be_split_inside_itself() {
        let mut index = MetaIndex { name: "dep".to_owned(), ..MetaIndex::default() };
        index.structs.push(MetaStruct {
            path: "Quad".to_owned(),
            symbol: "busty_test".to_owned(),
            params: Vec::new(),
            kind: MetaKind::Struct,
            repr: MetaRepr::default(),
            non_exhaustive: false,
            variants: vec![MetaVariant {
                name: "Quad".to_owned(),
                tuple: false,
                named: true,
                fields: vec![
                    MetaField {
                        name: "xs".to_owned(),
                        ty: MetaTy::Array { elem: Box::new(MetaTy::Primitive("i64".to_owned())), len: 4 },
                        public: true,
                    },
                    MetaField {
                        name: "p".to_owned(),
                        ty: MetaTy::Adt("geo::Point".to_owned()),
                        public: false,
                    },
                    MetaField { name: "u".to_owned(), ty: MetaTy::Unit, public: true },
                ],
                discriminant: 0,
            }],
        });
        let bytes = write_meta(&index);
        assert_eq!(read_meta(&bytes).unwrap(), index);
    }

    /// Every primitive the writer can spell is one the reader resolves. `u128` and
    /// `i128` were written by the writer and refused by the reader, so one public
    /// item mentioning either failed the *whole image* — the dependency became
    /// unusable, not merely that item. The list is written out rather than derived
    /// so a name added to one end and not the other fails here.
    #[test]
    fn every_primitive_the_writer_spells_is_one_the_reader_resolves() {
        let names = [
            "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128", "usize", "f32", "f64",
        ];
        for name in names {
            assert!(MetaTy::decode(name).is_some(), "the reader resolves `{name}`");
        }
    }

    #[test]
    fn every_type_token_round_trips() {
        let types = vec![
            MetaTy::Unit,
            MetaTy::Bool,
            MetaTy::Char,
            MetaTy::Primitive("u128".to_owned()),
            MetaTy::Primitive("usize".to_owned()),
            MetaTy::Str,
            MetaTy::Slice { elem: Box::new(MetaTy::Primitive("u8".to_owned())), mutable: false },
            MetaTy::Array { elem: Box::new(MetaTy::Primitive("i32".to_owned())), len: 4 },
            // A length that names a const parameter, which no digit can spell: `@`
            // is what keeps it apart from an array whose length is a value.
            MetaTy::ArrayParam { elem: Box::new(MetaTy::Primitive("u8".to_owned())), param: 0 },
            MetaTy::Vec { elem: Box::new(MetaTy::Str) },
            MetaTy::Option { elem: Box::new(MetaTy::Adt("a::B".to_owned())) },
            MetaTy::CowStr,
            MetaTy::Adt("a::B".to_owned()),
            MetaTy::Ref { path: "a::B".to_owned(), mutable: true },
            MetaTy::App {
                path: "core::iter::Once".to_owned(),
                args: vec![MetaTy::Adt("quote::TokenTree".to_owned())],
            },
        ];
        for ty in types {
            assert_eq!(MetaTy::decode(&ty.encode()), Some(ty.clone()), "encoding {}", ty.encode());
        }
    }

    /// The records a dependent needs to tell a name it may spell from a name the
    /// image withheld, and from a macro it exports but cannot carry.
    #[test]
    fn the_surface_records_round_trip() {
        let mut index = MetaIndex { name: "dep".to_owned(), ..MetaIndex::default() };
        index.modules.push(MetaModule { path: "inner".to_owned() });
        index.modules.push(MetaModule { path: "a::b".to_owned() });
        index.traits.push(MetaTrait {
            path: "Named".to_owned(),
            // A lifetime, an undefaulted type, a defaulted one and a const
            // parameter: the four states a parameter's entry has to round-trip.
            params: vec![
                MetaParam { default: None, is_const: false },
                MetaParam { default: None, is_const: false },
                MetaParam { default: Some(MetaTy::Adt("geo::Point".to_owned())), is_const: false },
                MetaParam { default: None, is_const: true },
            ],
            methods: vec!["name".to_owned(), "title".to_owned()],
            provided: vec!["title".to_owned()],
            assoc_types: vec!["Item".to_owned()],
            assoc_bounds: vec![vec![MetaBound {
                path: "core::iter::Iterator".to_owned(),
                args: Some(Vec::new()),
                bindings: Vec::new(),
            }]],
            // A bound with no arguments, one whose arguments name the declaring
            // trait's own `Self` and bind an associated type, and one whose
            // arguments the image could not spell: the three spellings a bound has
            // to round-trip.
            supertraits: vec![
                MetaBound { path: "core::marker::Sized".to_owned(), args: Some(Vec::new()), bindings: Vec::new() },
                MetaBound {
                    path: "core::ops::Add".to_owned(),
                    args: Some(vec![MetaTy::Param(0)]),
                    bindings: vec![("Output".to_owned(), MetaTy::Param(0))],
                },
                MetaBound { path: "de::Unknown".to_owned(), args: None, bindings: Vec::new() },
            ],
            markers: vec!["Copy".to_owned()],
            whole: true,
            unsafety: false,
            assoc_consts: vec![
                MetaTraitConst {
                    name: "LIMIT".to_owned(),
                    ty: MetaTy::Param(0),
                    provided: false,
                    value: None,
                },
                MetaTraitConst {
                    name: "WIDTH".to_owned(),
                    ty: MetaTy::Primitive("u64".to_owned()),
                    provided: true,
                    value: Some(MetaConstVal::Int(7)),
                },
                MetaTraitConst {
                    name: "NAME".to_owned(),
                    ty: MetaTy::Str,
                    provided: true,
                    value: None,
                },
            ],
            private_supertraits: vec!["private::Sealed".to_owned()],
        });
        index.traits.push(MetaTrait {
            path: "de::Reader".to_owned(),
            params: Vec::new(),
            methods: Vec::new(),
            provided: Vec::new(),
            assoc_types: Vec::new(),
            assoc_bounds: Vec::new(),
            supertraits: Vec::new(),
            markers: Vec::new(),
            whole: false,
            unsafety: true,
            assoc_consts: Vec::new(),
            private_supertraits: Vec::new(),
        });
        index.opaque.push(MetaOpaque { path: "id".to_owned(), shape: MetaShape::Generic });
        index.opaque.push(MetaOpaque { path: "Holder".to_owned(), shape: MetaShape::Unspellable });
        index.opaque.push(MetaOpaque { path: "Id".to_owned(), shape: MetaShape::TypeAlias });
        index.aliases.push(MetaAlias {
            path: "Result".to_owned(),
            params: vec![None, Some(MetaTy::Adt("de::Error".to_owned()))],
            rhs: MetaTy::Result { ok: Box::new(MetaTy::Param(0)), err: Box::new(MetaTy::Param(1)) },
        });
        index.macros.push(MetaMacro { name: "twice".to_owned(), body: "( () => { 7 } ; ( $e : expr ) => { $e * 2 } )".to_owned() });
        index.macros.push(MetaMacro { name: "withheld_body".to_owned(), body: String::new() });
        index.reexports.push(MetaReexport { path: "Point".to_owned(), target: "geo::Point".to_owned() });
        let bytes = write_meta(&index);
        let read = read_meta(&bytes).unwrap();
        assert_eq!(read, index);
        assert_eq!(read.withheld("id"), Some(MetaShape::Generic));
        assert_eq!(read.withheld("Holder"), Some(MetaShape::Unspellable));
        assert_eq!(read.withheld("Id"), Some(MetaShape::TypeAlias));
        assert_eq!(read.alias("Result").map(|alias| alias.params.len()), Some(2));
        assert_eq!(read.alias("Result").map(|alias| alias.rhs.encode()), Some("Result<param:0,param:1>".to_owned()));
        assert_eq!(read.alias("id"), None);
        assert_eq!(read.withheld("Point"), None);
        assert!(read.exports_macro("twice"));
        assert!(!read.exports_macro("thrice"));
        assert_eq!(read.macro_body("twice"), Some("( () => { 7 } ; ( $e : expr ) => { $e * 2 } )"));
        assert_eq!(read.macro_body("withheld_body"), Some(""));
        assert_eq!(read.macro_body("thrice"), None);
        assert_eq!(read.trait_item("Named").map(|item| item.methods.len()), Some(2));
        assert!(read.module("a::b").is_some());
    }

    /// A macro's body is token text, and a record is one line: everything a
    /// source may write inside arms — a tab between tokens, a newline inside a
    /// string literal, the backslash of an escape, and `$crate` — has to come back
    /// byte for byte, because the consuming crate re-reads it as arms and a
    /// changed character changes the expansion.
    #[test]
    fn a_macro_body_survives_a_hostile_round_trip() {
        let bodies = [
            "( () => { 7 } )",
            "(\t$e : expr ) => { \"a\\tb\" }\n)",
            "( () => { \"line one\nline two\" } )",
            "( () => { $crate :: inner :: helper () } )",
            "( ($($t:tt)*) => { [ $($t)* ] } )",
            "( () => { '\\'' } )",
        ];
        for body in bodies {
            let mut index = MetaIndex { name: "dep".to_owned(), ..MetaIndex::default() };
            index.macros.push(MetaMacro { name: "m".to_owned(), body: body.to_owned() });
            let bytes = write_meta(&index);
            assert_eq!(bytes.iter().filter(|byte| **byte == b'\n').count(), 3, "magic, crate and one macro line: {body:?}");
            let read = read_meta(&bytes).unwrap();
            assert_eq!(read.macros.len(), 1);
            assert_eq!(read.macros[0].body, body);
        }
    }

    /// A derive a dependency re-exported crosses as its path, the proc-macro
    /// crate that declares it, the macro's name and the dylib file the declaring
    /// crate linked it from.
    #[test]
    fn a_proc_macro_reexport_survives_a_round_trip() {
        let mut index = MetaIndex { name: "clap".to_owned(), ..MetaIndex::default() };
        index.proc_macro_reexports.push(MetaProcMacroReexport {
            path: "Parser".to_owned(),
            krate: "clap_derive".to_owned(),
            name: "Parser".to_owned(),
            dylib: "libclap_derive-0a1b2c3d4e5f6a7b.so".to_owned(),
        });
        let bytes = write_meta(&index);
        let read = read_meta(&bytes).expect("the record round-trips");
        assert_eq!(read.proc_macro_reexports, index.proc_macro_reexports);
    }

    /// the refusal a dependent gets quotes the shape, so an unknown one must not
    /// be guessed at.
    #[test]
    fn an_unknown_withheld_shape_is_refused() {
        assert!(matches!(
            read_meta(format!("{MAGIC}\nwithheld\tid\thigher-ranked\n").as_bytes()),
            Err(MetaError::Record(_))
        ));
    }

    #[test]
    fn an_unknown_image_is_refused_not_ignored() {
        assert_eq!(read_rustc_meta(b"junk").err(), Some(MetaError::NotBuilt));
        assert_eq!(read_rustc_meta(b"").err(), Some(MetaError::Corrupt));
        // A file that is not an image at all is corrupt; rustc's image is a
        // format this build does not read.
        assert_eq!(read_meta(b"junk").err(), Some(MetaError::Corrupt));
        assert_eq!(read_meta(b"").err(), Some(MetaError::Corrupt));
        assert_eq!(read_meta(b"rust\x00\x01\x02").err(), Some(MetaError::NotBuilt));
        assert!(matches!(
            read_meta(format!("{MAGIC}\nfn\tonly-a-path\n").as_bytes()),
            Err(MetaError::Record(_))
        ));
        // A previous image of ours is refused by the version it names.
        assert_eq!(
            read_meta(b"BUSTYMETA4\ncrate\tdep\n").err(),
            Some(MetaError::Version { found: "BUSTYMETA4".to_owned() })
        );
    }

    /// The image immediately before this one is refused by name, not read as its
    /// successor. `BUSTYMETA12`'s `struct` record has no repr field, so a v13
    /// reader would take its first variant for one — the version is the difference
    /// between a rebuild and a layout built from a variant name.
    #[test]
    fn the_previous_image_is_refused_by_name_rather_than_read() {
        for older in ["BUSTYMETA11", "BUSTYMETA12", "BUSTYMETA13"] {
            assert_eq!(
                read_meta(format!("{older}\ncrate\tdep\n").as_bytes()).err(),
                Some(MetaError::Version { found: older.to_owned() })
            );
        }
    }

    /// A v13 image that carries the record this reader added is refused by its
    /// **version**, not as a record it could not read. That is the half a user
    /// meets: the dispatch below refuses a kind it does not know (`Record`), which
    /// reads as a corrupt image about a file that is a perfectly good one from
    /// another build. The `reexport-crate` line is the one that separates the two
    /// sentences, because it is what the bump is for.
    #[test]
    fn an_older_image_that_carries_the_new_record_is_a_version_not_a_corrupt_record() {
        let image = "BUSTYMETA13\ncrate\tdep\nreexport-crate\t__private::quote\tquote\n";
        assert_eq!(
            read_meta(image.as_bytes()).err(),
            Some(MetaError::Version { found: "BUSTYMETA13".to_owned() })
        );
        // And the same line under this image's magic is a record this reader takes,
        // so the assertion above is about the version line and not about
        // `reexport-crate` being unreadable at all.
        let ours = format!("{MAGIC}\ncrate\tdep\nreexport-crate\t__private::quote\tquote\n");
        let index = read_meta(ours.as_bytes()).expect("this build's own image is readable");
        assert_eq!(index.reexport_crates.len(), 1);
        assert_eq!(index.reexport_crates[0].krate, "quote");
    }

    /// `BUSTYMETA19`'s record: a shipped macro a crate re-exported, by the path the
    /// `pub use` gave and the shipped macro it expands as. An image that *skipped*
    /// the kind would answer a dependent's `dep::__private::format!` as a path the
    /// dependency does not export, which is a false statement about a program rustc
    /// builds — so the version line is what keeps the old and the new apart.
    #[test]
    fn a_macro_reexport_carries_its_path_and_the_macro_it_expands_as() {
        let image = format!("{MAGIC}\ncrate\tdep\nmacro-reexport\t__private::format\tformat\n");
        let index = read_meta(image.as_bytes()).expect("this build's own image is readable");
        assert_eq!(
            index.macro_reexports,
            vec![MetaMacroReexport { path: "__private::format".to_owned(), name: "format".to_owned() }]
        );
        // The renaming case is why the two fields are not one name: `pub use
        // alloc::format as fmt;` gives the path `fmt` and the macro `format`.
        let renamed = format!("{MAGIC}\ncrate\tdep\nmacro-reexport\t__private::fmt\tformat\n");
        let index = read_meta(renamed.as_bytes()).expect("a renamed re-export is readable");
        assert_eq!(index.macro_reexports[0].name, "format");
        // Written out and read back, the record is the same one.
        let written = String::from_utf8(write_meta(&index)).expect("text");
        assert!(written.contains("\nmacro-reexport\t__private::fmt\tformat\n"), "{written}");
        assert_eq!(read_meta(written.as_bytes()).expect("round trip").macro_reexports, index.macro_reexports);
        // And an earlier magic carrying the record is a version refusal, not a
        // corrupt record.
        let older = "BUSTYMETA18\ncrate\tdep\nmacro-reexport\t__private::format\tformat\n";
        assert_eq!(
            read_meta(older.as_bytes()).err(),
            Some(MetaError::Version { found: "BUSTYMETA18".to_owned() })
        );
    }

    /// A `union` crosses as its own record kind: a dependent that reads it lays
    /// every field at offset 0 and requires an `unsafe` block to read one. A v12
    /// image dropped it silently, and the dependent was told `cannot find type`
    /// about a type the crate exports.
    #[test]
    fn a_union_crosses_as_a_union_and_not_as_a_struct() {
        let mut index = MetaIndex { name: "dep".to_owned(), ..MetaIndex::default() };
        index.structs.push(MetaStruct {
            path: "Bits".to_owned(),
            symbol: "busty_dep_9".to_owned(),
            params: Vec::new(),
            kind: MetaKind::Union,
            repr: MetaRepr { c_order: true, transparent: false, align: 0 },
            non_exhaustive: false,
            variants: vec![MetaVariant {
                name: "Bits".to_owned(),
                tuple: false,
                named: true,
                discriminant: 0,
                fields: vec![
                    MetaField { name: "whole".to_owned(), ty: MetaTy::Primitive("u64".to_owned()), public: true },
                    MetaField { name: "half".to_owned(), ty: MetaTy::Primitive("u32".to_owned()), public: true },
                ],
            }],
        });
        let bytes = write_meta(&index);
        assert!(
            String::from_utf8_lossy(&bytes).contains("\nunion\tBits\tbusty_dep_9\t\tc\t-\tBits=0{+whole=u64|+half=u32}\n"),
            "the union record spells its kind and its repr: {}",
            String::from_utf8_lossy(&bytes)
        );
        let read = read_meta(&bytes).unwrap();
        assert_eq!(read.structure("Bits").map(|structure| structure.kind), Some(MetaKind::Union));
        assert_eq!(read, index);
    }

    /// A `#[repr]` a type declared is a layout a dependent builds, and the three
    /// spellings a type can write — none, `repr(C)`, and `align(16)` beside
    /// `transparent` — all round-trip. The alignment is the one the writer used to
    /// *drop* the type for carrying no field.
    #[test]
    fn a_repr_crosses_so_a_dependent_lays_the_type_out_as_its_crate_did() {
        let spellings = [
            (MetaRepr::default(), "-"),
            (MetaRepr { c_order: true, transparent: false, align: 0 }, "c"),
            (MetaRepr { c_order: false, transparent: true, align: 16 }, "t.a16"),
            (MetaRepr { c_order: true, transparent: true, align: 8 }, "c.t.a8"),
        ];
        for (repr, spelled) in spellings {
            assert_eq!(repr.encode(), spelled);
            assert_eq!(MetaRepr::decode(spelled), Some(repr));
        }
        // A layout token this reader does not know is refused rather than guessed:
        // an alignment it invented is a wrong size in every struct that holds it.
        assert_eq!(MetaRepr::decode("bogus"), None);
        assert_eq!(MetaRepr::decode("a16x"), None);
    }

    /// An enum's discriminants cross with the variants, so `E::B as i64` in a
    /// dependent reads the number the declaring crate wrote and not the dependent's
    /// own enumeration order.
    #[test]
    fn discriminants_cross_so_a_tag_is_the_declaring_crates_number() {
        let mut index = MetaIndex { name: "dep".to_owned(), ..MetaIndex::default() };
        let variant = |name: &str, discriminant: i128| MetaVariant {
            name: name.to_owned(),
            tuple: false,
            named: false,
            fields: Vec::new(),
            discriminant,
        };
        index.structs.push(MetaStruct {
            path: "Code".to_owned(),
            symbol: "busty_dep_7".to_owned(),
            params: Vec::new(),
            kind: MetaKind::Enum,
            repr: MetaRepr::default(),
            // A declaration a dependent may neither build nor match whole: the
            // `x` spelling is the whole of what carries it.
            non_exhaustive: true,
            variants: vec![variant("Ok", 200), variant("Moved", 301), variant("Teapot", 418)],
        });
        let bytes = write_meta(&index);
        assert!(String::from_utf8_lossy(&bytes).contains("\tOk=200\tMoved=301\tTeapot=418\n"));
        let read = read_meta(&bytes).unwrap();
        assert_eq!(
            read.structure("Code").map(|structure| structure.variants.iter().map(|variant| variant.discriminant).collect::<Vec<_>>()),
            Some(vec![200, 301, 418])
        );
        // A variant record with no tag value is a shape this reader does not know:
        // guessing it from the variant's position is the wrong number this field
        // exists to prevent.
        assert!(matches!(
            read_meta(format!("{MAGIC}\nenum\tE\tsym\t\t-\tA=0\tB\n").as_bytes()),
            Err(MetaError::Record(_))
        ));
    }

    /// `unsafe` on a function, a method, a trait impl's method and a `trait`
    /// declaration: the fact a dependent's call site asks the callee's def row
    /// for, and the one its own `impl` of that trait is held to. A record without
    /// the field is refused rather than read as safe.
    #[test]
    fn unsafe_crosses_on_every_record_that_carries_it() {
        let mut index = MetaIndex { name: "dep".to_owned(), ..MetaIndex::default() };
        index.fns.push(function("dangerous"));
        index.methods.push(MetaMethod {
            ty: "Point".to_owned(),
            name: "also_dangerous".to_owned(),
            symbol: "busty_dep_2".to_owned(),
            type_params: Vec::new(),
            bounds: Vec::new(),
            calls: Vec::new(),
                    receiver: MetaReceiver::Ref,
            params: vec![MetaTy::Ref { path: "Point".to_owned(), mutable: false }],
            ret: MetaTy::Unit,
            unsafety: true,
        });
        index.trait_methods.push(MetaTraitMethod {
            impl_ix: None,
            trait_path: "core::cmp::Ord".to_owned(),
            self_ty: "Point".to_owned(),
            name: "cmp".to_owned(),
            symbol: "busty_dep_3".to_owned(),
            type_params: Vec::new(),
            receiver: MetaReceiver::Ref,
            params: vec![MetaTy::Ref { path: "Point".to_owned(), mutable: false }],
            ret: MetaTy::Primitive("i64".to_owned()),
            unsafety: true,
            sized_self: false,
        });
        index.traits.push(MetaTrait {
            path: "Pod".to_owned(),
            params: Vec::new(),
            methods: vec!["bytes".to_owned()],
            provided: Vec::new(),
            assoc_types: Vec::new(),
            assoc_bounds: Vec::new(),
            supertraits: Vec::new(),
            markers: Vec::new(),
            whole: true,
            unsafety: true,
            assoc_consts: Vec::new(),
            private_supertraits: Vec::new(),
        });
        let bytes = write_meta(&index);
        let read = read_meta(&bytes).unwrap();
        assert_eq!(read, index);
        assert_eq!(read.function("dangerous").map(|function| function.unsafety), Some(true));
        assert_eq!(read.methods_of("Point").next().map(|method| method.unsafety), Some(true));
        assert_eq!(read.trait_methods_of("Point").next().map(|method| method.unsafety), Some(true));
        assert_eq!(read.traits.iter().find(|item| item.path == "Pod").map(|item| item.unsafety), Some(true));
        // `safe` and `unsafe` are the only two spellings these records have: a
        // third is a record this reader cannot answer for, and a `trait` record
        // that lost the field must not be read as a trait that promises nothing.
        assert!(matches!(
            read_meta(format!("{MAGIC}\nfn\tf\tsym\t\ti64\tmaybe\n").as_bytes()),
            Err(MetaError::Record(_))
        ));
        assert!(matches!(
            read_meta(format!("{MAGIC}\ntrait\tPod\t\tbytes\t\t\twhole\t\t\n").as_bytes()),
            Err(MetaError::Record(_))
        ));
    }

    /// A bound's three spellings: no arguments, arguments that name the declaring
    /// trait's own `Self` position and bind an associated type, and arguments the
    /// image could not spell — which a dependent reads as a supertrait it knows
    /// exists and an obligation it does not ask.
    #[test]
    fn a_trait_bound_round_trips_with_its_arguments_and_bindings() {
        let bound = MetaBound {
            path: "core::ops::Add".to_owned(),
            args: Some(vec![MetaTy::Param(0)]),
            bindings: vec![("Output".to_owned(), MetaTy::Param(0))],
        };
        assert_eq!(bound.encode(), "core::ops::Add(param:0,Output=param:0)");
        assert_eq!(MetaBound::decode(&bound.encode()), Some(bound));
        let bare = MetaBound { path: "core::marker::Sized".to_owned(), args: Some(Vec::new()), bindings: Vec::new() };
        assert_eq!(bare.encode(), "core::marker::Sized");
        assert_eq!(MetaBound::decode("core::marker::Sized"), Some(bare));
        let unknown = MetaBound { path: "de::Unknown".to_owned(), args: None, bindings: Vec::new() };
        assert_eq!(unknown.encode(), "de::Unknown?");
        assert_eq!(MetaBound::decode("de::Unknown?"), Some(unknown));
        // A bound two arguments wide, one of them a raw pointer whose spelling has
        // a space in it: the separator is `,`, which no type spells.
        let wide = MetaBound {
            path: "core::ops::Add".to_owned(),
            args: Some(vec![MetaTy::Ptr { mutable: true, pointee: Box::new(MetaTy::Primitive("u8".to_owned())) }]),
            bindings: Vec::new(),
        };
        assert_eq!(wide.encode(), "core::ops::Add(*mut u8)");
        assert_eq!(MetaBound::decode(&wide.encode()), Some(wide));
        let tuple = MetaBound {
            path: "core::iter::IntoIterator".to_owned(),
            args: Some(Vec::new()),
            bindings: vec![(
                "Item".to_owned(),
                MetaTy::Tuple { elems: vec![MetaTy::Param(0), MetaTy::Param(1), MetaTy::Param(2)] },
            )],
        };
        assert_eq!(tuple.encode(), "core::iter::IntoIterator(Item=(param:0,param:1,param:2))");
        assert_eq!(MetaBound::decode(&tuple.encode()), Some(tuple));
    }
}
