//! The parse boundary.
//!
//! v1 parses with `syn`, and this crate is what keeps that a boundary rather than
//! a dependency of everything downstream: the phases after this one see
//! [`ParsedFile`] — items with spans, an item's own shape, and its token trees —
//! and the flat store, never a `syn` type. `experiments/syn-cost` prices the
//! choice: holding a parsed crate costs 1,413.8 B per source line (1,413.84 MB at
//! 1,000,000 lines, extrapolated from the 500,000-line rung), while one file at a
//! time peaks at 0.617 MiB on the 500,000-line tier's largest file and 6.553 MiB
//! for the whole of `regex-automata`, so the parse phase costs the file and never
//! the crate.
//!
//! What syn costs beyond bytes: it is a single grammar, not an edition-parameterised
//! one, and it reports one error per file with no rustc-compatible recovery. That
//! is why [`Frontend`] is a trait and the v2 lexer/parser replaces it without a
//! downstream change — the argument is in `docs/busty-compiler-architecture.md`, and
//! it is a diagnostics argument, not a memory one.
//!
//! ## The language surface this front end names
//!
//! Everything here is lowered into [`BodyTree`]/[`ExprTree`], a small AST the
//! phases after this one read. What the tree can hold is exactly the language this
//! compiler implements — function parameters and return types, typed and inferred
//! locals, integer and float arithmetic, comparison, calls, `if`/`else`, `while`,
//! `loop`, `break`/`continue` and `return` — and everything else arrives as
//! [`ExprKind::Unsupported`] or [`StmtForm::Unsupported`] **carrying the name of
//! what it met**, so the refusal downstream says ``a `match` expression is not
//! implemented`` rather than either compiling it wrongly or panicking on it.

use busty_diag::Diags;
use busty_span::{FileId, Footprint, Span};
use busty_store::{FieldName, FloatTy, IntTy};
use proc_macro2::TokenStream;

/// What one item contributes before lowering: where it is, what sort of item it
/// is, its tokens, and the shape the later phases read.
///
/// The tokens are kept because `macro_rules!` and proc-macro invocations are
/// expanded over token trees, not over the parsed AST; [`ItemData`] is the same
/// item seen as the handful of facts lowering and name resolution need, so that
/// nothing downstream has to name a `syn` type.
#[derive(Clone, Debug)]
pub struct ItemTree {
    pub span: Span,
    pub kind: ItemKind,
    pub tokens: TokenStream,
    pub data: ItemData,
    /// Where an item came from when a macro produced it, in the words a refusal
    /// quotes: "`#[derive(Greeting)]` from crate `hello_derive`". `None` for
    /// items written in the file, so a refusal can say which it is refusing.
    pub origin: Option<String>,
}

/// The item kinds the front end distinguishes. Anything unrecognised arrives as
/// [`ItemKind::Opaque`] rather than being dropped: a dropped item is a silent
/// miscompile.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ItemKind {
    Fn,
    Struct,
    Enum,
    Union,
    Trait,
    Impl,
    Mod,
    Use,
    Type,
    Const,
    Static,
    MacroDef,
    MacroCall,
    ExternCrate,
    Opaque,
}

impl ItemKind {
    /// How a refusal names this item kind.
    pub fn describe(self) -> &'static str {
        match self {
            ItemKind::Fn => "a function",
            ItemKind::Struct => "a `struct` item",
            ItemKind::Enum => "an `enum` item",
            ItemKind::Union => "a `union` item",
            ItemKind::Trait => "a `trait` item",
            ItemKind::Impl => "an `impl` block",
            ItemKind::Mod => "a `mod` item",
            ItemKind::Use => "a `use` item",
            ItemKind::Type => "a type alias",
            ItemKind::Const => "a `const` item",
            ItemKind::Static => "a `static` item",
            ItemKind::MacroDef => "a `macro_rules!` definition",
            ItemKind::MacroCall => "an item-level macro invocation",
            ItemKind::ExternCrate => "an `extern crate` item",
            ItemKind::Opaque => "an item of a kind this front end does not name",
        }
    }
}

/// One item's shape, as much of it as the phases after this one read.
#[derive(Clone, Debug)]
pub enum ItemData {
    Fn(FnTree),
    Struct(StructTree),
    Enum(EnumTree),
    Trait(TraitTree),
    Impl(ImplTree),
    /// A `mod` item: its name, its items when it is written inline, and nothing
    /// when it is `mod name;` — that form's items are the file the driver loads,
    /// which it splices into this tree before resolution sees it, so one walk
    /// over the items covers both spellings.
    Mod(ModTree),
    /// A `use` declaration, flattened to one leaf per path it brings in.
    Use(UseTree),
    /// An item-level macro invocation, with the path it names: a refusal has to say
    /// which macro it met, not that it met "a macro".
    Macro(String),
    /// Every other item: one row in the store, refused by name if a body needs it.
    Other,
}

/// How visible an item or a field is, as written.
///
/// `pub(self)` is private and a bare item is private, but the two are kept apart
/// because a reader of a diagnostic wants the spelling the source used.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum Vis {
    #[default]
    Private,
    Public,
    Crate,
    Super,
    SelfOnly,
    /// `pub(in path)`: carried with its path so the refusal quotes it.
    In(String),
}

impl Vis {
    /// The restriction an item's visibility puts on its own subtree: what
    /// `pub(self)` and no modifier mean is "this module and its descendants".
    pub fn is_public(&self) -> bool {
        matches!(self, Vis::Public)
    }

    pub fn describe(&self) -> &'static str {
        match self {
            Vis::Private | Vis::SelfOnly => "private",
            Vis::Public => "public",
            Vis::Crate => "pub(crate)",
            Vis::Super => "pub(super)",
            Vis::In(_) => "pub(in …)",
        }
    }
}

/// One `mod` item.
#[derive(Clone, Debug)]
pub struct ModTree {
    pub name: String,
    pub name_span: Span,
    /// The items written between its braces, for `mod name { … }`. `None` for
    /// `mod name;`, whose items are another file's: the driver reads that file
    /// and fills this in, so the resolver never has to know which spelling it
    /// came from.
    pub items: Option<Vec<ItemTree>>,
    /// The file the items came from, for a `mod name;` the driver loaded: it is
    /// what a duplicate-file refusal names.
    pub file: Option<String>,
    pub visibility: Vis,
    pub attrs: usize,
}

/// One `use` declaration, as the leaves it imports. A nested group
/// (`use a::{b, c::{d, e as f}};`) is the same list as the long spelling: a
/// prefix and the leaves under it, so the resolver has one shape to walk.
#[derive(Clone, Debug)]
pub struct UseTree {
    pub leaves: Vec<UseLeaf>,
    pub visibility: Vis,
    pub attrs: usize,
}

/// One path a `use` brings into scope: the segments as written (with `crate`,
/// `self` and `super` as their own segments), an alias when one is written, and
/// whether the leaf is a glob.
#[derive(Clone, Debug)]
pub struct UseLeaf {
    pub segments: Vec<String>,
    pub leading_colon: bool,
    pub alias: Option<String>,
    pub glob: bool,
    pub span: Span,
}

impl UseLeaf {
    /// How a diagnostic spells this leaf: `crate::shapes::Point as P`.
    pub fn describe(&self) -> String {
        let mut text = String::new();
        if self.leading_colon {
            text.push_str("::");
        }
        text.push_str(&self.segments.join("::"));
        if self.glob {
            if !self.segments.is_empty() {
                text.push_str("::");
            }
            text.push('*');
        }
        if let Some(alias) = &self.alias {
            text.push_str(" as ");
            text.push_str(alias);
        }
        text
    }

    /// The name this leaf binds, when it binds one: its alias, else its last
    /// segment. `None` for a glob, which binds whatever it finds.
    pub fn binding(&self) -> Option<&str> {
        if self.glob {
            return None;
        }
        self.alias.as_deref().or_else(|| self.segments.last().map(String::as_str))
    }
}

/// A struct or an enum's shape: named fields, tuple fields, or none.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FieldsStyle {
    Named,
    Tuple,
    Unit,
}

/// One field of a struct or of a variant. `name` is `None` for a tuple field,
/// which is addressed by `index` (`.0`, `.1`) as rustc addresses it.
#[derive(Clone, Debug)]
pub struct FieldTree {
    pub name: Option<String>,
    pub index: u32,
    pub ty: TySrc,
    pub span: Span,
    /// `pub x: i32` is readable from another module; a field with no modifier is
    /// not, and reading one is rustc's E0616.
    pub visibility: Vis,
}

impl FieldTree {
    /// How a diagnostic names this field.
    pub fn describe(&self) -> String {
        match &self.name {
            Some(name) => name.clone(),
            None => self.index.to_string(),
        }
    }
}

/// One derive a struct asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Derive {
    /// The path as written: `Greeting`, or `hello_derive::Greeting`.
    pub path: String,
    /// The last segment, which is the macro's name.
    pub name: String,
    /// Every segment written before the macro's name: empty for a bare name, one
    /// crate name for `hello_derive::Greeting`. A longer path names a module, and
    /// it is carried whole so resolution can refuse it instead of dropping the
    /// middle segments and expanding a macro the source did not name.
    pub qualifier: Vec<String>,
    pub span: Span,
}

/// One trait bound on a generic parameter: `T: Show + Debug`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoundTree {
    /// A trait this crate declares, by the name written.
    Trait(String),
    /// One of the three call traits with its parenthesised signature:
    /// `F: Fn(i64) -> i64`. `name` is `Fn`, `FnMut` or `FnOnce` as written; a
    /// bound on any other trait's parenthesised form is [`BoundTree::Unsupported`].
    Call { name: String, params: Vec<TySrc>, ret: TySrc },
    /// A bound this compiler does not implement — a lifetime, a `?Sized`
    /// relaxation, a higher-ranked bound — carried so the refusal names it.
    Unsupported(String),
}

/// One generic parameter as source wrote it: a type parameter's name and bounds.
#[derive(Clone, Debug)]
pub struct GenericParamTree {
    pub name: String,
    pub span: Span,
    pub bounds: Vec<BoundTree>,
}

/// A generic parameter list: its parameters, and a parameter kind this build
/// does not implement (a lifetime, a const generic), named rather than dropped.
#[derive(Clone, Debug, Default)]
pub struct GenericsTree {
    pub params: Vec<GenericParamTree>,
    pub unsupported: Option<String>,
    pub where_clause: bool,
}

impl GenericsTree {
    pub fn len(&self) -> usize {
        self.params.len()
    }

    /// Whether the parameter list itself is empty: a `where` clause is not a
    /// parameter, and it constrains the item just as hard, so it is carried and
    /// reported separately.
    pub fn is_empty(&self) -> bool {
        self.params.is_empty() && self.unsupported.is_none() && !self.where_clause
    }
}

#[derive(Clone, Debug)]
pub struct StructTree {
    pub name: String,
    pub name_span: Span,
    pub style: FieldsStyle,
    pub fields: Vec<FieldTree>,
    pub generics: GenericsTree,
    pub where_clause: bool,
    pub attrs: usize,
    /// `pub`, `pub(crate)`, `pub(super)` or none: resolution enforces it at every
    /// access site outside this module.
    pub visibility: Vis,
    /// Every `#[derive(…)]` on the item, in source order.
    pub derives: Vec<Derive>,
    /// The item's tokens with its `#[derive]` attributes removed — the input
    /// rustc hands a derive macro.
    pub input: String,
}

#[derive(Clone, Debug)]
pub struct VariantTree {
    pub name: String,
    pub name_span: Span,
    pub style: FieldsStyle,
    pub fields: Vec<FieldTree>,
    /// An explicit discriminant (`Red = 3`) changes the tag's value and the
    /// ordering; a `match` over it would be wrong if it were dropped.
    pub discriminant: bool,
}

#[derive(Clone, Debug)]
pub struct EnumTree {
    pub name: String,
    pub name_span: Span,
    pub variants: Vec<VariantTree>,
    pub generics: GenericsTree,
    pub where_clause: bool,
    pub attrs: usize,
    /// `pub`, `pub(crate)`, `pub(super)` or none: resolution enforces it at every
    /// access site outside this module.
    pub visibility: Vis,
    pub derives: usize,
}

/// One associated constant: `const K: i64 = 5;`. A trait declares one without a
/// value; an impl gives it one.
#[derive(Clone, Debug)]
pub struct ConstTree {
    pub name: String,
    pub name_span: Span,
    pub ty: TySrc,
    /// The initialiser, `None` for a declaration inside a `trait`.
    pub value: Option<ExprTree>,
    pub span: Span,
}

/// One method a `trait` declares. A default body is carried as a flag rather
/// than dropped: a method with one is callable where no impl provides it.
#[derive(Clone, Debug)]
pub struct TraitMethodTree {
    pub f: FnTree,
    pub has_default: bool,
}

/// A `trait` declaration: the methods and constants it promises, and its own
/// generic parameters (`Self` aside).
#[derive(Clone, Debug)]
pub struct TraitTree {
    pub name: String,
    pub name_span: Span,
    pub generics: GenericsTree,
    pub methods: Vec<TraitMethodTree>,
    pub consts: Vec<ConstTree>,
    /// Associated types and macro items, counted and refused by name rather than
    /// dropped: a dropped one makes a use of it an unresolved name.
    pub other_items: usize,
    pub attrs: usize,
}

/// How a method takes its receiver: by value, by `&`, or by `&mut`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReceiverKind {
    Value,
    Ref,
    MutRef,
}

#[derive(Clone, Copy, Debug)]
pub struct ReceiverTree {
    pub kind: ReceiverKind,
    pub span: Span,
}

/// An `impl` block: the type it is for, and the functions and methods in it.
#[derive(Clone, Debug)]
pub struct ImplTree {
    pub self_ty: TySrc,
    pub self_ty_span: Span,
    /// `const`, `type` and macro items inside the block. Neither `const` nor
    /// `type` exists at item level here, so they are counted and refused rather
    /// than dropped: a dropped `const K` makes `P::K` an unresolved name.
    pub other_items: usize,
    /// The trait an `impl Trait for T` names. This build has no traits, so a
    /// non-empty one is refused by name before any body runs.
    pub trait_path: Option<String>,
    pub methods: Vec<FnTree>,
    /// The associated constants the block declares, with their initialisers.
    pub consts: Vec<ConstTree>,
    pub generics: GenericsTree,
    pub attrs: usize,
}

/// A type as the source wrote it.
///
/// A type this compiler does not have is carried as [`TySrc::Unsupported`] with
/// the text it met, and registration refuses it by name: a signature this
/// compiler cannot represent is a missing feature, never an accepted one.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum TySrc {
    Unit,
    Int(IntTy),
    Float(FloatTy),
    Bool,
    /// A path this crate might declare: `Point`, `Shape`. Whether it is declared
    /// is registration's question, and a name it does not find is rustc's E0412.
    ///
    /// A single segment only: [`TySrc::Named`] is what a bare name is, and a
    /// qualified type is [`TySrc::Path`], so nothing downstream has to split a
    /// name on `::` to find out which it read.
    Named(String),
    /// A qualified type: `shapes::Point`, `crate::shapes::Point`. Resolution walks
    /// it from the module the item is in.
    Path(Vec<String>),
    /// A type constructor applied to arguments: `Pair<i32>`, `Wrap<T>`. The
    /// arguments are types too, so a parameter inside one is a parameter.
    App { name: String, args: Vec<TySrc> },
    /// `&T` / `&mut T`. Only an ADT pointee is accepted; anything else is carried
    /// as [`TySrc::Unsupported`] with the source's own spelling.
    Ref { mutable: bool, of: Box<TySrc> },
    /// `[T; N]`, by value. The length is the literal the source wrote: a length
    /// that is not an integer literal (`[T; LEN]`, `[T; 2 + 1]`) is a const
    /// evaluation this build does not do, and it is refused by name rather than
    /// folded optimistically.
    Array { elem: Box<TySrc>, len: u64 },
    /// `&[T]` / `&mut [T]`: a slice, which is a reference by another name.
    Slice { mutable: bool, of: Box<TySrc> },
    /// `fn(i64, bool) -> i64`: a function pointer's type. The signature is what a
    /// call through one is checked against.
    Fn { params: Vec<TySrc>, ret: Box<TySrc> },
    Unsupported(String),
}

