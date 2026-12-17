//! Dependency metadata.
//!
//! Two formats, and they are not the same one. Crates this compiler builds get
//! **this** compiler's `.rmeta`; the sysroot does not, so the reader below has to
//! speak rustc's format, which is unstable and version-locked to the toolchain
//! (`RUSTC_META_VERSION`). That lock is why the reader is its own crate: it is the
//! only place in the tree where a rustc upgrade is a code change.
//!
//! Our own image is a line-oriented text format, `BUSTYMETA10`, because the one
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
/// `BUSTYMETA13` is the first that can spell the floor's `Result<A, B>` in a
/// signature (`Result<ok,err>`). `BUSTYMETA12` had no spelling for it, and a
/// signature the writer cannot spell is a row the image does not carry: a
/// dependency's `impl FromStr` reached a dependent as **no impl at all**, so
/// `"4".parse()` silently resolved to the integer parse — a wrong answer, not a
/// refusal. A v12 reader meets `Result<` in a type and answers
/// [`MetaError::Record`], so the number is the difference between a version
/// refusal and a rebuild, as every number before it.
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
pub const MAGIC: &str = "BUSTYMETA13";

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
    Vec { elem: Box<MetaTy> },
    Option { elem: Box<MetaTy> },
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
            MetaTy::Vec { elem } => format!("Vec<{}>", elem.encode()),
            MetaTy::Option { elem } => format!("Option<{}>", elem.encode()),
            MetaTy::Result { ok, err } => format!("Result<{},{}>", ok.encode(), err.encode()),
            MetaTy::Adt(path) => path.clone(),
            MetaTy::Opaque { size, align } => format!("opaque:{size}/{align}"),
            MetaTy::Param(at) => format!("param:{at}"),
            MetaTy::Ref { path, mutable: false } => format!("&{path}"),
            MetaTy::Ref { path, mutable: true } => format!("&mut {path}"),
            MetaTy::Ptr { mutable: false, pointee } => format!("*const {}", pointee.encode()),
            MetaTy::Ptr { mutable: true, pointee } => format!("*mut {}", pointee.encode()),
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
            '>' | ']' | ')' => depth -= 1,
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
                    return Some(MetaTy::Array { elem: Box::new(decode_ty(elem)?), len: len.trim().parse().ok()? });
                }
                return Some(MetaTy::Slice { elem: Box::new(decode_ty(inner)?), mutable: false });
            }
            if let Some(rest) = text.strip_prefix("param:") {
                return Some(MetaTy::Param(rest.parse().ok()?));
            }
            if let Some(rest) = text.strip_prefix("opaque:") {
                let (size, align) = rest.split_once('/')?;
                return Some(MetaTy::Opaque { size: size.parse().ok()?, align: align.parse().ok()? });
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
            // An ADT path: `a::B` or a bare `B` for a crate-root type. A token
            // with no `::` and no shape above is still a path — the writer only
            // spells ADTs this way.
            if !text.is_empty() && text.chars().all(|c| c.is_alphanumeric() || c == ':' || c == '_') {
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
    pub params: Vec<MetaTy>,
    pub ret: MetaTy,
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
    pub receiver: MetaReceiver,
    /// The parameters as written, receiver first when `receiver` is not `None`.
    pub params: Vec<MetaTy>,
    pub ret: MetaTy,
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
    /// The parameters the declaration writes, in order: `None` for one that
    /// declares no default, `Some(ty)` for one that does. The count is what an
    /// `E0107` is asked about; a foreign generic's shape is its size, which its
    /// members carry as [`MetaTy::Opaque`], so a parameter is an arity and a
    /// default here and nothing a name resolves to.
    pub params: Vec<Option<MetaTy>>,
    /// For a struct, the one variant's fields. For an enum, one entry per variant.
    pub variants: Vec<MetaVariant>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetaKind {
    Struct,
    Enum,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaVariant {
    pub name: String,
    /// Whether the variant was written with parentheses (tuple fields) or braces.
    pub tuple: bool,
    pub named: bool,
    pub fields: Vec<MetaField>,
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

/// The shape a public item has that stopped the image from carrying it.
///
/// The dependent's own diagnostic quotes this: an item the image withholds is
/// refused by the shape that withheld it, because saying "no such item" would
/// claim the dependency does not export a name it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetaShape {
    /// A function, type or constant with its own type parameters: the image
    /// carries no generics.
    Generic,
    /// A signature or field naming a type the image has no spelling for.
    Unspellable,
    /// A `type` alias: a name in the type namespace this image has no record for.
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
            MetaShape::Generic => "generic, and this build's metadata carries no generic items",
            MetaShape::Unspellable => {
                "of a shape this build's metadata image has no spelling for (a field or a signature names a type only its own crate can name)"
            }
            MetaShape::TypeAlias => "a `type` alias, and this build's metadata image carries no aliases",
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
    /// The declaration's parameters after `Self`, in the order written: `None`
    /// for one that declares no default, `Some(ty)` for one that does. The count
    /// is what an `E0107` is asked about and the default position is what says
    /// which are optional — `trait IntoDeserializer<'de, E = Error>` takes two
    /// and may be written with one. A lifetime is an entry like any other: it
    /// occupies an argument position, and declares no default.
    pub params: Vec<Option<MetaTy>>,
    pub methods: Vec<String>,
    /// The subset of `methods` the declaration gives a body: an impl of this
    /// trait may leave each one out, and a call through the impl runs the body.
    pub provided: Vec<String>,
    /// The associated types the declaration names, in the order written.
    pub assoc_types: Vec<String>,
    /// Whether the defining crate read the declaration whole. A declaration it
    /// stopped reading part way carries the members it reached and no others, and
    /// a dependent that judged an `impl` against that list would call every
    /// method it never reached a name the trait does not have — so a partial list
    /// is a list no dependent judges against.
    pub whole: bool,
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
    /// The associated constants of the types this image carries, inherent and
    /// through a carried trait, with the scalar each folded to.
    pub assoc_consts: Vec<MetaAssocConst>,
    pub consts: Vec<MetaConst>,
    pub structs: Vec<MetaStruct>,
    pub modules: Vec<MetaModule>,
    pub traits: Vec<MetaTrait>,
    /// The public items this image withholds, by path, with the shape that
    /// withheld them: a dependent that names one is told which shape, not that
    /// the item is missing.
    pub opaque: Vec<MetaOpaque>,
    /// The `#[macro_export]` macros, by the name a dependent invokes them by,
    /// with their arms' token text.
    pub macros: Vec<MetaMacro>,
    pub reexports: Vec<MetaReexport>,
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
        out.push('\t');
        out.push_str(&function.params.iter().map(MetaTy::encode).collect::<Vec<_>>().join(","));
        out.push('\t');
        out.push_str(&function.ret.encode());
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
        out.push_str(method.receiver.encode());
        out.push('\t');
        out.push_str(&method.params.iter().map(MetaTy::encode).collect::<Vec<_>>().join(","));
        out.push('\t');
        out.push_str(&method.ret.encode());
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
        out.push_str(method.receiver.encode());
        out.push('\t');
        out.push_str(&method.params.iter().map(MetaTy::encode).collect::<Vec<_>>().join(","));
        out.push('\t');
        out.push_str(&method.ret.encode());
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
        out.push_str(
            &structure
                .params
                .iter()
                .map(|param| match param {
                    None => "-".to_owned(),
                    Some(ty) => ty.encode(),
                })
                .collect::<Vec<String>>()
                .join("|"),
        );
        for variant in &structure.variants {
            out.push('\t');
            out.push_str(&variant.name);
            if variant.tuple {
                out.push('(');
            } else if variant.named || structure.kind == MetaKind::Struct {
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
            } else if variant.named || structure.kind == MetaKind::Struct {
                out.push('}');
            }
        }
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
        out.push_str(
            &trait_item
                .params
                .iter()
                .map(|param| match param {
                    None => "-".to_owned(),
                    Some(ty) => ty.encode(),
                })
                .collect::<Vec<String>>()
                .join("|"),
        );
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
        out.push('\n');
    }
    for item in &index.opaque {
        out.push_str("withheld\t");
        out.push_str(&item.path);
        out.push('\t');
        out.push_str(item.shape.encode());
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
                let params = parts.next().unwrap_or("");
                let ret = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let params = match params.is_empty() {
                    true => Vec::new(),
                    false => decode_ty_list(params).ok_or_else(|| MetaError::Record(line.to_owned()))?,
                };
                index.fns.push(MetaFn {
                    path: path.to_owned(),
                    symbol: symbol.to_owned(),
                    params,
                    ret: MetaTy::decode(ret).ok_or_else(|| MetaError::Record(line.to_owned()))?,
                });
            }
            Some("method") => {
                let ty = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let name = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let symbol = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let receiver = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let params = parts.next().unwrap_or("");
                let ret = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let params = match params.is_empty() {
                    true => Vec::new(),
                    false => decode_ty_list(params).ok_or_else(|| MetaError::Record(line.to_owned()))?,
                };
                index.methods.push(MetaMethod {
                    ty: ty.to_owned(),
                    name: name.to_owned(),
                    symbol: symbol.to_owned(),
                    receiver: MetaReceiver::decode(receiver).ok_or_else(|| MetaError::Record(line.to_owned()))?,
                    params,
                    ret: MetaTy::decode(ret).ok_or_else(|| MetaError::Record(line.to_owned()))?,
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
            Some("trait-method") => {
                let impl_ix = match parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))? {
                    "-" => None,
                    text => Some(text.parse::<usize>().map_err(|_| MetaError::Record(line.to_owned()))?),
                };
                let trait_path = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let self_ty = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let name = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let symbol = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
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
                    receiver: MetaReceiver::decode(receiver).ok_or_else(|| MetaError::Record(line.to_owned()))?,
                    params,
                    ret: MetaTy::decode(ret).ok_or_else(|| MetaError::Record(line.to_owned()))?,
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
                        .map(|param| match param {
                            "-" => Ok(None),
                            ty => MetaTy::decode(ty).map(Some).ok_or(MetaError::Record(line.to_owned())),
                        })
                        .collect::<Result<Vec<Option<MetaTy>>, MetaError>>()?,
                };
                let methods = list(parts.next());
                let provided = list(parts.next());
                let assoc_types = list(parts.next());
                let whole = match parts.next().unwrap_or("whole") {
                    "whole" => true,
                    "partial" => false,
                    _ => return Err(MetaError::Record(line.to_owned())),
                };
                index.traits.push(MetaTrait { path: path.to_owned(), params, methods, provided, assoc_types, whole });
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
            Some(kind @ ("struct" | "enum")) => {
                let path = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let symbol = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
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
                let mut structure = MetaStruct {
                    path: path.to_owned(),
                    symbol: symbol.to_owned(),
                    params,
                    kind: match kind {
                        "struct" => MetaKind::Struct,
                        _ => MetaKind::Enum,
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
    if open == text.len() {
        return Some(MetaVariant { name: text.to_owned(), tuple: false, named: false, fields: Vec::new() });
    }
    let (name, body) = (&text[..open], text.get(open + 1..text.len().checked_sub(1)?)?);
    if !text.ends_with(close) {
        return None;
    }
    let mut variant = MetaVariant { name: name.to_owned(), tuple, named, fields: Vec::new() };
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

#[cfg(test)]
mod tests {
    use super::*;

    fn function(path: &str) -> MetaFn {
        MetaFn {
            path: path.to_owned(),
            symbol: "busty_dep_4".to_owned(),
            params: vec![MetaTy::Primitive("i64".to_owned()), MetaTy::Str, MetaTy::Slice { elem: Box::new(MetaTy::Primitive("u8".to_owned())), mutable: true }],
            ret: MetaTy::Adt("Point".to_owned()),
        }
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
            receiver: MetaReceiver::Ref,
            params: vec![MetaTy::Str],
            ret: MetaTy::String,
        });
        index.trait_methods.push(MetaTraitMethod {
            impl_ix: None,
            trait_path: "Doubling".to_owned(),
            self_ty: "u32".to_owned(),
            name: "doubled".to_owned(),
            symbol: "busty_heck_13".to_owned(),
            receiver: MetaReceiver::Ref,
            params: vec![MetaTy::Str],
            ret: MetaTy::Primitive("u32".to_owned()),
        });
        let bytes = write_meta(&index);
        let read = read_meta(&bytes).unwrap();
        assert_eq!(read, index);
        assert_eq!(read.trait_methods_of("str").map(|row| row.name.as_str()).collect::<Vec<_>>(), ["to_kebab_case"]);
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
            variants: vec![MetaVariant {
                name: "Point".to_owned(),
                tuple: false,
                named: true,
                fields: vec![
                    MetaField { name: "x".to_owned(), ty: MetaTy::Primitive("i64".to_owned()), public: true },
                    MetaField { name: "y".to_owned(), ty: MetaTy::Primitive("i64".to_owned()), public: false },
                ],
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
            receiver: MetaReceiver::None,
            params: vec![MetaTy::Primitive("i64".to_owned()), MetaTy::Primitive("i64".to_owned())],
            ret: point.clone(),
        });
        index.methods.push(MetaMethod {
            ty: "Point".to_owned(),
            name: "sum".to_owned(),
            symbol: "busty_dep_2".to_owned(),
            receiver: MetaReceiver::Ref,
            params: vec![point_ref.clone()],
            ret: MetaTy::Primitive("i64".to_owned()),
        });
        index.methods.push(MetaMethod {
            ty: "Point".to_owned(),
            name: "shift".to_owned(),
            symbol: "busty_dep_3".to_owned(),
            receiver: MetaReceiver::MutRef,
            params: vec![MetaTy::Ref { path: "Point".to_owned(), mutable: true }, MetaTy::Primitive("i64".to_owned())],
            ret: point.clone(),
        });
        // An associated function whose first argument is the type it hangs from:
        // it carries no receiver, and a reader that guessed one from the first
        // parameter would let `p.abs()` reach it.
        index.methods.push(MetaMethod {
            ty: "Point".to_owned(),
            name: "abs".to_owned(),
            symbol: "busty_dep_4".to_owned(),
            receiver: MetaReceiver::None,
            params: vec![point.clone()],
            ret: point.clone(),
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
            variants: vec![MetaVariant {
                name: "Buffer".to_owned(),
                tuple: false,
                named: true,
                fields: vec![MetaField {
                    name: "bytes".to_owned(),
                    ty: MetaTy::Opaque { size: 24, align: 1 },
                    public: false,
                }],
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
            MetaTy::Vec { elem: Box::new(MetaTy::Str) },
            MetaTy::Option { elem: Box::new(MetaTy::Adt("a::B".to_owned())) },
            MetaTy::Adt("a::B".to_owned()),
            MetaTy::Ref { path: "a::B".to_owned(), mutable: true },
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
            // A lifetime, an undefaulted type and a defaulted one: the three
            // states a parameter's entry has to round-trip.
            params: vec![None, None, Some(MetaTy::Adt("geo::Point".to_owned()))],
            methods: vec!["name".to_owned(), "title".to_owned()],
            provided: vec!["title".to_owned()],
            assoc_types: vec!["Item".to_owned()],
            whole: true,
        });
        index.traits.push(MetaTrait {
            path: "de::Reader".to_owned(),
            params: Vec::new(),
            methods: Vec::new(),
            provided: Vec::new(),
            assoc_types: Vec::new(),
            whole: false,
        });
        index.opaque.push(MetaOpaque { path: "id".to_owned(), shape: MetaShape::Generic });
        index.opaque.push(MetaOpaque { path: "Holder".to_owned(), shape: MetaShape::Unspellable });
        index.opaque.push(MetaOpaque { path: "Id".to_owned(), shape: MetaShape::TypeAlias });
        index.macros.push(MetaMacro { name: "twice".to_owned(), body: "( () => { 7 } ; ( $e : expr ) => { $e * 2 } )".to_owned() });
        index.macros.push(MetaMacro { name: "withheld_body".to_owned(), body: String::new() });
        index.reexports.push(MetaReexport { path: "Point".to_owned(), target: "geo::Point".to_owned() });
        let bytes = write_meta(&index);
        let read = read_meta(&bytes).unwrap();
        assert_eq!(read, index);
        assert_eq!(read.withheld("id"), Some(MetaShape::Generic));
        assert_eq!(read.withheld("Holder"), Some(MetaShape::Unspellable));
        assert_eq!(read.withheld("Id"), Some(MetaShape::TypeAlias));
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
}