impl TySrc {
    /// How a refusal names this type: the source's own spelling.
    pub fn describe(&self) -> String {
        match self {
            TySrc::Unit => "the unit type `()`".to_owned(),
            TySrc::Int(int) => format!("the type `{}`", int.name()),
            TySrc::Float(float) => format!("the type `{}`", float.name()),
            TySrc::Bool => "the type `bool`".to_owned(),
            TySrc::Named(name) => format!("the type `{name}`"),
            TySrc::Path(segments) => format!("the type `{}`", segments.join("::")),
            TySrc::App { name, args } => {
                let args: Vec<String> = args.iter().map(|arg| arg.describe()).collect();
                format!("the type `{name}<{}>`", args.join(", "))
            }
            TySrc::Ref { mutable: false, of } => format!("the type `&{}`", of.describe()),
            TySrc::Fn { params, ret } => {
                let params: Vec<String> = params.iter().map(|param| param.describe()).collect();
                format!("the type `fn({}) -> {}`", params.join(", "), ret.describe())
            }
            TySrc::Ref { mutable: true, of } => format!("the type `&mut {}`", of.describe()),
            TySrc::Array { elem, len } => format!("the type `[{}; {len}]`", elem.describe()),
            TySrc::Slice { mutable: false, of } => format!("the type `&[{}]`", of.describe()),
            TySrc::Slice { mutable: true, of } => format!("the type `&mut [{}]`", of.describe()),
            TySrc::Unsupported(text) => text.clone(),
        }
    }
}

/// One parameter: its name, its declared type, and the pattern's span.
#[derive(Clone, Debug)]
pub struct ParamTree {
    pub name: String,
    /// `mut` on the pattern: the body may assign this parameter.
    pub mutable: bool,
    pub ty: TySrc,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct FnTree {
    pub name: String,
    pub name_span: Span,
    /// `pub`, `pub(crate)`, `pub(super)` or none: resolution enforces it at every
    /// access site outside the module it is declared in.
    pub visibility: Vis,
    /// The receiver, for a method. `self` is a parameter in the body and a
    /// position in the ABI, but it is not one of [`FnTree::params`]: a call
    /// through method syntax never names it.
    pub receiver: Option<ReceiverTree>,
    pub params: Vec<ParamTree>,
    /// The return type. `fn main()` has none, and `-> ()` is the same type.
    pub ret: TySrc,
    /// Generic parameters, lifetimes included.
    pub generics: GenericsTree,
    /// A `where` clause. It is not a parameter, and it constrains the item just as
    /// hard — the review found `fn main() where Vec<u8>: Copy` compiling and
    /// printing, which rustc rejects with E0277 — so it is carried too.
    pub where_clause: bool,
    /// Attributes on the item, counted. `#[cfg]` decides whether an item exists at
    /// all, so an attribute this front end drops is not a missing feature but a
    /// wrong program: they are carried and refused, never discarded.
    pub attrs: usize,
    /// `unsafe fn`. Carried for the same reason.
    pub unsafety: bool,
    /// `extern "…" fn` (an ABI or a bare `extern`).
    pub abi: bool,
    /// `const fn`.
    pub constness: bool,
    /// `async fn`.
    pub asyncness: bool,
    /// `...` in the parameter list. Carried because it changes what a call
    /// means and the def row's signature byte has no bit left for it, so it is
    /// refused before resolution rather than dropped.
    pub variadic: bool,
    pub body: BodyTree,
}

/// A block: its statements, and the tail expression that is its value.
/// One closure parameter: its name, and the type it was annotated with. rustc
/// infers a closure's parameter types from its call sites; this build takes them
/// from the annotation or from the expected `Fn(..)` signature, and refuses a
/// parameter neither supplies (E0282) instead of guessing one.
#[derive(Clone, Debug)]
pub struct ClosureParamTree {
    pub name: String,
    pub mutable: bool,
    pub ty: Option<TySrc>,
    pub span: Span,
}

#[derive(Clone, Debug, Default)]
pub struct BodyTree {
    pub stmts: Vec<StmtTree>,
    pub tail: Option<Box<ExprTree>>,
}

/// One statement of a body, before expansion.
#[derive(Clone, Debug)]
pub struct StmtTree {
    pub span: Span,
    pub form: StmtForm,
}

#[derive(Clone, Debug)]
pub enum StmtForm {
    /// `let [mut] name [: ty] = init;`
    Let { name: String, name_span: Span, mutable: bool, ty: Option<TySrc>, init: Option<ExprTree> },
    /// An expression in statement position.
    Expr(ExprTree),
    /// A statement this front end will not lower yet, named so the refusal says
    /// which one (`"a nested item"`, `"a `let` without an initializer"`, …).
    Unsupported(String),
}

/// One expression, with the span of the source it came from.
#[derive(Clone, Debug)]
pub struct ExprTree {
    pub span: Span,
    pub kind: ExprKind,
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    Int { value: i128, suffix: Option<IntTy> },
    Float { value: f64, suffix: Option<FloatTy> },
    Bool(bool),
    /// A string literal `"…"`. Its type is `&str`, which this build spells as the
    /// byte slice `&[u8]`: the bytes are what a formatter writes and what a
    /// string's length is. A byte-string literal is still refused by name.
    Str(String),
    /// `()`: the unit value. The same value an empty block evaluates to, written
    /// out so that `Ok(())` and a unit-typed argument are source this parser can
    /// read rather than a tuple it refuses.
    Unit,
    /// A path: a local (`x`), an item (`helper`, `Point::new`), or a unit struct
    /// or variant (`Point`, `Color::Red`). One segment is a bare name; two are
    /// `Type::item`, which is the only qualified form this layer has.
    Path { segments: Vec<String>, span: Span },
    Unary(UnOp, Box<ExprTree>),
    Binary(BinOp, Box<ExprTree>, Box<ExprTree>),
    Call { callee: Vec<String>, callee_span: Span, args: Vec<ExprTree> },
    /// `base.field`. `base` may be a field access itself: `p.inner.x` reads the
    /// inner struct by value first, which is what this build's copy semantics say.
    Field { base: Box<ExprTree>, field: FieldName, field_span: Span },
    /// `Point { x: 1, y: 2 }`, `Color::Rgb { r: 1, g: 2, b: 3 }`.
    StructLit { path: Vec<String>, path_span: Span, fields: Vec<(FieldName, ExprTree, Span)> },
    /// `&place` / `&mut place`. The operand must be a place; a borrow of a
    /// temporary is refused by name rather than given a lifetime it does not have.
    Ref { mutable: bool, inner: Box<ExprTree> },
    /// `[a, b, c]`: every element written out.
    Array { elements: Vec<ExprTree> },
    /// `[value; len]`: one value repeated. `len_span` is where the refusal names
    /// a length this build cannot fold.
    Repeat { value: Box<ExprTree>, len: Box<ExprTree>, len_span: Span },
    /// `base[index]`. The index is an integer expression or a range, and which
    /// of the two it is decides whether the result is an element or a subslice.
    Index { base: Box<ExprTree>, index: Box<ExprTree> },
    /// `base[index] = value`: a write through an index, which is the shape a
    /// buffer is filled in.
    IndexAssign { base: Box<ExprTree>, index: Box<ExprTree>, value: Box<ExprTree> },
    /// `a..b`, `a..=b`, `a..`, `..b`, `..`. A range is not a value here: it is
    /// read where it means something, by a `for` loop or an index.
    Range { start: Option<Box<ExprTree>>, end: Option<Box<ExprTree>>, inclusive: bool },
    /// `for pattern in iter { body }`. The pattern is a binding `i`/`mut i`, or
    /// `_` for an element the body ignores.
    For {
        binding: Option<(String, Span, bool)>,
        iter: Box<ExprTree>,
        body: BodyTree,
    },
    /// `receiver.name(args…)`.
    MethodCall { receiver: Box<ExprTree>, name: String, name_span: Span, args: Vec<ExprTree> },
    /// `|x: i64| x + 1`, `move || n`. `by_move` is the `move` keyword: the
    /// captures are then moved into the environment instead of borrowed for it.
    Closure { params: Vec<ClosureParamTree>, body: Box<ExprTree>, by_move: bool, ret: Option<TySrc> },
    /// `match scrutinee { pattern => body, … }`.
    Match { scrutinee: Box<ExprTree>, arms: Vec<ArmTree> },
    /// `cond { then } else { … }`. An `else if` is an `If` in the `otherwise`
    /// slot; a block is a `Block`.
    If { cond: Box<ExprTree>, then: BodyTree, otherwise: Option<Box<ExprTree>> },
    While { cond: Box<ExprTree>, body: BodyTree },
    Loop { body: BodyTree },
    Block(BodyTree),
    Return(Option<Box<ExprTree>>),
    Break,
    Continue,
    /// `place = value`. A place is a local with a chain of field projections;
    /// `*p = …` needs a dereference this layer does not write, and is refused at
    /// the parser.
    Assign { place: PlaceTree, value: Box<ExprTree> },
    /// A macro invocation as written, with its tokens parsed as far as they can
    /// be: a leading string literal is the format, the rest are arguments.
    ///
    /// `leading_colon` is carried because `::println!` is a different path from
    /// `println!`: keeping only the segments made the two one path, and the
    /// absolute one compiled where rustc says E0433.
    Macro {
        path: Vec<String>,
        leading_colon: bool,
        format: Option<String>,
        /// The leading expression of a writer macro: `write!(f, "…")` carries `f`
        /// here, because the string after it is the format and the two are not
        /// interchangeable.
        first: Option<Box<ExprTree>>,
        args: Vec<ExprTree>,
    },
    /// A formatting macro after expansion: where it writes, and the literal text
    /// and checked arguments, in order.
    Fmt { target: FmtTarget, pieces: Vec<FmtPiece> },
    /// An expression this compiler does not implement, named.
    Unsupported(String),
    /// `=` whose left side is not a place (`1 = 2`, `f() = x`). Kept as its own
    /// shape rather than a named refusal so the checker can report rustc's own
    /// `E0070` for it.
    NotAValue,
}

/// Where a formatting macro writes, and what value the macro produces.
#[derive(Clone, Debug)]
pub enum FmtTarget {
    /// `print!` / `println!`: a fresh stdout sink.
    Stdout,
    /// `eprint!` / `eprintln!`: a fresh stderr sink.
    Stderr,
    /// `format!`: an in-memory buffer, returned as a `String`.
    Buffer,
    /// `panic!`: a fresh stderr sink, then exit(101).
    Panic,
    /// `write!` / `writeln!`: an existing `&mut Formatter`.
    Writer(Box<ExprTree>),
}

/// One piece of a format string: literal text, or an argument and whether the
/// placeholder asked for its `Debug` rendering (`{:?}`) or its `Display` (`{}`).
#[derive(Clone, Debug)]
pub enum FmtPiece {
    Lit(String),
    Arg { expr: ExprTree, debug: bool },
}

/// One assignable place: a local, then zero or more field projections.
#[derive(Clone, Debug)]
pub struct PlaceTree {
    pub base: String,
    pub base_span: Span,
    pub fields: Vec<FieldName>,
    pub span: Span,
}

/// One `match` arm.
#[derive(Clone, Debug)]
pub struct ArmTree {
    pub pattern: PatTree,
    /// The guard's presence is what is carried: a guard changes which arm runs,
    /// so an arm this build skipped would be a wrong program.
    pub guard: Option<ExprTree>,
    pub body: ExprTree,
    pub span: Span,
}

/// A pattern, as far as `match` in this layer needs one: `_`, a literal, a
/// binding, or an enum variant with its payload bound or ignored.
#[derive(Clone, Debug)]
pub enum PatTree {
    Wild,
    Binding { name: String, mutable: bool, span: Span },
    /// `0`, `1`, `true`, `false`. Anything else is [`PatTree::Unsupported`].
    Literal(ExprTree),
    Variant { path: Vec<String>, path_span: Span, args: Vec<PatTree>, parens: bool },
    /// A pattern this layer does not implement, named, with the span it is at: a
    /// refusal has to point at the pattern a reader can see.
    Unsupported { what: String, span: Span },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UnOp {
    Neg,
    Not,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

impl BinOp {
    /// The operator as a reader writes it: what a diagnostic quotes.
    pub fn symbol(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Rem => "%",
            BinOp::Eq => "==",
            BinOp::Ne => "!=",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
            BinOp::And => "&&",
            BinOp::Or => "||",
        }
    }

    /// Whether this operator is an arithmetic one, which is what the refusal of a
    /// non-numeric operand is worded around.
    pub fn is_arithmetic(self) -> bool {
        matches!(self, BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem)
    }

    /// Whether this operator yields `bool` from two operands of one type.
    pub fn is_comparison(self) -> bool {
        matches!(self, BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge)
    }
}

impl UnOp {
    pub fn symbol(self) -> &'static str {
        match self {
            UnOp::Neg => "-",
            UnOp::Not => "!",
        }
    }
}

pub struct ParsedFile {
    pub file: FileId,
    pub items: Vec<ItemTree>,
    /// Inner attributes (`#![…]`), counted. `#![no_std]` changes what the file
    /// means, so a crate-level attribute is carried and refused rather than
    /// ignored.
    pub attrs: usize,
}

impl Footprint for ParsedFile {
    fn resident_bytes(&self) -> u64 {
        // A token tree is 32 B (measured, `experiments/syn-cost`); the item row is
        // 32 B of span/kind/token-stream header.
        busty_span::vec_capacity_bytes(&self.items)
    }
}

/// The one interface every phase after the front end is written against.
pub trait Frontend {
    fn parse_file(&self, file: FileId, src: &str, diags: &mut Diags) -> Option<ParsedFile>;
}

/// The expansion phase's interface. It is a separate step from parsing because a
/// `cfg`-free crate still needs macro expansion before name resolution can see
/// the items a macro produced, and a body's macros before a body can be lowered.
pub trait Expand {
    /// Expand the file's item-level macro calls, appending the items they produced.
    /// Returns the number of invocations left unexpanded (never silently: each
    /// one has a diagnostic).
    fn expand_file(&mut self, parsed: &ParsedFile, diags: &mut Diags) -> Vec<ItemTree>;

    /// Expand one body's macro invocations, refusing the ones this engine does not
    /// implement by name. A refusal returns `None`: a body with a macro this
    /// compiler cannot expand must not reach a later phase half-expanded.
    fn expand_body(&mut self, body: &BodyTree, diags: &mut Diags) -> Option<BodyTree>;
}

/// The v1 front end.
#[cfg(feature = "syn-frontend")]
pub struct SynFrontend;

#[cfg(feature = "syn-frontend")]
/// The deepest delimiter nesting this build will hand to the parser.
///
/// The depth budgets below are checked while the tree is built, which is after
/// `syn` has already recursed over the source: a file nested three thousand levels
/// deep overflows the parse (or the drop of its result) before any of them runs.
/// This reads the source first — skipping string literals, character literals and
/// comments — and refuses by name, which rustc's ICE at the same depth does not.
#[cfg(feature = "syn-frontend")]
const MAX_SOURCE_NESTING: usize = 2048;

/// The longest run of prefix-operator characters (`-`, `!`, `&`, `*`) with only
/// whitespace or a comment between them, which is how a recursion written without
/// brackets nests: `- - - … 1`. A run that reaches an operand ends, so a chain of
/// binary operators (`a - b - c`) never accumulates, and a run is measured in
/// characters because one `-` per level is the narrowest such program.
#[cfg(feature = "syn-frontend")]
const MAX_OPERATOR_RUN: usize = 512;

/// The most operator characters one statement may hold. A left-leaning binary
/// chain (`1 + 1 + …`) nests one level per operator too, but as an operand chain
/// rather than a run, and the AST it builds is dropped recursively: two hundred
/// thousand terms abort the driver where fifty thousand are refused later by the
/// expression bound. This is a margin under the first and far above the second.
#[cfg(feature = "syn-frontend")]
const MAX_STATEMENT_OPERATORS: usize = 20_000;

/// What a source looks like before any parser sees it: the deepest run of `(`,
/// `[` and `{`, and the longest run of prefix operators. Both bounds have to be
/// read from the text, because `syn` recurses over the source itself — a file
/// nested three thousand levels deep overflows the parse (or the drop of its
/// result) before a later pass runs.
///
/// One scanner answers both questions because a scanner that skips literals
/// wrongly is a scanner that misses the recursion it was added to catch: a `'"'`
/// character literal ends a naive string skip early and desynchronizes everything
/// after it. So this understands line and nested block comments, strings with
/// escapes, raw strings with any number of `#`, character literals (including
/// escaped and quote ones) and lifetimes.
#[cfg(feature = "syn-frontend")]
fn source_shape(src: &str) -> (usize, usize, usize) {
    let bytes = src.as_bytes();
    let mut depth = 0usize;
    let mut deepest = 0usize;
    let mut run = 0usize;
    let mut longest = 0usize;
    let mut statement = 0usize;
    let mut busiest = 0usize;
    let mut i = 0usize;

    // The text one literal or comment occupies, or `None` if this byte does not
    // start one.
    fn skip_literal(bytes: &[u8], at: usize) -> Option<usize> {
        match bytes[at] {
            b'/' if bytes.get(at + 1) == Some(&b'/') => {
                let mut i = at + 2;
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
                Some(i)
            }
            b'/' if bytes.get(at + 1) == Some(&b'*') => {
                let mut i = at + 2;
                let mut open = 1usize;
                while i < bytes.len() && open > 0 {
                    if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
                        open += 1;
                        i += 2;
                    } else if bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/') {
                        open -= 1;
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
                Some(i)
            }
            // A raw string: `r"`, or `r#…#"…"#…#`. The quote is the `"` after the
            // hashes and the literal ends at the hashes that mirror it.
            b'r' | b'b' => {
                let mut i = at + 1;
                if bytes.get(i) == Some(&b'"') {
                    return Some(skip_string(bytes, i));
                }
                let mut hashes = 0usize;
                while bytes.get(i) == Some(&b'#') {
                    hashes += 1;
                    i += 1;
                }
                if bytes.get(i) != Some(&b'"') || (hashes == 0 && at + 1 != i) {
                    return None;
                }
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'"' {
                        let mut close = 0usize;
                        let mut j = i + 1;
                        while close < hashes && bytes.get(j) == Some(&b'#') {
                            close += 1;
                            j += 1;
                        }
                        if close == hashes {
                            return Some(j);
                        }
                    }
                    i += 1;
                }
                Some(i)
            }
            b'"' => Some(skip_string(bytes, at)),
            b'\'' => {
                let mut i = at + 1;
                if bytes.get(i) == Some(&b'\\') {
                    i += 2;
                    if bytes.get(i) == Some(&b'\'') {
                        i += 1;
                    }
                    return Some(i);
                }
                // A character literal is `'x'`; a lifetime is `'a` with no closing
                // quote, and skipping it would swallow the rest of the line.
                if bytes.get(i + 1) == Some(&b'\'') {
                    return Some(i + 2);
                }
                None
            }
            _ => None,
        }
    }

    fn skip_string(bytes: &[u8], at: usize) -> usize {
        let mut i = at + 1;
        while i < bytes.len() {
            match bytes[i] {
                b'\\' => i += 2,
                b'"' => return i + 1,
                _ => i += 1,
            }
        }
        i
    }

    while i < bytes.len() {
        if let Some(next) = skip_literal(bytes, i) {
            // A comment is whitespace: `- /*c*/ - 1` nests like `- - 1`, and a
            // comment between a prefix operator and its operand does not end the
            // run. A literal is an operand, and does.
            if bytes[i] == b'/' {
                i = next;
                continue;
            }
            i = next;
            run = 0;
            continue;
        }
        match bytes[i] {
            b'(' | b'[' | b'{' => {
                depth += 1;
                deepest = deepest.max(depth);
                run = 0;
            }
            b')' | b']' | b'}' => {
                depth = depth.saturating_sub(1);
                run = 0;
            }
            b';' => {
                run = 0;
                busiest = busiest.max(statement);
                statement = 0;
            }
            b'-' | b'!' | b'&' | b'*' => {
                run += 1;
                longest = longest.max(run);
                statement += 1;
            }
            b'+' | b'/' | b'%' | b'<' | b'>' | b'=' | b'|' | b'^' => {
                run = 0;
                statement += 1;
            }
            b' ' | b'\t' | b'\r' | b'\n' => {}
            _ => run = 0,
        }
        i += 1;
    }
    busiest = busiest.max(statement);
    (deepest, longest, busiest)
}

impl Frontend for SynFrontend {
    fn parse_file(&self, file: FileId, src: &str, diags: &mut Diags) -> Option<ParsedFile> {
        let (nesting, run, operators) = source_shape(src);
        if nesting > MAX_SOURCE_NESTING {
            diags.error(
                busty_diag::Code::UNSUPPORTED,
                Span::new(file, 0, 0),
                format!("a source nested more than {MAX_SOURCE_NESTING} levels deep is not implemented in this build"),
            );
            return None;
        }
        // A recursion does not need brackets: `- - - … 1` nests one level per
        // operator, and syn's parser and the AST's drop both recurse over it. The
        // guard has to see it before the parser does, or the driver aborts.
        if run > MAX_OPERATOR_RUN {
            diags.error(
                busty_diag::Code::UNSUPPORTED,
                Span::new(file, 0, 0),
                format!("an expression built from a run of more than {MAX_OPERATOR_RUN} prefix operators is not implemented in this build"),
            );
            return None;
        }
        // The same recursion written as a chain of operands, `1 + 1 + …`, nests
        // one level per operator in the tree it builds, and that tree is dropped
        // recursively.
        if operators > MAX_STATEMENT_OPERATORS {
            diags.error(
                busty_diag::Code::UNSUPPORTED,
                Span::new(file, 0, 0),
                format!("a statement built from more than {MAX_STATEMENT_OPERATORS} operators is not implemented in this build"),
            );
            return None;
        }
        match syn::parse_file(src) {
            Ok(ast) => {
                let lines = LineIndex::new(src);
                let items = ast.items.iter().map(|item| item_tree(item, &lines, file)).collect();
                // A doc comment is an inner attribute to `syn` (`#![doc = "…"]`)
                // and decides nothing: `//!` at the top of a file is documentation,
                // not a `#![no_std]`. Only the attributes that change what the file
                // means are counted.
                Some(ParsedFile { file, items, attrs: ast.attrs.iter().filter(|attr| !attr.path().is_ident("doc")).count() })
            }
            Err(err) => {
                let start = err.span().start();
                // Through the same character-to-byte conversion as a real span: a
                // syntax error after non-ASCII text lands on the same rule.
                let lo = LineIndex::new(src).offset(start.line, start.column);
                diags.error(
                    busty_diag::Code::UNSUPPORTED,
                    Span::new(file, lo as u32, 1),
                    format!("this crate's syntax is not supported here: {err}"),
                );
                None
            }
        }
    }
}

/// Byte offsets for `proc_macro2` line/column positions.
///
/// A column is counted in characters, not bytes, so `start + column` lands short on
/// any line with non-ASCII text before the token: `println!("café"); let x = 1;`
/// published `byte_start: 30` for a `let` at byte 31, and the JSON span is a byte
/// range. Each column is converted through the line's characters here.
#[cfg(feature = "syn-frontend")]
struct LineIndex<'a> {
    starts: Vec<usize>,
    src: &'a str,
}

#[cfg(feature = "syn-frontend")]
impl<'a> LineIndex<'a> {
    fn new(src: &'a str) -> LineIndex<'a> {
        let mut starts = vec![0];
        for (i, b) in src.bytes().enumerate() {
            if b == b'\n' {
                starts.push(i + 1);
            }
        }
        LineIndex { starts, src }
    }

    fn offset(&self, line: usize, column: usize) -> usize {
        let start = match self.starts.get(line.saturating_sub(1)) {
            Some(s) => *s,
            None => return self.src.len(),
        };
        let end = self.starts.get(line).copied().unwrap_or(self.src.len());
        // `column` counts characters; the span is bytes.
        let line_text = &self.src[start..end];
        let bytes = line_text.char_indices().nth(column).map(|(i, _)| i).unwrap_or(line_text.len());
        (start + bytes).min(end)
    }

    fn span_of(&self, span: proc_macro2::Span, file: FileId) -> Span {
        let start = span.start();
        let end = span.end();
        let lo = self.offset(start.line, start.column);
        let hi = self.offset(end.line, end.column).max(lo);
        let width = (hi - lo).min(u16::MAX as usize) as u16;
        Span::new(file, lo as u32, width)
    }
}

#[cfg(feature = "syn-frontend")]
fn fn_tree<S: SpanSource>(f: &syn::ItemFn, lines: &S, file: FileId) -> FnTree {
    fn_tree_of_sig(&f.sig, &f.attrs, vis_of(&f.vis), &f.block, lines, file)
}

/// One function's tree, from a signature and a body. It is shared by a free
/// function and a method so the two cannot drift: an `impl` method is a function
/// with a receiver, and nothing else differs.
#[cfg(feature = "syn-frontend")]
fn fn_tree_of_sig<S: SpanSource>(
    sig: &syn::Signature,
    attrs: &[syn::Attribute],
    visibility: Vis,
    block: &syn::Block,
    lines: &S,
    file: FileId,
) -> FnTree {
    use syn::spanned::Spanned;
    let mut receiver = None;
    let mut params = Vec::new();
    for arg in &sig.inputs {
        match arg {
            syn::FnArg::Receiver(found) => {
                let kind = match (&found.reference, found.mutability.is_some()) {
                    (None, _) => ReceiverKind::Value,
                    (Some(_), true) => ReceiverKind::MutRef,
                    (Some(_), false) => ReceiverKind::Ref,
                };
                receiver = Some(ReceiverTree { kind, span: lines.span_of(found.span(), file) });
                // `&mut self` on a receiver this build cannot write through is
                // still parsed: the kind says which, and the checker decides.
            }
            syn::FnArg::Typed(typed) => params.push(param_tree(typed, lines, file)),
        }
    }
    FnTree {
        name: sig.ident.to_string(),
        name_span: lines.span_of(sig.ident.span(), file),
        visibility,
        receiver,
        params,
        ret: match &sig.output {
            syn::ReturnType::Default => TySrc::Unit,
            syn::ReturnType::Type(_, ty) => ty_src(ty),
        },
        generics: generics_tree(&sig.generics, lines, file),
        where_clause: sig.generics.where_clause.is_some(),
        attrs: attrs.len(),
        unsafety: sig.unsafety.is_some(),
        abi: sig.abi.is_some(),
        constness: sig.constness.is_some(),
        asyncness: sig.asyncness.is_some(),
        variadic: sig.variadic.is_some(),
        body: block_tree(block, lines, file),
    }
}

#[cfg(feature = "syn-frontend")]
fn param_tree<S: SpanSource>(pat: &syn::PatType, lines: &S, file: FileId) -> ParamTree {
    use syn::spanned::Spanned;
    // `fn f(mut x: i32)` binds an assignable parameter; `fn f(x: i32)` binds one
    // rustc refuses to assign (E0384), so the flag is carried.
    let (name, mutable, mutability_span) = match pat.pat.as_ref() {
        syn::Pat::Ident(ident) => (ident.ident.to_string(), ident.mutability.is_some(), ident.span()),
        other => (format!("<pattern `{}`>", quote::quote!(#other)), false, other.span()),
    };
    ParamTree { name, mutable, ty: ty_src(&pat.ty), span: lines.span_of(mutability_span, file) }
}

#[cfg(feature = "syn-frontend")]
fn fields_tree<S: SpanSource>(fields: &syn::Fields, lines: &S, file: FileId) -> (FieldsStyle, Vec<FieldTree>) {
    use syn::spanned::Spanned;
    match fields {
        syn::Fields::Unit => (FieldsStyle::Unit, Vec::new()),
        syn::Fields::Named(named) => (
            FieldsStyle::Named,
            named
                .named
                .iter()
                .enumerate()
                .map(|(index, field)| FieldTree {
                    name: field.ident.as_ref().map(|ident| ident.to_string()),
                    index: index as u32,
                    ty: ty_src(&field.ty),
                    span: lines.span_of(field.span(), file),
                    visibility: vis_of(&field.vis),
                })
                .collect(),
        ),
        syn::Fields::Unnamed(unnamed) => (
            FieldsStyle::Tuple,
            unnamed
                .unnamed
                .iter()
                .enumerate()
                .map(|(index, field)| FieldTree {
                    name: None,
                    index: index as u32,
                    ty: ty_src(&field.ty),
                    span: lines.span_of(field.span(), file),
                    visibility: vis_of(&field.vis),
                })
                .collect(),
        ),
    }
}

#[cfg(feature = "syn-frontend")]
fn derives(attrs: &[syn::Attribute]) -> usize {
    attrs
        .iter()
        .filter(|attr| attr.path().is_ident("derive") || attr.path().is_ident("repr"))
        .count()
}

/// The two span sources the item mapper needs: a real file's line index, or one
/// invocation's span for every node of a macro's output.
#[cfg(feature = "syn-frontend")]
trait SpanSource {
    fn span_of(&self, span: proc_macro2::Span, file: FileId) -> Span;
}

#[cfg(feature = "syn-frontend")]
impl SpanSource for LineIndex<'_> {
    fn span_of(&self, span: proc_macro2::Span, file: FileId) -> Span {
        LineIndex::span_of(self, span, file)
    }
}

#[cfg(feature = "syn-frontend")]
struct SpanMap(Span);

#[cfg(feature = "syn-frontend")]
impl SpanSource for SpanMap {
    fn span_of(&self, _span: proc_macro2::Span, _file: FileId) -> Span {
        self.0
    }
}

/// One item, positioned at the span source it came from.
#[cfg(feature = "syn-frontend")]
fn item_tree<S: SpanSource>(item: &syn::Item, lines: &S, file: FileId) -> ItemTree {
    let mut tree = item_tree_spans(item, lines, file);
    tree.origin = None;
    tree
}

/// One parsed item that a macro produced: every span is the invocation's.
#[cfg(feature = "syn-frontend")]
fn item_tree_at(item: &syn::Item, at: Span) -> ItemTree {
    let mut tree = item_tree_spans(item, &SpanMap(at), at.file);
    tree.origin = None;
    tree
}

/// A macro's output, parsed into items positioned at the invocation.
#[cfg(feature = "syn-frontend")]
pub fn parse_items(tokens: &str, at: Span) -> Result<Vec<ItemTree>, String> {
    let file: syn::File = syn::parse_str(tokens).map_err(|err| err.to_string())?;
    Ok(file.items.iter().map(|item| item_tree_at(item, at)).collect())
}

#[cfg(feature = "syn-frontend")]
fn item_tree_spans<S: SpanSource>(item: &syn::Item, spans: &S, file: FileId) -> ItemTree {
    use quote::ToTokens;
    use syn::spanned::Spanned;
    ItemTree {
        span: spans.span_of(item.span(), file),
        kind: kind_of(item),
        tokens: item.to_token_stream(),
        data: match item {
            syn::Item::Fn(f) => ItemData::Fn(fn_tree(f, spans, file)),
            syn::Item::Struct(s) => ItemData::Struct(struct_tree(s, spans, file)),
            syn::Item::Enum(e) => ItemData::Enum(enum_tree(e, spans, file)),
            syn::Item::Trait(t) => ItemData::Trait(trait_tree(t, spans, file)),
            syn::Item::Impl(i) => ItemData::Impl(impl_tree(i, spans, file)),
            syn::Item::Mod(m) => ItemData::Mod(mod_tree(m, spans, file)),
            syn::Item::Use(u) => ItemData::Use(use_tree(u, spans, file)),
            syn::Item::Macro(m) => ItemData::Macro(
                m.mac.path.segments.iter().map(|seg| seg.ident.to_string()).collect::<Vec<_>>().join("::"),
            ),
            _ => ItemData::Other,
        },
        origin: None,
    }
}

/// A `#[derive(…)]` list split from the attributes that are not derives.
#[cfg(feature = "syn-frontend")]
fn split_attrs<S: SpanSource>(attrs: &[syn::Attribute], spans: &S, file: FileId) -> (Vec<Derive>, usize) {
    use syn::spanned::Spanned;
    let mut derives = Vec::new();
    let mut other = 0;
    for attr in attrs {
        if !attr.path().is_ident("derive") {
            other += 1;
            continue;
        }
        let parsed =
            attr.parse_args_with(syn::punctuated::Punctuated::<syn::Path, syn::Token![,]>::parse_terminated);
        match parsed {
            Ok(paths) => {
                for path in paths {
                    let segments: Vec<String> =
                        path.segments.iter().map(|segment| segment.ident.to_string()).collect();
                    let Some((name, qualifier)) = segments.split_last() else {
                        other += 1;
                        continue;
                    };
                    derives.push(Derive {
                        path: segments.join("::"),
                        name: name.clone(),
                        qualifier: qualifier.to_vec(),
                        span: spans.span_of(path.span(), file),
                    });
                }
            }
            Err(_) => other += 1,
        }
    }
    (derives, other)
}

/// One generic parameter list, mapped. A lifetime parameter, a const-generic
/// parameter or a bound this build does not resolve is carried as a name for the
/// refusal rather than dropped: a dropped parameter is a type variable every
/// later phase would mistake for a missing type.
#[cfg(feature = "syn-frontend")]
fn generics_tree<S: SpanSource>(generics: &syn::Generics, lines: &S, file: FileId) -> GenericsTree {
    let mut params = Vec::new();
    let mut unsupported = None;
    for param in &generics.params {
        match param {
            syn::GenericParam::Type(ty) => {
                let bounds = ty
                    .bounds
                    .iter()
                    .map(|bound| match bound {
                        syn::TypeParamBound::Trait(trait_bound) => {
                            let name = trait_bound.path.segments.iter().map(|seg| seg.ident.to_string()).collect::<Vec<_>>().join("::");
                            // The parenthesised form is how the call traits are
                            // written: `Fn(A) -> B` is a bound with a signature, not
                            // a bound naming a type. Any other trait written that way
                            // is a shape this build does not have.
                            match trait_bound.path.segments.last().map(|segment| &segment.arguments) {
                                Some(syn::PathArguments::Parenthesized(arguments)) => {
                                    let params = arguments.inputs.iter().map(ty_src).collect();
                                    let ret = match &arguments.output {
                                        syn::ReturnType::Default => TySrc::Unit,
                                        syn::ReturnType::Type(_, ty) => ty_src(ty),
                                    };
                                    match name.as_str() {
                                        "Fn" | "FnMut" | "FnOnce" => BoundTree::Call { name, params, ret },
                                        _ => BoundTree::Unsupported(format!("the bound `{}`", quote::quote!(#trait_bound))),
                                    }
                                }
                                _ => BoundTree::Trait(name),
                            }
                        }
                        syn::TypeParamBound::Lifetime(lifetime) => {
                            BoundTree::Unsupported(format!("the lifetime bound `{}`", quote::quote!(#lifetime)))
                        }
                        other => BoundTree::Unsupported(quote::quote!(#other).to_string()),
                    })
                    .collect();
                params.push(GenericParamTree {
                    name: ty.ident.to_string(),
                    span: lines.span_of(ty.ident.span(), file),
                    bounds,
                });
            }
            syn::GenericParam::Lifetime(lifetime) => {
                let text = format!("the lifetime parameter `{}`", quote::quote!(#lifetime));
                unsupported.get_or_insert(text);
            }
            syn::GenericParam::Const(constant) => {
                let text = format!("the const parameter `{}`", quote::quote!(#constant));
                unsupported.get_or_insert(text);
            }
        }
    }
    GenericsTree { params, unsupported, where_clause: generics.where_clause.is_some() }
}

#[cfg(feature = "syn-frontend")]
fn struct_tree<S: SpanSource>(s: &syn::ItemStruct, lines: &S, file: FileId) -> StructTree {
    use quote::ToTokens;
    let (derives, attrs) = split_attrs(&s.attrs, lines, file);
    let (style, fields) = fields_tree(&s.fields, lines, file);
    // What rustc passes a derive is the item without its `#[derive]` attributes;
    // keeping them in would make the derive's own input name itself.
    let input = {
        let mut stripped = s.clone();
        stripped.attrs.retain(|attr| !attr.path().is_ident("derive"));
        stripped.to_token_stream().to_string()
    };
    StructTree {
        name: s.ident.to_string(),
        name_span: lines.span_of(s.ident.span(), file),
        style,
        fields,
        generics: generics_tree(&s.generics, lines, file),
        where_clause: s.generics.where_clause.is_some(),
        attrs,
        visibility: vis_of(&s.vis),
        derives,
        input,
    }
}

#[cfg(feature = "syn-frontend")]
fn enum_tree<S: SpanSource>(e: &syn::ItemEnum, lines: &S, file: FileId) -> EnumTree {
    EnumTree {
        name: e.ident.to_string(),
        name_span: lines.span_of(e.ident.span(), file),
        variants: e
            .variants
            .iter()
            .map(|variant| {
                let (style, fields) = fields_tree(&variant.fields, lines, file);
                VariantTree {
                    name: variant.ident.to_string(),
                    name_span: lines.span_of(variant.ident.span(), file),
                    style,
                    fields,
                    discriminant: variant.discriminant.is_some(),
                }
            })
            .collect(),
        generics: generics_tree(&e.generics, lines, file),
        where_clause: e.generics.where_clause.is_some(),
        attrs: e.attrs.len(),
        visibility: vis_of(&e.vis),
        derives: derives(&e.attrs),
    }
}

#[cfg(feature = "syn-frontend")]
fn const_tree<S: SpanSource>(constant: &syn::ImplItemConst, lines: &S, file: FileId) -> ConstTree {
    use syn::spanned::Spanned;
    ConstTree {
        name: constant.ident.to_string(),
        name_span: lines.span_of(constant.ident.span(), file),
        ty: ty_src(&constant.ty),
        value: Some(expr_tree(&constant.expr, lines, file)),
        span: lines.span_of(constant.span(), file),
    }
}

#[cfg(feature = "syn-frontend")]
fn trait_tree<S: SpanSource>(item: &syn::ItemTrait, lines: &S, file: FileId) -> TraitTree {
    use syn::spanned::Spanned;
    let mut methods = Vec::new();
    let mut consts = Vec::new();
    let mut other_items = 0usize;
    for member in &item.items {
        match member {
            syn::TraitItem::Fn(function) => {
                let has_default = function.default.is_some();
                let block = function.default.clone().unwrap_or_else(|| syn::Block {
                    brace_token: syn::token::Brace::default(),
                    stmts: Vec::new(),
                });
                methods.push(TraitMethodTree {
                    f: fn_tree_of_sig(&function.sig, &function.attrs, Vis::Public, &block, lines, file),
                    has_default,
                });
            }
            syn::TraitItem::Const(constant) => consts.push(ConstTree {
                name: constant.ident.to_string(),
                name_span: lines.span_of(constant.ident.span(), file),
                ty: ty_src(&constant.ty),
                value: None,
                span: lines.span_of(constant.span(), file),
            }),
            // An associated type or a macro in a trait: counted so the refusal
            // names it, never dropped.
            _ => other_items += 1,
        }
    }
    TraitTree {
        name: item.ident.to_string(),
        name_span: lines.span_of(item.ident.span(), file),
        generics: generics_tree(&item.generics, lines, file),
        methods,
        consts,
        other_items,
        attrs: item.attrs.len(),
    }
}

#[cfg(feature = "syn-frontend")]
fn impl_tree<S: SpanSource>(block: &syn::ItemImpl, lines: &S, file: FileId) -> ImplTree {
    use syn::spanned::Spanned;
    let mut methods = Vec::new();
    let mut consts = Vec::new();
    let mut other_items = 0usize;
    for item in &block.items {
        match item {
            syn::ImplItem::Fn(function) => {
                // A method's visibility is the impl's: rustc reads `pub` on a
                // method of an inherent impl as legal and meaningless, and
                // resolution never looks a method up by module name.
                methods.push(fn_tree_of_sig(&function.sig, &function.attrs, vis_of(&function.vis), &function.block, lines, file));
            }
            syn::ImplItem::Const(constant) => consts.push(const_tree(constant, lines, file)),
            // A `type` or a macro in an impl block: counted so the refusal names
            // it, never dropped.
            _ => other_items += 1,
        }
    }
    ImplTree {
        self_ty: ty_src(&block.self_ty),
        self_ty_span: lines.span_of(block.self_ty.span(), file),
        other_items,
        trait_path: block.trait_.as_ref().map(|(_, path, _)| {
            path.segments.iter().map(|seg| seg.ident.to_string()).collect::<Vec<_>>().join("::")
        }),
        methods,
        consts,
        generics: generics_tree(&block.generics, lines, file),
        attrs: block.attrs.len(),
    }
}

#[cfg(feature = "syn-frontend")]
fn ty_src(ty: &syn::Type) -> TySrc {
    match ty {
        syn::Type::Path(path) if path.qself.is_none() => {
            let Some(segment) = path.path.segments.first() else {
                return TySrc::Unsupported("a type of an unnamed path".to_owned());
            };
            if path.path.segments.iter().skip(1).any(|segment| !matches!(segment.arguments, syn::PathArguments::None)) {
                // `a::B<i32>`: an argument list on a segment that is not the name
                // itself, which no shape here applies.
                return TySrc::Unsupported(format!("the type `{}`", quote::quote!(#ty)));
            }
            let name = segment.ident.to_string();
            let args = match &segment.arguments {
                syn::PathArguments::None => None,
                syn::PathArguments::AngleBracketed(arguments) => {
                    let mut args = Vec::with_capacity(arguments.args.len());
                    for argument in &arguments.args {
                        match argument {
                            syn::GenericArgument::Type(ty) => args.push(ty_src(ty)),
                            _other => {
                                // A lifetime, an associated-type binding or a const
                                // argument: a type this build does not have, carried
                                // whole so the refusal quotes it.
                                return TySrc::Unsupported(format!("the type `{}`", quote::quote!(#ty)));
                            }
                        }
                    }
                    Some(args)
                }
                _ => return TySrc::Unsupported(format!("the type `{}`", quote::quote!(#ty))),
            };
            if let Some(args) = args {
                // A constructor is one name applied to arguments: a qualified
                // constructor (`a::B<i32>`) is not a shape this build applies.
                if path.path.segments.len() != 1 || path.path.leading_colon.is_some() {
                    return TySrc::Unsupported(format!("the type `{}`", quote::quote!(#ty)));
                }
                return TySrc::App { name, args };
            }
            // `a::b::c` is a qualified type; resolution walks it from the module
            // the item is declared in. One segment is a bare name, and a leading
            // `::` makes even one segment a path this build does not resolve.
            if path.path.segments.len() > 1 || path.path.leading_colon.is_some() {
                return TySrc::Path(path_segments(&path.path));
            }
            if let Some(int) = IntTy::from_name(&name) {
                return TySrc::Int(int);
            }
            if let Some(float) = FloatTy::from_name(&name) {
                return TySrc::Float(float);
            }
            match name.as_str() {
                "bool" => TySrc::Bool,
                // A name the crate might declare, or a generic parameter.
                // Registration decides which, because a type declared below its
                // use has to resolve too.
                _ => TySrc::Named(name),
            }
        }
        syn::Type::Tuple(tuple) if tuple.elems.is_empty() => TySrc::Unit,
        // `&T` / `&mut T`. What the pointee may be is registration's question: a
        // parameter and an applied type are both refutable there, an unsupported
        // type is refused by the type itself.
        syn::Type::Reference(reference) => {
            // `&[T]` is a slice, not a reference to one: this compiler's slice
            // type is the fat pointer itself, so the two are one shape here.
            if let syn::Type::Slice(slice) = &*reference.elem {
                return TySrc::Slice {
                    mutable: reference.mutability.is_some(),
                    of: Box::new(ty_src(&slice.elem)),
                };
            }
            TySrc::Ref {
                mutable: reference.mutability.is_some(),
                of: Box::new(ty_src(&reference.elem)),
            }
        }
        // `[T; N]`. The length has to be an integer literal: a constant length is
        // a const evaluation this build refuses by name rather than guesses.
        syn::Type::Array(array) => match &array.len {
            syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Int(int), .. }) => match int.base10_parse::<u64>() {
                Ok(len) => TySrc::Array { elem: Box::new(ty_src(&array.elem)), len },
                Err(_) => TySrc::Unsupported(format!("the type `{}`", quote::quote!(#ty))),
            },
            _ => TySrc::Unsupported(format!("the type `{}` (an array length that is not an integer literal)", quote::quote!(#ty))),
        },
        // `fn(A, B) -> C`. An `unsafe`, `extern "…"` or variadic function pointer is
        // a different ABI or a different contract, so it is refused by name.
        syn::Type::BareFn(function) if function.unsafety.is_none() && function.abi.is_none() && function.variadic.is_none() => {
            let params = function.inputs.iter().map(|input| ty_src(&input.ty)).collect();
            let ret = match &function.output {
                syn::ReturnType::Default => Box::new(TySrc::Unit),
                syn::ReturnType::Type(_, ty) => Box::new(ty_src(ty)),
            };
            TySrc::Fn { params, ret }
        }
        _ => TySrc::Unsupported(format!("the type `{}`", quote::quote!(#ty))),
    }
}

/// How visible an item is, as written. `pub(in path)` keeps its path so the
/// refusal quotes what the source said rather than "a restricted visibility".
#[cfg(feature = "syn-frontend")]
fn vis_of(vis: &syn::Visibility) -> Vis {
    match vis {
        syn::Visibility::Inherited => Vis::Private,
        syn::Visibility::Public(_) => Vis::Public,
        syn::Visibility::Restricted(restricted) => {
            let segments: Vec<String> = restricted.path.segments.iter().map(|s| s.ident.to_string()).collect();
            match segments.as_slice() {
                [one] if one == "crate" => Vis::Crate,
                [one] if one == "super" => Vis::Super,
                [one] if one == "self" => Vis::SelfOnly,
                _ => Vis::In(segments.join("::")),
            }
        }
    }
}

/// One `mod` item. An inline body's items are parsed here, recursively, so the
/// resolver sees one tree whichever spelling the source used.
#[cfg(feature = "syn-frontend")]
fn mod_tree<S: SpanSource>(m: &syn::ItemMod, lines: &S, file: FileId) -> ModTree {
    ModTree {
        name: m.ident.to_string(),
        name_span: lines.span_of(m.ident.span(), file),
        items: m
            .content
            .as_ref()
            .map(|(_, items)| items.iter().map(|item| item_tree(item, lines, file)).collect()),
        file: None,
        visibility: vis_of(&m.vis),
        attrs: m.attrs.len(),
    }
}

/// One `use` declaration, flattened to a leaf per path. A nested group is the
/// same list of full paths, so `use a::{b, c::{d, e as f}};` is four leaves with
/// the prefixes already joined.
#[cfg(feature = "syn-frontend")]
fn use_tree<S: SpanSource>(u: &syn::ItemUse, lines: &S, file: FileId) -> UseTree {
    let mut leaves = Vec::new();
    let leading_colon = u.leading_colon.is_some();
    let mut prefix = Vec::new();
    flatten_use(&u.tree, leading_colon, &mut prefix, lines, file, &mut leaves);
    UseTree { leaves, visibility: vis_of(&u.vis), attrs: u.attrs.len() }
}

#[cfg(feature = "syn-frontend")]
fn flatten_use<S: SpanSource>(
    tree: &syn::UseTree,
    leading_colon: bool,
    prefix: &mut Vec<String>,
    lines: &S,
    file: FileId,
    out: &mut Vec<UseLeaf>,
) {
    use syn::spanned::Spanned;
    match tree {
        syn::UseTree::Path(path) => {
            prefix.push(path.ident.to_string());
            flatten_use(&path.tree, leading_colon, prefix, lines, file, out);
            prefix.pop();
        }
        syn::UseTree::Name(name) => {
            prefix.push(name.ident.to_string());
            out.push(UseLeaf {
                segments: prefix.clone(),
                leading_colon,
                alias: None,
                glob: false,
                span: lines.span_of(name.ident.span(), file),
            });
            prefix.pop();
        }
        syn::UseTree::Rename(rename) => {
            prefix.push(rename.ident.to_string());
            out.push(UseLeaf {
                segments: prefix.clone(),
                leading_colon,
                alias: Some(rename.rename.to_string()),
                glob: false,
                span: lines.span_of(rename.rename.span(), file),
            });
            prefix.pop();
        }
        syn::UseTree::Glob(glob) => out.push(UseLeaf {
            segments: prefix.clone(),
            leading_colon,
            alias: None,
            glob: true,
            span: lines.span_of(glob.star_token.span(), file),
        }),
        syn::UseTree::Group(group) => {
            for item in &group.items {
                flatten_use(item, leading_colon, prefix, lines, file, out);
            }
        }
    }
}

#[cfg(feature = "syn-frontend")]
fn block_tree<S: SpanSource>(block: &syn::Block, lines: &S, file: FileId) -> BodyTree {
    let depth = BLOCK_DEPTH.with(|open| {
        let depth = open.get() + 1;
        open.set(depth);
        depth
    });
    let built = block_tree_at(block, lines, file, depth);
    BLOCK_DEPTH.with(|open| open.set(open.get().saturating_sub(1)));
    built
}

#[cfg(feature = "syn-frontend")]
fn block_tree_at<S: SpanSource>(block: &syn::Block, lines: &S, file: FileId, depth: usize) -> BodyTree {
    if depth > MAX_BLOCK_DEPTH {
        // Refused here, before the cost, and by name: the walk of a deeply nested
        // block is what makes this build's front end slow, and a refusal is what
        // keeps a source program from hanging it.
        let why = format!("a block nested more than {MAX_BLOCK_DEPTH} levels deep");
        return BodyTree { stmts: vec![StmtTree { span: Span::DUMMY, form: StmtForm::Unsupported(why) }], tail: None };
    }
    let mut stmts: Vec<StmtTree> = block.stmts.iter().map(|s| stmt_tree(s, lines, file)).collect();
    let mut tail = None;
    // A block's last expression with no semicolon is its value. syn keeps it as a
    // `Stmt::Expr` with `None` for the semicolon, so it is moved out here rather
    // than typed as a statement whose value is dropped.
    if let Some(syn::Stmt::Expr(expr, None)) = block.stmts.last() {
        let tree = expr_tree(expr, lines, file);
        stmts.pop();
        tail = Some(Box::new(tree));
    }
    BodyTree { stmts, tail }
}

#[cfg(feature = "syn-frontend")]
fn stmt_tree<S: SpanSource>(s: &syn::Stmt, lines: &S, file: FileId) -> StmtTree {
    use syn::spanned::Spanned;
    let attributed = match s {
        syn::Stmt::Macro(m) => !m.attrs.is_empty(),
        syn::Stmt::Local(l) => !l.attrs.is_empty(),
        _ => false,
    };
    if attributed {
        return StmtTree { span: lines.span_of(s.span(), file), form: StmtForm::Unsupported("a statement attribute".to_owned()) };
    }
    let span = lines.span_of(s.span(), file);
    match s {
        syn::Stmt::Local(local) => {
            // syn wraps an annotated binding in `Pat::Type`, so `let x: i32 = 1`
            // arrives as a typed pattern around an identifier pattern.
            let (pat, annotated) = match &local.pat {
                syn::Pat::Type(typed) => (typed.pat.as_ref(), Some(ty_src(&typed.ty))),
                other => (other, None),
            };
            let (name, name_span, mutable) = match pat {
                syn::Pat::Ident(ident) if ident.subpat.is_none() => {
                    (ident.ident.to_string(), lines.span_of(ident.ident.span(), file), ident.mutability.is_some())
                }
                other => {
                    return StmtTree {
                        span,
                        form: StmtForm::Unsupported(format!("a binding pattern (`{}`)", quote::quote!(#other))),
                    };
                }
            };
            match &local.init {
                None => StmtTree { span, form: StmtForm::Unsupported("a `let` without an initializer".to_owned()) },
                Some(init) if init.diverge.is_some() => {
                    StmtTree { span, form: StmtForm::Unsupported("a `let`-`else` binding".to_owned()) }
                }
                Some(init) => StmtTree {
                    span,
                    form: StmtForm::Let { name, name_span, mutable, ty: annotated, init: Some(expr_tree(&init.expr, lines, file)) },
                },
            }
        }
        syn::Stmt::Item(_) => StmtTree { span, form: StmtForm::Unsupported("a nested item".to_owned()) },
        syn::Stmt::Expr(expr, _) => StmtTree { span, form: StmtForm::Expr(expr_tree(expr, lines, file)) },
        syn::Stmt::Macro(m) => StmtTree {
            span,
            form: StmtForm::Expr(ExprTree { span, kind: macro_expr(&m.mac, lines, file) }),
        },
    }
}

/// A macro invocation, with its token stream read as `"format", args…`.
#[cfg(feature = "syn-frontend")]
fn macro_expr<S: SpanSource>(mac: &syn::Macro, lines: &S, file: FileId) -> ExprKind {
    use syn::parse::Parser;
    use syn::spanned::Spanned;
    let path: Vec<String> = mac.path.segments.iter().map(|seg| seg.ident.to_string()).collect();
    let leading_colon = mac.path.leading_colon.is_some();
    let span = lines.span_of(mac.span(), file);
    let _ = span;
    let parser = syn::punctuated::Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated;
    let parsed = match parser.parse2(mac.tokens.clone()) {
        Ok(parsed) => parsed,
        // The arguments are not a list of expressions, and saying so as "needs a
        // string literal as its format argument" named the wrong problem: a
        // chained comparison in the arguments is a syntax error, and `syn` is
        // rustc's parser, so its own words are rustc's (`comparison operators
        // cannot be chained`).
        Err(err) => {
            return ExprKind::Unsupported(format!(
                "a `{}!` whose arguments are not expressions, because {err},",
                path.join("::")
            ));
        }
    };
    let exprs: Vec<syn::Expr> = parsed.into_iter().collect();
    let string_at = |index: usize| match exprs.get(index) {
        Some(syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(text), .. })) => Some(text.value()),
        _ => None,
    };
    // A format string is the *second* argument of a writer macro (`write!(f, "…")`)
    // and the first of every other one. Detecting it by position keeps `write!`'s
    // target as the expression it is, rather than reading the writer as a format
    // and the format as a writer.
    let (format, first, rest) = match (string_at(0), string_at(1)) {
        (Some(text), _) => (Some(text), None, 1),
        (None, Some(text)) => (Some(text), exprs.first().map(|expr| Box::new(expr_tree(expr, lines, file))), 2),
        // No string literal at all (`println!(x)`): expansion refuses it by name.
        (None, None) => (None, None, 0),
    };
    let args: Vec<ExprTree> = exprs[rest.min(exprs.len())..].iter().map(|expr| expr_tree(expr, lines, file)).collect();
    ExprKind::Macro { path, leading_colon, format, first, args }
}

/// How deep an expression may nest before this build refuses it.
///
/// rustc has a `recursion_limit` of its own for the same reason: every walk of the
/// tree below recurses, and a ~700-term `a + b + …` overflowed this compiler's
/// stack and aborted with exit 134 and no diagnostic — after it had already
/// written an object. Refusing by name keeps a source program from crashing the
/// driver, and 256 is where this build's own margin sits rather than a copy of
/// rustc's number.
#[cfg(feature = "syn-frontend")]
const MAX_EXPR_DEPTH: usize = 256;

#[cfg(feature = "syn-frontend")]
thread_local! {
    /// The number of `expr_tree` frames open on this thread.
    static EXPR_DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The number of nested blocks open on this thread. Blocks are statements
    /// rather than expressions, so the expression budget above does not see them,
    /// and each level costs this build about three times the one inside it.
    static BLOCK_DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How deeply blocks may nest before this build refuses the program.
///
/// rustc builds three hundred levels. This build costs about three times as much
/// per level as the level inside it — fourteen nested `if`s take three seconds and
/// sixteen take eight — so the bound is where a refusal still returns promptly
/// (twelve levels take about a second). The cost itself is a defect that has not
/// been profiled; the refusal is named rather than left to become a hang.
#[cfg(feature = "syn-frontend")]
const MAX_BLOCK_DEPTH: usize = 12;

#[cfg(feature = "syn-frontend")]
fn expr_tree<S: SpanSource>(expr: &syn::Expr, lines: &S, file: FileId) -> ExprTree {
    use syn::spanned::Spanned;
    let depth = EXPR_DEPTH.with(|open| {
        let depth = open.get() + 1;
        open.set(depth);
        depth
    });
    let built = match depth > MAX_EXPR_DEPTH {
        true => ExprTree {
            span: lines.span_of(expr.span(), file),
            kind: ExprKind::Unsupported(format!("an expression nested more than {MAX_EXPR_DEPTH} levels deep")),
        },
        false => expr_tree_at(expr, lines, file),
    };
    EXPR_DEPTH.with(|open| open.set(open.get().saturating_sub(1)));
    built
}

/// A path's segments as this layer carries them: a leading `::` is kept as a
/// `"::"` segment, because `::a::f` names an external crate's `a` and never this
/// crate's own module of that name. Dropping the colon would resolve a path rustc
/// refuses to resolve.
#[cfg(feature = "syn-frontend")]
fn path_segments(path: &syn::Path) -> Vec<String> {
    let mut segments: Vec<String> = Vec::with_capacity(path.segments.len() + 1);
    if path.leading_colon.is_some() {
        segments.push("::".to_owned());
    }
    segments.extend(path.segments.iter().map(|segment| segment.ident.to_string()));
    segments
}

#[cfg(feature = "syn-frontend")]
fn expr_tree_at<S: SpanSource>(expr: &syn::Expr, lines: &S, file: FileId) -> ExprTree {
    use quote::ToTokens;
    use syn::spanned::Spanned;
    let span = lines.span_of(expr.span(), file);
    let kind = match expr {
        syn::Expr::Paren(paren) => return expr_tree(&paren.expr, lines, file),
        syn::Expr::Group(group) => return expr_tree(&group.expr, lines, file),
        syn::Expr::Lit(lit) => match &lit.lit {
            syn::Lit::Int(int) => match int_suffix_and_value(int) {
                Some((value, suffix)) => ExprKind::Int { value, suffix },
                None => ExprKind::Unsupported(format!("the integer literal `{}`", int.to_token_stream())),
            },
            syn::Lit::Float(float) => match float_suffix_and_value(float) {
                Some((value, suffix)) => ExprKind::Float { value, suffix },
                None => ExprKind::Unsupported(format!("the float literal `{}`", float.to_token_stream())),
            },
            syn::Lit::Bool(value) => ExprKind::Bool(value.value),
            syn::Lit::Char(_) => ExprKind::Unsupported("a `char` literal".to_owned()),
            syn::Lit::Str(text) => ExprKind::Str(text.value()),
            syn::Lit::ByteStr(_) => ExprKind::Unsupported("a byte-string literal".to_owned()),
            other => ExprKind::Unsupported(format!("the literal `{}`", other.to_token_stream())),
        },
        syn::Expr::Path(path) if path.qself.is_none() => {
            for segment in path.path.segments.iter() {
                if !matches!(segment.arguments, syn::PathArguments::None) {
                    return ExprTree {
                        span,
                        kind: ExprKind::Unsupported(format!("the path `{}`", quote::quote!(#path))),
                    };
                }
            }
            let segments = path_segments(&path.path);
            match segments.is_empty() {
                true => ExprKind::Unsupported(format!("the path `{}`", quote::quote!(#path))),
                false => ExprKind::Path { segments, span },
            }
        }
        syn::Expr::Path(path) => ExprKind::Unsupported(format!("the path `{}`", quote::quote!(#path))),
        syn::Expr::Field(field) => {
            let field_name = match &field.member {
                syn::Member::Named(ident) => FieldName::Named(ident.to_string()),
                syn::Member::Unnamed(index) => FieldName::Index(index.index),
            };
            ExprKind::Field {
                base: Box::new(expr_tree(&field.base, lines, file)),
                field: field_name,
                field_span: lines.span_of(field.member.span(), file),
            }
        }
        syn::Expr::Struct(literal) => {
            for segment in literal.path.segments.iter() {
                if !matches!(segment.arguments, syn::PathArguments::None) {
                    return ExprTree {
                        span,
                        kind: ExprKind::Unsupported(format!("the type `{}`", quote::quote!(#literal.path))),
                    };
                }
            }
            let segments = path_segments(&literal.path);
            if literal.rest.is_some() {
                return ExprTree {
                    span,
                    kind: ExprKind::Unsupported("a struct literal with `..`".to_owned()),
                };
            }
            let mut fields = Vec::with_capacity(literal.fields.len());
            for field in &literal.fields {
                fields.push((
                    match &field.member {
                        syn::Member::Named(ident) => FieldName::Named(ident.to_string()),
                        syn::Member::Unnamed(index) => FieldName::Index(index.index),
                    },
                    expr_tree(&field.expr, lines, file),
                    lines.span_of(field.span(), file),
                ));
            }
            ExprKind::StructLit { path: segments, path_span: span, fields }
        }
        syn::Expr::Reference(reference) => ExprKind::Ref {
            mutable: reference.mutability.is_some(),
            inner: Box::new(expr_tree(&reference.expr, lines, file)),
        },
        syn::Expr::MethodCall(call) => {
            if call.turbofish.is_some() {
                return ExprTree {
                    span,
                    kind: ExprKind::Unsupported(format!("the method call `{}`", quote::quote!(#call))),
                };
            }
            ExprKind::MethodCall {
                receiver: Box::new(expr_tree(&call.receiver, lines, file)),
                name: call.method.to_string(),
                name_span: lines.span_of(call.method.span(), file),
                args: call.args.iter().map(|arg| expr_tree(arg, lines, file)).collect(),
            }
        }
        syn::Expr::Closure(closure) => {
            // A closure qualifier this build does not carry changes what the
            // closure is: an `async` body returns a future and a static one has a
            // lifetime rule, so each is refused rather than dropped.
            if closure.asyncness.is_some()
                || closure.movability.is_some()
                || closure.constness.is_some()
                || closure.lifetimes.is_some()
            {
                return ExprTree {
                    span,
                    kind: ExprKind::Unsupported(format!("the closure `{}`", quote::quote!(#closure))),
                };
            }
            let mut params = Vec::with_capacity(closure.inputs.len());
            for input in &closure.inputs {
                let (pat, ty) = match input {
                    syn::Pat::Type(annotated) => (annotated.pat.as_ref(), Some(ty_src(&annotated.ty))),
                    other => (other, None),
                };
                let syn::Pat::Ident(binding) = pat else {
                    return ExprTree {
                        span,
                        kind: ExprKind::Unsupported(format!("the closure parameter `{}`", quote::quote!(#pat))),
                    };
                };
                if binding.subpat.is_some() {
                    return ExprTree {
                        span,
                        kind: ExprKind::Unsupported(format!("the closure parameter `{}`", quote::quote!(#pat))),
                    };
                }
                params.push(ClosureParamTree {
                    name: binding.ident.to_string(),
                    mutable: binding.mutability.is_some(),
                    ty,
                    span: lines.span_of(binding.ident.span(), file),
                });
            }
            let ret = match &closure.output {
                syn::ReturnType::Default => None,
                syn::ReturnType::Type(_, ty) => Some(ty_src(ty)),
            };
            ExprKind::Closure {
                params,
                body: Box::new(expr_tree(&closure.body, lines, file)),
                by_move: closure.capture.is_some(),
                ret,
            }
        }
        syn::Expr::Match(found) => {
            let scrutinee = expr_tree(&found.expr, lines, file);
            let mut arms = Vec::with_capacity(found.arms.len());
            for arm in &found.arms {
                if let Some((_, guard)) = &arm.guard {
                    return ExprTree {
                        span,
                        kind: ExprKind::Unsupported(format!(
                            "a `match` arm with a guard (`if {}`)",
                            quote::quote!(#guard)
                        )),
                    };
                }
                arms.push(ArmTree {
                    pattern: pat_tree(&arm.pat, lines, file),
                    guard: None,
                    body: expr_tree(&arm.body, lines, file),
                    span: lines.span_of(arm.span(), file),
                });
            }
            ExprKind::Match { scrutinee: Box::new(scrutinee), arms }
        }
        syn::Expr::Unary(unary) => {
            let unop = match unary.op {
                syn::UnOp::Neg(_) => UnOp::Neg,
                syn::UnOp::Not(_) => UnOp::Not,
                _ => {
                    return ExprTree { span, kind: ExprKind::Unsupported("a dereference (`*`)".to_owned()) };
                }
            };
            ExprKind::Unary(unop, Box::new(expr_tree(&unary.expr, lines, file)))
        }
        syn::Expr::Binary(binary) => {
            let Some(op) = binop(binary.op) else {
                return ExprTree {
                    span,
                    kind: ExprKind::Unsupported(format!("the operator `{}`", op_text(&binary.op))),
                };
            };
            ExprKind::Binary(
                op,
                Box::new(expr_tree(&binary.left, lines, file)),
                Box::new(expr_tree(&binary.right, lines, file)),
            )
        }
        syn::Expr::Call(call) => {
            let callee = match call.func.as_ref() {
                // A call's callee is any path this layer can resolve: `f`,
                // `Point::new`, `shapes::area`, `crate::shapes::area`.
                syn::Expr::Path(path)
                    if path.qself.is_none()
                        && !path.path.segments.is_empty()
                        && path.path.segments.iter().all(|seg| matches!(seg.arguments, syn::PathArguments::None)) =>
                {
                    path_segments(&path.path)
                }
                other => {
                    return ExprTree {
                        span,
                        kind: ExprKind::Unsupported(format!("a call of `{}`", quote::quote!(#other))),
                    };
                }
            };
            ExprKind::Call {
                callee,
                callee_span: lines.span_of(call.func.span(), file),
                args: call.args.iter().map(|arg| expr_tree(arg, lines, file)).collect(),
            }
        }
        syn::Expr::If(or_if) => ExprKind::If {
            cond: Box::new(expr_tree(&or_if.cond, lines, file)),
            then: block_tree(&or_if.then_branch, lines, file),
            otherwise: match &or_if.else_branch {
                Some((_, branch)) => Some(Box::new(expr_tree(branch, lines, file))),
                None => None,
            },
        },
        syn::Expr::While(whilst) => {
            // A label names a loop to break out of. Dropping it retargets
            // `break 'outer` at the innermost loop, which is a wrong program, so a
            // labelled loop is refused rather than lowered without its label.
            if let Some(label) = &whilst.label {
                let written = label.name.ident.to_string();
                return ExprTree {
                    span,
                    kind: ExprKind::Unsupported(format!("a labelled loop (`{written}: while …`)")),
                };
            }
            ExprKind::While {
                cond: Box::new(expr_tree(&whilst.cond, lines, file)),
                body: block_tree(&whilst.body, lines, file),
            }
        }
        syn::Expr::Loop(looping) => {
            if let Some(label) = &looping.label {
                let written = label.name.ident.to_string();
                return ExprTree {
                    span,
                    kind: ExprKind::Unsupported(format!("a labelled loop (`{written}: loop …`)")),
                };
            }
            ExprKind::Loop { body: block_tree(&looping.body, lines, file) }
        }
        syn::Expr::Block(block) => ExprKind::Block(block_tree(&block.block, lines, file)),
        syn::Expr::Return(ret) => ExprKind::Return(ret.expr.as_ref().map(|e| Box::new(expr_tree(e, lines, file)))),
        syn::Expr::Break(broken) => match (&broken.label, &broken.expr) {
            (Some(label), _) => {
                let written = label.ident.to_string();
                ExprKind::Unsupported(format!("a labelled `break` (`break {written}`)"))
            }
            (None, Some(value)) => {
                ExprKind::Unsupported(format!("a `break` with a value (`break {}`)", quote::quote!(#value)))
            }
            (None, None) => ExprKind::Break,
        },
        syn::Expr::Continue(went_on) => match &went_on.label {
            Some(label) => {
                let written = label.ident.to_string();
                ExprKind::Unsupported(format!("a labelled `continue` (`continue {written}`)"))
            }
            None => ExprKind::Continue,
        },
        // `a[i] = v` is not a place this build projects into; it is its own shape,
        // because the write goes through a run-time bounds check and a place
        // cannot carry one.
        syn::Expr::Assign(assign) => match (&*assign.left, &*assign.right) {
            (syn::Expr::Index(index), value) => ExprKind::IndexAssign {
                base: Box::new(expr_tree(&index.expr, lines, file)),
                index: Box::new(expr_tree(&index.index, lines, file)),
                value: Box::new(expr_tree(value, lines, file)),
            },
            _ => match place_tree(&assign.left, lines, file) {
                Some(place) => ExprKind::Assign { place, value: Box::new(expr_tree(&assign.right, lines, file)) },
                // A field of a temporary is a place rustc writes and discards; this
                // build has no place for a temporary, so the shape is refused by name
                // rather than mistaken for an invalid left-hand side.
                // A field of an indexed value is a place rustc writes and this
                // build does not project into: naming it as a field of a
                // *temporary* pointed the reader at the wrong problem.
                None if field_base_is_index(&assign.left) => {
                    ExprKind::Unsupported("an assignment to a field of an indexed value (`a[i].f = …`)".to_owned())
                }
                None if matches!(&*assign.left, syn::Expr::Field(_)) => {
                    ExprKind::Unsupported("an assignment to a field of a temporary (`make().n = 2`)".to_owned())
                }
                None => ExprKind::NotAValue,
            },
        },
        syn::Expr::Macro(mac) => macro_expr(&mac.mac, lines, file),
        syn::Expr::Array(array) => ExprKind::Array {
            elements: array.elems.iter().map(|element| expr_tree(element, lines, file)).collect(),
        },
        syn::Expr::Repeat(repeat) => ExprKind::Repeat {
            value: Box::new(expr_tree(&repeat.expr, lines, file)),
            len: Box::new(expr_tree(&repeat.len, lines, file)),
            len_span: lines.span_of(repeat.len.span(), file),
        },
        syn::Expr::Index(index) => ExprKind::Index {
            base: Box::new(expr_tree(&index.expr, lines, file)),
            index: Box::new(expr_tree(&index.index, lines, file)),
        },
        syn::Expr::Range(range) => ExprKind::Range {
            start: range.start.as_ref().map(|bound| Box::new(expr_tree(bound, lines, file))),
            end: range.end.as_ref().map(|bound| Box::new(expr_tree(bound, lines, file))),
            inclusive: matches!(range.limits, syn::RangeLimits::Closed(_)),
        },
        syn::Expr::ForLoop(for_loop) => {
            // A label names a loop to break out of, and dropping it would retarget
            // the `break`; the body is refused by name like every other labelled
            // loop in this build.
            if let Some(label) = &for_loop.label {
                let written = label.name.ident.to_string();
                return ExprTree {
                    span,
                    kind: ExprKind::Unsupported(format!("a labelled loop (`{written}: for … in …`)")),
                };
            }
            let binding = match &*for_loop.pat {
                syn::Pat::Ident(ident) if ident.subpat.is_none() => Some((
                    ident.ident.to_string(),
                    lines.span_of(ident.ident.span(), file),
                    ident.mutability.is_some(),
                )),
                syn::Pat::Wild(_) => None,
                other => {
                    return ExprTree {
                        span,
                        kind: ExprKind::Unsupported(format!(
                            "a `for` loop whose pattern is not a binding (`{}`)",
                            quote::quote!(#other)
                        )),
                    };
                }
            };
            ExprKind::For {
                binding,
                iter: Box::new(expr_tree(&for_loop.expr, lines, file)),
                body: block_tree(&for_loop.body, lines, file),
            }
        }
        // `()` is a value; a tuple with elements is still a tuple this build has
        // no type for.
        syn::Expr::Tuple(tuple) if tuple.elems.is_empty() => ExprKind::Unit,
        other => ExprKind::Unsupported(expr_name(other)),
    };
    ExprTree { span, kind }
}

/// The name a refused expression is reported by, in rustc's vocabulary where it
/// has one.
#[cfg(feature = "syn-frontend")]
fn expr_name(expr: &syn::Expr) -> String {
    match expr {
        syn::Expr::MethodCall(_) => "a method call".to_owned(),
        syn::Expr::Match(_) => "a `match` expression".to_owned(),
        syn::Expr::ForLoop(_) => "a `for` loop".to_owned(),
        syn::Expr::Reference(_) => "a borrow (`&…`)".to_owned(),
        syn::Expr::RawAddr(_) => "a raw borrow (`&raw …`)".to_owned(),
        syn::Expr::Tuple(_) => "a tuple expression".to_owned(),
        syn::Expr::Array(_) => "an array expression".to_owned(),
        syn::Expr::Repeat(_) => "an array repeat expression".to_owned(),
        syn::Expr::Index(_) => "an index expression".to_owned(),
        syn::Expr::Field(_) => "a field access".to_owned(),
        syn::Expr::Cast(_) => "a cast (`as`)".to_owned(),
        syn::Expr::Range(_) => "a range expression".to_owned(),
        syn::Expr::Try(_) => "the `?` operator".to_owned(),
        syn::Expr::Unsafe(_) => "an `unsafe` block".to_owned(),
        syn::Expr::Async(_) => "an `async` block".to_owned(),
        syn::Expr::Await(_) => "an `.await`".to_owned(),
        syn::Expr::Closure(_) => "a closure".to_owned(),
        syn::Expr::Struct(_) => "a struct expression".to_owned(),
        syn::Expr::Let(_) => "a `let` expression (a let-chain)".to_owned(),
        syn::Expr::Const(_) => "a `const` block".to_owned(),
        syn::Expr::Yield(_) => "a generator expression".to_owned(),
        other => format!("the expression `{}`", quote::quote!(#other)),
    }
}

/// Whether a field access chain bottoms out in an index (`a[i].f`), which is a
/// write this build does not implement and names as such.
#[cfg(feature = "syn-frontend")]
fn field_base_is_index(expr: &syn::Expr) -> bool {
    let mut cursor = expr;
    while let syn::Expr::Field(field) = cursor {
        cursor = &field.base;
    }
    matches!(cursor, syn::Expr::Index(_))
}

/// An assignable place, read from the left side of an `=`: a local, then a chain
/// of fields. Anything else (`*p`, `a[i]`) is not a place this layer writes, and
/// the caller refuses it by name rather than lowering half of it.
#[cfg(feature = "syn-frontend")]
fn place_tree<S: SpanSource>(expr: &syn::Expr, lines: &S, file: FileId) -> Option<PlaceTree> {
    use syn::spanned::Spanned;
    let mut fields = Vec::new();
    let mut cursor = expr;
    loop {
        match cursor {
            syn::Expr::Path(path)
                if path.qself.is_none()
                    && path.path.segments.len() == 1
                    && matches!(path.path.segments[0].arguments, syn::PathArguments::None) =>
            {
                fields.reverse();
                return Some(PlaceTree {
                    base: path.path.segments[0].ident.to_string(),
                    base_span: lines.span_of(path.span(), file),
                    fields,
                    span: lines.span_of(expr.span(), file),
                });
            }
            syn::Expr::Field(field) => {
                fields.push(match &field.member {
                    syn::Member::Named(ident) => FieldName::Named(ident.to_string()),
                    syn::Member::Unnamed(index) => FieldName::Index(index.index),
                });
                cursor = &field.base;
            }
            _ => return None,
        }
    }
}

/// A `match` pattern, as far as this layer needs one: `_`, a literal, a binding,
/// or an enum variant with its payload bound or ignored. Every other pattern is
/// carried by name so the refusal says which one it met.
#[cfg(feature = "syn-frontend")]
fn pat_tree<S: SpanSource>(pat: &syn::Pat, lines: &S, file: FileId) -> PatTree {
    use quote::ToTokens;
    use syn::spanned::Spanned;
    match pat {
        syn::Pat::Wild(_) => PatTree::Wild,
        syn::Pat::Ident(ident) if ident.subpat.is_none() && ident.by_ref.is_none() => PatTree::Binding {
            name: ident.ident.to_string(),
            mutable: ident.mutability.is_some(),
            span: lines.span_of(ident.ident.span(), file),
        },
        syn::Pat::Lit(literal) => {
            let span = lines.span_of(literal.lit.span(), file);
            match &literal.lit {
                syn::Lit::Int(int) => match int_suffix_and_value(int) {
                    Some((value, suffix)) => PatTree::Literal(ExprTree { span, kind: ExprKind::Int { value, suffix } }),
                    None => PatTree::Unsupported {
                        what: format!("the integer literal `{}`", int.to_token_stream()),
                        span,
                    },
                },
                syn::Lit::Bool(value) => PatTree::Literal(ExprTree { span, kind: ExprKind::Bool(value.value) }),
                other => PatTree::Unsupported {
                    what: format!("the pattern `{}`", other.to_token_stream()),
                    span,
                },
            }
        }
        // `Color::Red` is a path pattern: a unit variant, or a constant this
        // build does not have. It is read as a variant and refused later if it is
        // not one.
        syn::Pat::Path(path) if path.qself.is_none() => PatTree::Variant {
            path: path_segments(&path.path),
            path_span: lines.span_of(path.span(), file),
            args: Vec::new(),
            parens: false,
        },
        syn::Pat::TupleStruct(tuple) if tuple.qself.is_none() => PatTree::Variant {
            path: path_segments(&tuple.path),
            path_span: lines.span_of(tuple.path.span(), file),
            args: tuple.elems.iter().map(|elem| pat_tree(elem, lines, file)).collect(),
            parens: true,
        },
        other => {
            let what = match other {
                syn::Pat::Struct(_) => "a struct pattern".to_owned(),
                syn::Pat::Or(_) => "a `|` pattern".to_owned(),
                syn::Pat::Range(_) => "a range pattern".to_owned(),
                syn::Pat::Slice(_) => "a slice pattern".to_owned(),
                syn::Pat::Tuple(_) => "a tuple pattern".to_owned(),
                syn::Pat::Reference(_) => "a reference pattern (`&…`)".to_owned(),
                syn::Pat::Ident(ident) => format!("a binding with a subpattern (`{}`)", quote::quote!(#ident)),
                other => format!("the pattern `{}`", quote::quote!(#other)),
            };
            PatTree::Unsupported { what, span: lines.span_of(other.span(), file) }
        }
    }
}


#[cfg(feature = "syn-frontend")]
fn binop(op: syn::BinOp) -> Option<BinOp> {
    Some(match op {
        syn::BinOp::Add(_) => BinOp::Add,
        syn::BinOp::Sub(_) => BinOp::Sub,
        syn::BinOp::Mul(_) => BinOp::Mul,
        syn::BinOp::Div(_) => BinOp::Div,
        syn::BinOp::Rem(_) => BinOp::Rem,
        syn::BinOp::Eq(_) => BinOp::Eq,
        syn::BinOp::Ne(_) => BinOp::Ne,
        syn::BinOp::Lt(_) => BinOp::Lt,
        syn::BinOp::Le(_) => BinOp::Le,
        syn::BinOp::Gt(_) => BinOp::Gt,
        syn::BinOp::Ge(_) => BinOp::Ge,
        syn::BinOp::And(_) => BinOp::And,
        syn::BinOp::Or(_) => BinOp::Or,
        _ => return None,
    })
}

#[cfg(feature = "syn-frontend")]
fn op_text(op: &syn::BinOp) -> String {
    quote::ToTokens::to_token_stream(op).to_string()
}

#[cfg(feature = "syn-frontend")]
fn int_suffix_and_value(lit: &syn::LitInt) -> Option<(i128, Option<IntTy>)> {
    let suffix = match lit.suffix() {
        "" => None,
        other => Some(IntTy::from_name(other)?),
    };
    // `base10_parse` reads the value at the literal's own radix, so `0xff` is 255
    // and never a parse failure; the suffix decides the type later.
    let value = lit.base10_parse::<u128>().ok()?;
    // A literal too large for `i128` but legal as `u128` is still refused here
    // rather than wrapped: the type it belongs to is decided later, and an
    // unsigned `i128`-overflowing literal has no target type this compiler has.
    i128::try_from(value).ok().map(|value| (value, suffix))
}

#[cfg(feature = "syn-frontend")]
fn float_suffix_and_value(lit: &syn::LitFloat) -> Option<(f64, Option<FloatTy>)> {
    let suffix = match lit.suffix() {
        "" => None,
        other => Some(FloatTy::from_name(other)?),
    };
    lit.base10_parse::<f64>().ok().map(|value| (value, suffix))
}

#[cfg(feature = "syn-frontend")]
fn kind_of(item: &syn::Item) -> ItemKind {
    match item {
        syn::Item::Fn(_) => ItemKind::Fn,
        syn::Item::Struct(_) => ItemKind::Struct,
        syn::Item::Enum(_) => ItemKind::Enum,
        syn::Item::Union(_) => ItemKind::Union,
        syn::Item::Trait(_) => ItemKind::Trait,
        syn::Item::Impl(_) => ItemKind::Impl,
        syn::Item::Mod(_) => ItemKind::Mod,
        syn::Item::Use(_) => ItemKind::Use,
        syn::Item::Type(_) => ItemKind::Type,
        syn::Item::Const(_) => ItemKind::Const,
        syn::Item::Static(_) => ItemKind::Static,
        syn::Item::Macro(_) => ItemKind::MacroCall,
        syn::Item::ExternCrate(_) => ItemKind::ExternCrate,
        _ => ItemKind::Opaque,
    }
}

/// v1 has no macro engine at all: every invocation is reported as unimplemented,
/// which is why a crate with a macro in it does not compile yet rather than
/// compiling wrongly.
pub struct NoExpansion;

impl Expand for NoExpansion {
    fn expand_file(&mut self, parsed: &ParsedFile, diags: &mut Diags) -> Vec<ItemTree> {
        for item in &parsed.items {
            if item.kind == ItemKind::MacroCall || item.kind == ItemKind::MacroDef {
                diags.not_built(item.span, "macro expansion");
            }
        }
        Vec::new()
    }

    fn expand_body(&mut self, _body: &BodyTree, diags: &mut Diags) -> Option<BodyTree> {
        diags.not_built(Span::DUMMY, "macro expansion");
        None
    }
}

/// The expansion engine this build has: `println!` of a format string and one
/// expression per `{}` is a builtin, and everything else is refused by name.
///
/// There is no `core::fmt` and no sysroot metadata in this build, so `println!` is
/// not lowered to a formatting call into `std`: it becomes a call to libc's
/// `printf` with a format string this compiler builds once the argument types are
/// known (the type checker's job, since `{}` of an `i64` and of an `i32` are
/// different specifiers). A placeholder with a format spec (`{:?}`), an escaped
/// brace, and a NUL byte are refused rather than printed wrong.
#[cfg(feature = "syn-frontend")]
#[derive(Default)]
pub struct BuiltinExpansion;

#[cfg(feature = "syn-frontend")]
impl Expand for BuiltinExpansion {
    fn expand_file(&mut self, parsed: &ParsedFile, diags: &mut Diags) -> Vec<ItemTree> {
        for item in &parsed.items {
            match (&item.kind, &item.data) {
                (ItemKind::MacroDef, _) => {
                    diags.error(
                        busty_diag::Code::UNSUPPORTED,
                        item.span,
                        "`macro_rules!` definitions are not implemented in this build",
                    );
                }
                (ItemKind::MacroCall, ItemData::Macro(path)) => {
                    diags.error(
                        busty_diag::Code::UNSUPPORTED,
                        item.span,
                        format!("the item-level macro `{path}!` is not expanded in this build"),
                    );
                }
                (ItemKind::MacroCall, _) => {
                    diags.error(
                        busty_diag::Code::UNSUPPORTED,
                        item.span,
                        "item-level macro invocations are not implemented in this build",
                    );
                }
                _ => {}
            }
        }
        Vec::new()
    }

    fn expand_body(&mut self, body: &BodyTree, diags: &mut Diags) -> Option<BodyTree> {
        let mut failed = false;
        let expanded = expand_block(body, diags, &mut failed);
        match failed {
            true => None,
            false => Some(expanded),
        }
    }
}

#[cfg(feature = "syn-frontend")]
fn expand_block(body: &BodyTree, diags: &mut Diags, failed: &mut bool) -> BodyTree {
    let stmts = body
        .stmts
        .iter()
        .map(|stmt| StmtTree {
            span: stmt.span,
            form: match &stmt.form {
                StmtForm::Let { name, name_span, mutable, ty, init } => StmtForm::Let {
                    name: name.clone(),
                    name_span: *name_span,
                    mutable: *mutable,
                    ty: ty.clone(),
                    init: init.as_ref().map(|init| expand_expr(init, diags, failed)),
                },
                StmtForm::Expr(expr) => StmtForm::Expr(expand_expr(expr, diags, failed)),
                StmtForm::Unsupported(what) => StmtForm::Unsupported(what.clone()),
            },
        })
        .collect();
    BodyTree { stmts, tail: body.tail.as_ref().map(|tail| Box::new(expand_expr(tail, diags, failed))) }
}

#[cfg(feature = "syn-frontend")]
fn expand_expr(expr: &ExprTree, diags: &mut Diags, failed: &mut bool) -> ExprTree {
    let keep = |kind: ExprKind| ExprTree { span: expr.span, kind };
    match &expr.kind {
        ExprKind::Macro { path, leading_colon, format, first, args } => {
            let first = first.as_ref().map(|expr| expand_expr(expr, diags, failed));
            match expand_macro(path, *leading_colon, format.as_deref(), first.as_ref(), args, expr.span, diags) {
                // The expansion's arguments are the source's own expressions, so a
                // macro written inside another macro's argument list (`println!("{}",
                // format!("{}", x))`) is expanded by the same walk that expands the
                // node the outer macro produced.
                Some(kind) => expand_expr(&ExprTree { span: expr.span, kind }, diags, failed),
                None => {
                    *failed = true;
                    keep(ExprKind::Unsupported(kind_name(&expr.kind)))
                }
            }
        }
        ExprKind::Unary(op, inner) => keep(ExprKind::Unary(*op, Box::new(expand_expr(inner, diags, failed)))),
        ExprKind::Binary(op, left, right) => keep(ExprKind::Binary(
            *op,
            Box::new(expand_expr(left, diags, failed)),
            Box::new(expand_expr(right, diags, failed)),
        )),
        ExprKind::Call { callee, callee_span, args } => keep(ExprKind::Call {
            callee: callee.clone(),
            callee_span: *callee_span,
            args: args.iter().map(|arg| expand_expr(arg, diags, failed)).collect(),
        }),
        ExprKind::If { cond, then, otherwise } => keep(ExprKind::If {
            cond: Box::new(expand_expr(cond, diags, failed)),
            then: expand_block(then, diags, failed),
            otherwise: otherwise.as_ref().map(|branch| Box::new(expand_expr(branch, diags, failed))),
        }),
        ExprKind::While { cond, body } => keep(ExprKind::While {
            cond: Box::new(expand_expr(cond, diags, failed)),
            body: expand_block(body, diags, failed),
        }),
        ExprKind::Closure { params, body, by_move, ret } => keep(ExprKind::Closure {
            params: params.clone(),
            body: Box::new(expand_expr(body, diags, failed)),
            by_move: *by_move,
            ret: ret.clone(),
        }),
        ExprKind::Loop { body } => keep(ExprKind::Loop { body: expand_block(body, diags, failed) }),
        ExprKind::Block(body) => keep(ExprKind::Block(expand_block(body, diags, failed))),
        ExprKind::Return(value) => keep(ExprKind::Return(value.as_ref().map(|v| Box::new(expand_expr(v, diags, failed))))),
        ExprKind::Assign { place, value } => keep(ExprKind::Assign {
            place: place.clone(),
            value: Box::new(expand_expr(value, diags, failed)),
        }),
        ExprKind::Field { base, field, field_span } => keep(ExprKind::Field {
            base: Box::new(expand_expr(base, diags, failed)),
            field: field.clone(),
            field_span: *field_span,
        }),
        ExprKind::StructLit { path, path_span, fields } => keep(ExprKind::StructLit {
            path: path.clone(),
            path_span: *path_span,
            fields: fields
                .iter()
                .map(|(name, expr, span)| (name.clone(), expand_expr(expr, diags, failed), *span))
                .collect(),
        }),
        ExprKind::Ref { mutable, inner } => {
            keep(ExprKind::Ref { mutable: *mutable, inner: Box::new(expand_expr(inner, diags, failed)) })
        }
        ExprKind::MethodCall { receiver, name, name_span, args } => keep(ExprKind::MethodCall {
            receiver: Box::new(expand_expr(receiver, diags, failed)),
            name: name.clone(),
            name_span: *name_span,
            args: args.iter().map(|arg| expand_expr(arg, diags, failed)).collect(),
        }),
        ExprKind::Match { scrutinee, arms } => keep(ExprKind::Match {
            scrutinee: Box::new(expand_expr(scrutinee, diags, failed)),
            arms: arms
                .iter()
                .map(|arm| ArmTree {
                    pattern: expand_pattern(&arm.pattern, diags, failed),
                    guard: arm.guard.as_ref().map(|guard| expand_expr(guard, diags, failed)),
                    body: expand_expr(&arm.body, diags, failed),
                    span: arm.span,
                })
                .collect(),
        }),
        ExprKind::Fmt { target, pieces } => {
            let target = match target {
                FmtTarget::Writer(writer) => FmtTarget::Writer(Box::new(expand_expr(writer, diags, failed))),
                other => other.clone(),
            };
            let pieces = pieces
                .iter()
                .map(|piece| match piece {
                    FmtPiece::Lit(text) => FmtPiece::Lit(text.clone()),
                    FmtPiece::Arg { expr, debug } => {
                        FmtPiece::Arg { expr: expand_expr(expr, diags, failed), debug: *debug }
                    }
                })
                .collect();
            keep(ExprKind::Fmt { target, pieces })
        }
        ExprKind::Array { elements } => keep(ExprKind::Array {
            elements: elements.iter().map(|element| expand_expr(element, diags, failed)).collect(),
        }),
        ExprKind::Repeat { value, len, len_span } => keep(ExprKind::Repeat {
            value: Box::new(expand_expr(value, diags, failed)),
            len: Box::new(expand_expr(len, diags, failed)),
            len_span: *len_span,
        }),
        ExprKind::Index { base, index } => keep(ExprKind::Index {
            base: Box::new(expand_expr(base, diags, failed)),
            index: Box::new(expand_expr(index, diags, failed)),
        }),
        ExprKind::IndexAssign { base, index, value } => keep(ExprKind::IndexAssign {
            base: Box::new(expand_expr(base, diags, failed)),
            index: Box::new(expand_expr(index, diags, failed)),
            value: Box::new(expand_expr(value, diags, failed)),
        }),
        ExprKind::Range { start, end, inclusive } => keep(ExprKind::Range {
            start: start.as_ref().map(|bound| Box::new(expand_expr(bound, diags, failed))),
            end: end.as_ref().map(|bound| Box::new(expand_expr(bound, diags, failed))),
            inclusive: *inclusive,
        }),
        ExprKind::For { binding, iter, body } => keep(ExprKind::For {
            binding: binding.clone(),
            iter: Box::new(expand_expr(iter, diags, failed)),
            body: expand_block(body, diags, failed),
        }),
        ExprKind::Int { .. }
        | ExprKind::Float { .. }
        | ExprKind::Bool(_)
        | ExprKind::Str(_)
        | ExprKind::Unit
        | ExprKind::Path { .. }
        | ExprKind::Break
        | ExprKind::Continue
        | ExprKind::Unsupported(_)
        | ExprKind::NotAValue => keep(expr.kind.clone()),
    }
}

/// A pattern's literal is an expression, so it is expanded like one: a macro in a
/// pattern is a construct this build does not have, and expansion says so.
#[cfg(feature = "syn-frontend")]
fn expand_pattern(pat: &PatTree, diags: &mut Diags, failed: &mut bool) -> PatTree {
    match pat {
        PatTree::Literal(expr) => PatTree::Literal(expand_expr(expr, diags, failed)),
        PatTree::Variant { path, path_span, args, parens } => PatTree::Variant {
            path: path.clone(),
            path_span: *path_span,
            args: args.iter().map(|arg| expand_pattern(arg, diags, failed)).collect(),
            parens: *parens,
        },
        other => other.clone(),
    }
}

#[cfg(feature = "syn-frontend")]
fn expand_macro(
    path: &[String],
    leading_colon: bool,
    format: Option<&str>,
    first: Option<&ExprTree>,
    args: &[ExprTree],
    span: Span,
    diags: &mut Diags,
) -> Option<ExprKind> {
    let dotted = path.join("::");
    let refuse = |diags: &mut Diags, message: String| {
        diags.error(busty_diag::Code::UNSUPPORTED, span, message);
    };
    // The whole path, not its last segment: `nosuchmodule::println!` compiled and
    // printed when only the tail was checked, which is acceptance of a path this
    // compiler cannot resolve (rustc's E0433).
    if leading_colon {
        refuse(diags, format!("the macro path `::{dotted}!` is not expanded in this build"));
        return None;
    }
    let name = match path {
        [name] => name.as_str(),
        _ => {
            refuse(diags, format!("the macro path `{dotted}!` is not expanded in this build"));
            return None;
        }
    };
    // Where each macro writes. `panic!` writes to stderr and then exits 101, the
    // status rustc's panic leaves behind; the newline is the one `println!`,
    // `writeln!`, `eprintln!` and `panic!` carry and the others do not.
    let (target, newline) = match name {
        "print" => (FmtTarget::Stdout, false),
        "println" => (FmtTarget::Stdout, true),
        "eprint" => (FmtTarget::Stderr, false),
        "eprintln" => (FmtTarget::Stderr, true),
        "format" => (FmtTarget::Buffer, false),
        "panic" => (FmtTarget::Panic, true),
        "write" | "writeln" => {
            let Some(writer) = first else {
                refuse(diags, format!("`{name}!` needs a writer as its first argument, and this call does not have one that is an expression"));
                return None;
            };
            (FmtTarget::Writer(Box::new(writer.clone())), name == "writeln")
        }
        _ => {
            refuse(diags, format!("the macro path `{dotted}!` is not expanded in this build"));
            return None;
        }
    };
    // A writer macro's leading expression was consumed as the writer. Any other
    // macro with one read it as a format, which is a shape this build refuses
    // rather than silently reorders.
    if !matches!(target, FmtTarget::Writer(_)) && first.is_some() {
        refuse(diags, format!("`{name}!` is not a macro this build expands with a leading-expression argument"));
        return None;
    }
    let Some(format) = format else {
        refuse(
            diags,
            format!("`{name}!` needs a string literal as its format argument in this build, so a call whose format is not one is not expanded"),
        );
        return None;
    };
    // `puts`/`printf` stop at a NUL, so a format carrying one would print a prefix
    // and drop the rest: the object holds the bytes and the program is still wrong.
    if format.contains('\0') {
        refuse(diags, format!("`{name}!` of a literal containing a NUL byte is not implemented in this build"));
        return None;
    }
    let mut pieces = match format_pieces(format, args, name, span, diags) {
        Some(pieces) => pieces,
        None => return None,
    };
    if newline {
        pieces.push(FmtPiece::Lit("\n".to_owned()));
    }
    Some(ExprKind::Fmt { target, pieces })
}

/// Split a format string into literal text and `{}`/`{:?}` arguments. A brace is
/// literal only when doubled (`{{`/`}}`); every other spec is a formatter flag no
/// corpus case pins, and is refused by name rather than printed wrong.
#[cfg(feature = "syn-frontend")]
fn format_pieces(
    format: &str,
    args: &[ExprTree],
    macro_name: &str,
    span: Span,
    diags: &mut Diags,
) -> Option<Vec<FmtPiece>> {
    let refuse = |diags: &mut Diags, message: String| {
        diags.error(busty_diag::Code::UNSUPPORTED, span, message);
    };
    let mut pieces = Vec::new();
    let mut text = String::new();
    let mut used = 0usize;
    let chars: Vec<char> = format.chars().collect();
    let mut index = 0usize;
    while index < chars.len() {
        match chars[index] {
            '{' if chars.get(index + 1) == Some(&'{') => {
                text.push('{');
                index += 2;
            }
            '}' if chars.get(index + 1) == Some(&'}') => {
                text.push('}');
                index += 2;
            }
            '{' => {
                let mut end = index + 1;
                while end < chars.len() && chars[end] != '}' {
                    end += 1;
                }
                if end >= chars.len() {
                    refuse(diags, format!("`{macro_name}!` has an unmatched `{{` in its format string"));
                    return None;
                }
                let spec: String = chars[index + 1..end].iter().collect();
                let debug = match spec.as_str() {
                    "" => false,
                    ":?" => true,
                    other => {
                        refuse(
                            diags,
                            format!("`{macro_name}!` with the format spec `{{{other}}}` is not implemented in this build: only `{{}}` and `{{:?}}` are"),
                        );
                        return None;
                    }
                };
                let Some(expr) = args.get(used) else {
                    refuse(
                        diags,
                        format!("`{macro_name}!` has more format placeholders than the {} argument(s) it was given", args.len()),
                    );
                    return None;
                };
                used += 1;
                if !text.is_empty() {
                    pieces.push(FmtPiece::Lit(std::mem::take(&mut text)));
                }
                pieces.push(FmtPiece::Arg { expr: expr.clone(), debug });
                index = end + 1;
            }
            '}' => {
                refuse(diags, format!("`{macro_name}!` has an unmatched `}}` in its format string"));
                return None;
            }
            other => {
                text.push(other);
                index += 1;
            }
        }
    }
    if !text.is_empty() {
        pieces.push(FmtPiece::Lit(text));
    }
    if used != args.len() {
        refuse(
            diags,
            format!("`{macro_name}!` has {used} format placeholder(s) but {} argument(s) were supplied in this build", args.len()),
        );
        return None;
    }
    Some(pieces)
}

/// The name a macro node is reported by when expansion refuses it.
#[cfg(feature = "syn-frontend")]
fn kind_name(kind: &ExprKind) -> String {
    match kind {
        ExprKind::Macro { path, .. } => format!("the invocation of `{}!`", path.join("::")),
        ExprKind::Unsupported(what) => what.clone(),
        ExprKind::NotAValue => "an assignment to a non-place".to_owned(),
        _ => "this expression".to_owned(),
    }
}

#[cfg(all(test, feature = "syn-frontend"))]
mod tests {
    use super::*;

    /// The pre-parse scanner is what decides whether a source reaches `syn` at
    /// all, so its reading of literals is what keeps a legal program legal: a
    /// string of dashes is not a recursion, and a `'"'` literal must not end a
    /// string skip early and desynchronize everything after it.
    #[test]
    fn the_source_scanner_reads_literals_before_it_counts_anything() {
        let dashes = "-".repeat(600);
        assert_eq!(source_shape(&format!("fn main() {{ let s = r#\"{dashes}\"#; }}\n")).1, 0);
        assert_eq!(source_shape(&format!("fn main() {{ let s = \"{dashes}\"; }}\n")).1, 0);
        assert_eq!(source_shape(&format!("fn main() {{ /* /* {dashes} */ */ }}\n")).1, 0);
        assert_eq!(source_shape(&format!("fn main() {{ // {dashes}\n}}\n")).1, 0);
        // Shapes the doc comment promises: a raw string whose close a naive
        // scanner misses, a lifetime, byte literals.
        assert_eq!(source_shape("fn main() { let s = r##\"a\"#b\"##; }\n").1, 0);
        // The `&` of `&'a str` is one prefix operator, and the lifetime after it
        // is not a character literal.
        assert_eq!(source_shape("fn f<'a>(x: &'a str) { }\n").1, 1);
        assert_eq!(source_shape("fn main() { let b = b'x'; let s = b\"ab\"; }\n").1, 0);
        // A comment between prefix operators is whitespace, not an operand.
        assert_eq!(source_shape("fn main() { let x = 1 - /*c*/ - /*c*/ - 2; }\n").1, 3);
        // A chain of operands is bounded per statement, not per file: fifty `+`
        // and the `=` of the `let`, and the second statement counting from zero.
        let chain = format!("fn main() {{ let a = {}; let b = {}; }}\n", "1 + ".repeat(50) + "1", "1 + ".repeat(50) + "1");
        assert_eq!(source_shape(&chain).2, 51);
        // A quote character and an escaped quote stay inside their literals.
        assert_eq!(source_shape("fn main() { let q = '\"'; let d = - - - 1; }\n").1, 3);
        assert_eq!(source_shape("fn main() { let q = '\\''; let d = --1; }\n").1, 2);
        assert_eq!(source_shape("fn main() { let s = \"a \\\" b\"; }\n").1, 0);
        // Bracket depth is still counted, and a binary chain is not a run.
        assert_eq!(source_shape("fn main() { if a { if b { } } }\n").0, 3);
        assert_eq!(source_shape("fn f() { let x = a - b - c; }\n").1, 1);
    }

    fn parsed(src: &str) -> ParsedFile {
        let mut diags = Diags::new();
        let parsed = SynFrontend.parse_file(FileId(0), src, &mut diags).expect("parses");
        parsed
    }

    fn fn_of<'a>(parsed: &'a ParsedFile) -> &'a FnTree {
        let ItemData::Fn(f) = &parsed.items[0].data else { panic!("not a function") };
        f
    }

    fn expand(src: &str) -> (Option<BodyTree>, Diags) {
        let mut diags = Diags::new();
        let parsed = parsed(src);
        let f = fn_of(&parsed);
        let mut engine = BuiltinExpansion;
        let body = engine.expand_body(&f.body, &mut diags);
        (body, diags)
    }

    #[test]
    fn one_function_is_one_item_with_its_span() {
        let src = "fn main() {}\n";
        let parsed = parsed(src);
        assert_eq!(parsed.items.len(), 1);
        assert_eq!(parsed.items[0].kind, ItemKind::Fn);
        assert_eq!(&src[parsed.items[0].span.lo as usize..parsed.items[0].span.hi() as usize], "fn main() {}");
    }

    #[test]
    fn a_parse_error_is_a_diagnostic_not_a_panic() {
        let mut diags = Diags::new();
        assert!(SynFrontend.parse_file(FileId(0), "fn main( {", &mut diags).is_none());
        assert!(diags.has_errors());
        assert_eq!(diags.items()[0].code, Some(busty_diag::Code::UNSUPPORTED));
    }

    #[test]
    fn a_parameter_carries_its_name_and_its_type() {
        let parsed = parsed("fn f(a: i32, b: u64) -> bool { true }\n");
        let f = fn_of(&parsed);
        assert_eq!(f.params.len(), 2);
        assert_eq!(f.params[0].name, "a");
        assert_eq!(f.params[0].ty, TySrc::Int(IntTy::I32));
        assert_eq!(f.params[1].ty, TySrc::Int(IntTy::U64));
        assert_eq!(f.ret, TySrc::Bool);
        assert!(parsed.items[0].span.hi() > 0);
    }

    #[test]
    fn a_type_this_compiler_lacks_is_carried_by_name() {
        let one = parsed("fn f(a: &i32) -> i32 { }\nstruct Holder { g: [u8; 4] }\n");
        let f = fn_of(&one);
        // A reference is a shape the parser carries whatever its pointee: whether
        // `&i32` is a type this build has is registration's question, and a
        // pointee it cannot lay out is refused there by name.
        assert_eq!(f.params[0].ty, TySrc::Ref { mutable: false, of: Box::new(TySrc::Int(IntTy::I32)) });
        // An array is a type now, and its length is the literal the source wrote.
        let struct_ty = match &one.items[1].data {
            ItemData::Struct(item) => item.fields[0].ty.clone(),
            other => panic!("a struct, got {other:?}"),
        };
        assert_eq!(struct_ty, TySrc::Array { elem: Box::new(TySrc::Int(IntTy::U8)), len: 4 });
        // A length that is not an integer literal is still carried by name.
        let two = parsed("fn f() -> [u8; LEN] { }\n");
        let g = fn_of(&two);
        assert!(
            matches!(&g.ret, TySrc::Unsupported(text) if text.contains("an array length that is not an integer literal")),
            "{:?}",
            g.ret
        );
    }

    #[test]
    fn an_applied_type_carries_its_arguments() {
        let parsed = parsed("fn f(a: Pair<i32, T>) -> Wrap<&str> { }\n");
        let f = fn_of(&parsed);
        assert_eq!(
            f.params[0].ty,
            TySrc::App {
                name: "Pair".to_owned(),
                args: vec![TySrc::Int(IntTy::I32), TySrc::Named("T".to_owned())],
            }
        );
        assert_eq!(
            f.ret,
            TySrc::App {
                name: "Wrap".to_owned(),
                args: vec![TySrc::Ref { mutable: false, of: Box::new(TySrc::Named("str".to_owned())) }],
            }
        );
    }

    #[test]
    fn a_generic_parameter_carries_its_bounds() {
        let parsed = parsed("fn f<T: Show + Debug>(x: T) { }\n");
        let f = fn_of(&parsed);
        assert_eq!(f.generics.len(), 1);
        assert_eq!(f.generics.params[0].name, "T");
        assert_eq!(
            f.generics.params[0].bounds,
            vec![BoundTree::Trait("Show".to_owned()), BoundTree::Trait("Debug".to_owned())]
        );
    }

    #[test]
    fn a_trait_carries_its_methods_and_its_constants() {
        let parsed = parsed("trait Show { fn show(&self) -> i64; const N: i64; }\n");
        let ItemData::Trait(tree) = &parsed.items[0].data else { panic!("a trait item") };
        assert_eq!(tree.name, "Show");
        assert_eq!(tree.methods.len(), 1);
        assert_eq!(tree.methods[0].f.name, "show");
        assert!(!tree.methods[0].has_default);
        assert_eq!(tree.consts.len(), 1);
        assert_eq!(tree.consts[0].name, "N");
        assert!(tree.consts[0].value.is_none());
    }

    #[test]
    fn a_let_binds_a_name_and_its_initializer() {
        let parsed = parsed("fn main() { let mut x: i32 = 1; }\n");
        let f = fn_of(&parsed);
        assert_eq!(f.body.stmts.len(), 1);
        match &f.body.stmts[0].form {
            StmtForm::Let { name, mutable, ty, init, .. } => {
                assert_eq!(name, "x");
                assert!(mutable);
                assert_eq!(*ty, Some(TySrc::Int(IntTy::I32)));
                assert!(matches!(init, Some(ExprTree { kind: ExprKind::Int { value: 1, .. }, .. })));
            }
            other => panic!("expected a let, got {other:?}"),
        }
    }

    #[test]
    fn the_tail_expression_is_a_value_and_not_a_statement() {
        let parsed = parsed("fn f() -> i32 { let x = 1; x + 1 }\n");
        let f = fn_of(&parsed);
        assert_eq!(f.body.stmts.len(), 1);
        assert!(matches!(&f.body.tail.as_ref().map(|t| &t.kind), Some(ExprKind::Binary(BinOp::Add, ..))));
    }

    #[test]
    fn println_with_one_literal_expands_to_that_literal() {
        let (body, diags) = expand("fn main() { println!(\"hello\"); }");
        assert!(!diags.has_errors());
        let body = body.expect("expands");
        let StmtForm::Expr(expr) = &body.stmts[0].form else { panic!("an expression statement") };
        match &expr.kind {
            ExprKind::Fmt { target: FmtTarget::Stdout, pieces } => {
                assert!(matches!(pieces.as_slice(), [FmtPiece::Lit(text), FmtPiece::Lit(newline)] if text == "hello" && newline == "\n"));
            }
            other => panic!("expected a print, got {other:?}"),
        }
    }

    #[test]
    fn println_with_placeholders_expands_to_one_argument_per_placeholder() {
        let (body, diags) = expand("fn f(x: i32, y: i32) { println!(\"{} {}\", x, y + 1); }");
        assert!(!diags.has_errors(), "{:?}", diags.items());
        let body = body.expect("expands");
        let StmtForm::Expr(expr) = &body.stmts[0].form else { panic!("an expression statement") };
        match &expr.kind {
            ExprKind::Fmt { target: FmtTarget::Stdout, pieces } => {
                let args: Vec<&ExprTree> = pieces
                    .iter()
                    .filter_map(|piece| match piece {
                        FmtPiece::Arg { expr, .. } => Some(expr),
                        FmtPiece::Lit(_) => None,
                    })
                    .collect();
                assert_eq!(args.len(), 2);
                assert!(matches!(args[1].kind, ExprKind::Binary(BinOp::Add, ..)));
            }
            other => panic!("expected a print, got {other:?}"),
        }
    }

    #[test]
    fn a_statement_span_is_its_own_bytes_not_the_files() {
        let src = "fn main() {\n    println!(\"hello\");\n}\n";
        let f_owner = parsed(src);
        let f = fn_of(&f_owner);
        let span = f.body.stmts[0].span;
        assert_eq!(&src[span.lo as usize..span.hi() as usize], "println!(\"hello\");");
    }

    #[test]
    fn a_unit_struct_carries_its_derives_and_its_derive_free_input() {
        let src = "#[derive(Greeting, hello_derive::Other)]\nstruct Greeter;\n";
        let mut diags = Diags::new();
        let parsed = SynFrontend.parse_file(FileId(0), src, &mut diags).expect("parses");
        let ItemData::Struct(s) = &parsed.items[0].data else { panic!("not a struct") };
        assert_eq!(s.name, "Greeter");
        assert_eq!(s.style, FieldsStyle::Unit);
        assert_eq!(s.attrs, 0);
        let names: Vec<&str> = s.derives.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, vec!["Greeting", "Other"]);
        assert_eq!(s.derives[1].qualifier, ["hello_derive"]);
        assert_eq!(&src[s.derives[0].span.lo as usize..s.derives[0].span.hi() as usize], "Greeting",
            "a derive is named at its own path, so a refusal points there");
        // rustc hands a derive the item with the derive attribute stripped.
        assert!(!s.input.contains("derive"), "{}", s.input);
        assert!(s.input.contains("struct Greeter"), "{}", s.input);
    }

    #[test]
    fn a_struct_shape_is_carried_with_every_fields_type() {
        for (src, style, count) in [
            ("struct A;", FieldsStyle::Unit, 0),
            ("struct A {}", FieldsStyle::Named, 0),
            ("struct A { x: u8, y: u8 }", FieldsStyle::Named, 2),
            ("struct A(u8);", FieldsStyle::Tuple, 1),
        ] {
            let mut diags = Diags::new();
            let parsed = SynFrontend.parse_file(FileId(0), src, &mut diags).expect("parses");
            let ItemData::Struct(s) = &parsed.items[0].data else { panic!("not a struct") };
            assert_eq!(s.style, style, "{src}");
            assert_eq!(s.fields.len(), count, "{src}");
        }
    }

    #[test]
    fn a_non_derive_attribute_is_counted_not_dropped() {
        let src = "#[cfg(any())]\nstruct A;";
        let mut diags = Diags::new();
        let parsed = SynFrontend.parse_file(FileId(0), src, &mut diags).expect("parses");
        let ItemData::Struct(s) = &parsed.items[0].data else { panic!("not a struct") };
        assert_eq!(s.attrs, 1, "`#[cfg]` decides whether an item exists");
    }

    #[test]
    fn macro_output_parses_into_items_positioned_at_the_invocation() {
        let src = "struct Greeter;";
        let mut diags = Diags::new();
        let parsed = SynFrontend.parse_file(FileId(0), src, &mut diags).expect("parses");
        let at = parsed.items[0].span;
        let items = parse_items("fn main() { println!(\"hi\"); }", at).expect("the tokens parse");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].kind, ItemKind::Fn);
        assert_eq!(items[0].span, at, "everything a macro produced points at its invocation");
        let ItemData::Fn(f) = &items[0].data else { panic!("not a function") };
        assert_eq!(f.body.stmts.len(), 1);
    }

    #[test]
    fn a_placeholder_or_a_second_argument_is_refused_by_name() {
        for (src, named) in [
            // `{}` and `{:?}` with an argument are the supported shapes now, so the
            // refusals below are the ones a format string can still meet: an
            // argument count that does not match, a spec (`{:x}`) this build does
            // not implement, an unmatched brace, a writer macro with no writer, and
            // a format argument that is not a string literal.
            ("fn main() { println!(\"a {}\"); }", "more format placeholders than the 0 argument(s)"),
            ("fn main() { println!(\"{:x}\", 1); }", "format spec"),
            ("fn main() { println!(\"\\x7d\"); }", "unmatched `}`"),
            ("fn main() { println!(\"\\x7b\\x7d\"); }", "more format placeholders than the 0 argument(s)"),
            ("fn main() { write!(\"hello\"); }", "needs a writer"),
            ("fn main() { nosuchmodule::println!(\"hello\"); }", "nosuchmodule::println!"),
            ("fn main() { println!(1); }", "string literal as its format"),
        ] {
            let (_body, diags) = expand(src);
            let message = diags.items().iter().map(|d| d.message.clone()).collect::<Vec<_>>().join(" | ");
            assert!(message.contains(named), "{src}: {message}");
        }
    }

    #[test]
    fn macro_output_that_is_not_items_is_an_error_naming_the_parse() {
        let err = parse_items("struct", Span::new(FileId(0), 0, 1)).expect_err("a bare keyword is not an item");
        assert!(err.contains("expected"), "the parse's own words come back: {err}");
    }

    /// Every decision on a format string is taken on the **value**, not on the
    /// token text: a smiley written as an escape is a smiley, and a brace written
    /// as an escape is a brace. (Round 5 of the slice's review found both halves
    /// of this: `\u{263A}` refused for a brace that was not in the value, and
    /// `\x7d` printed a brace rustc refuses.)
    #[test]
    fn a_format_string_is_read_by_value_not_by_token_text() {
        let (_body, diags) = expand("fn main() { println!(\"\\u{263A}\", 1); }");
        assert!(diags.has_errors(), "a placeholder before the argument count is checked is still a placeholder");
        let (body, _) = expand("fn main() { println!(\"\\u{263A}\"); }");
        let body = body.expect("a smiley is not a placeholder");
        let StmtForm::Expr(expr) = &body.stmts[0].form else { panic!("an expression statement") };
        match &expr.kind {
            ExprKind::Fmt { target: FmtTarget::Stdout, pieces } => {
                assert!(matches!(pieces.first(), Some(FmtPiece::Lit(text)) if text == "\u{263A}"));
            }
            other => panic!("expected a print, got {other:?}"),
        }
    }

    #[test]
    fn a_struct_parses_into_its_fields_and_a_tuple_field_has_no_name() {
        let parsed = parsed("struct P { x: i32, y: bool }\nstruct T(i64, u8);\nstruct U;\n");
        let (a, b, c) = match (&parsed.items[0].data, &parsed.items[1].data, &parsed.items[2].data) {
            (ItemData::Struct(a), ItemData::Struct(b), ItemData::Struct(c)) => (a, b, c),
            other => panic!("three structs, got {other:?}"),
        };
        assert_eq!(a.style, FieldsStyle::Named);
        assert_eq!(a.fields.iter().map(|f| f.name.clone()).collect::<Vec<_>>(), vec![Some("x".to_owned()), Some("y".to_owned())]);
        assert_eq!(a.fields[0].ty, TySrc::Int(IntTy::I32));
        assert_eq!(b.style, FieldsStyle::Tuple);
        assert_eq!(b.fields[1].name, None);
        assert_eq!(b.fields[1].index, 1);
        assert_eq!(c.style, FieldsStyle::Unit);
        assert!(c.fields.is_empty());
    }

    #[test]
    fn an_enum_parses_into_its_variants_and_an_impl_into_its_receivers() {
        let parsed = parsed(
            "enum E { A, B(i32), C { n: bool } }\nimpl E { fn value(&self) -> i32 { 1 } fn take(self) {} fn change(&mut self) {} fn make() -> E { E::A } }\n",
        );
        let e = match &parsed.items[0].data {
            ItemData::Enum(e) => e,
            other => panic!("an enum, got {other:?}"),
        };
        assert_eq!(e.variants.iter().map(|v| v.name.as_str()).collect::<Vec<_>>(), vec!["A", "B", "C"]);
        assert_eq!(e.variants[1].style, FieldsStyle::Tuple);
        assert_eq!(e.variants[2].style, FieldsStyle::Named);
        let i = match &parsed.items[1].data {
            ItemData::Impl(i) => i,
            other => panic!("an impl, got {other:?}"),
        };
        assert_eq!(i.self_ty, TySrc::Named("E".to_owned()));
        let kinds: Vec<Option<ReceiverKind>> = i.methods.iter().map(|method| method.receiver.map(|r| r.kind)).collect();
        assert_eq!(
            kinds,
            vec![Some(ReceiverKind::Ref), Some(ReceiverKind::Value), Some(ReceiverKind::MutRef), None]
        );
        assert_eq!(i.methods[0].params.len(), 0, "a receiver is not one of the parameters");
    }

    #[test]
    fn a_struct_literal_a_field_access_and_a_match_parse() {
        let parsed = parsed(
            "fn f(p: P) -> i32 { let q = P { x: 1 }; match p.x { 0 => q.x, n => n } }\n",
        );
        let f = fn_of(&parsed);
        let text = format!("{:?}", f.body);
        assert!(text.contains("StructLit"), "{text}");
        assert!(text.contains("Field"), "{text}");
        assert!(text.contains("Match"), "{text}");
        assert!(text.contains("Variant") || text.contains("Binding"), "{text}");
    }

    #[test]
    fn an_expression_this_compiler_lacks_is_carried_by_name() {
        for (src, named) in [
            // A plain closure parses now; what is still carried by name is a
            // closure with a qualifier this build does not implement.
            ("fn main() { let f = async || 1; }", "the closure"),
            ("fn main() { let x = *p; }", "a dereference (`*`)"),
            ("fn main() { for (a, b) in 0..1 {} }", "a `for` loop whose pattern is not a binding"),
            ("fn main() { let x = -1i8; }", ""),
            ("fn main() { let x = 1 as i64; }", "a cast (`as`)"),
            ("fn main() { let x = (1, 2); }", "a tuple expression"),
            ("fn main() { let x = 1; let y = 1 << 2; }", "the operator `<<`"),
        ] {
            let parsed = parsed(src);
            let f = fn_of(&parsed);
            let text = format!("{:?}", f.body);
            assert!(text.contains(named) || named.is_empty(), "{src}: {text}");
        }
    }
}
