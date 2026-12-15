//! Name resolution's first pass: every item registered, every signature built,
//! before a single body is looked at.
//!
//! This is the pass that makes a call to an item written *below* the caller, and
//! a recursive call, ordinary: [`Resolution`] holds a [`FnSig`] per function, and
//! the type checker reads it instead of walking the crate again. It is also the
//! crate-wide structure the budget prices (the module tree and def map, 2.0 MiB
//! at 1,000,000 lines, judgement) and the one place a *signature* this compiler
//! cannot represent is refused — by name, with a code, before any body runs.
//!
//! The same pass owns the other crate-wide tables this layer's constructs need,
//! and they are all keyed by def for the same reason the signature table is:
//!
//! - **the ADTs** (`struct`/`enum`), with their resolved field types, their
//!   variants, and their layout. The layout is computed here because it is the one
//!   shape the type checker, MIR and codegen all project through: a field's
//!   position cannot be one thing in a check and another in an object.
//! - **the methods and associated functions**, inherent and through a trait,
//!   keyed by their self type, because `Point::new` and `p.area()` both resolve
//!   through the type and never through a crate-wide bare name.
//! - **the traits** a bound may name, and **the impls** that satisfy one.
//! - **the instantiations** a generic item has been asked for.
//!
//! ## Generic items and instantiations
//!
//! A generic item is registered as a *template*: its parameter types are
//! [`Ty::Param`] values, by position in the item's parameter list. Instantiating a
//! template with a tuple of concrete types appends one new def per tuple to the
//! store — a clone whose signature, fields and layout have the parameters
//! substituted — so everything downstream of this pass (the checker's bodies, MIR,
//! codegen, symbols) keeps seeing concrete types and unique defs, and nothing
//! there has to know that a generic exists. Templates are never emitted: the
//! driver only checks the clones, and a template with no call site produces no
//! code, exactly as rustc leaves an unused generic unmonomorphised.
//!
//! A type that contains itself with no indirection has no size, and rustc refuses
//! it as `E0072`. So does this pass, at the declaration, before a layout could
//! become an infinite walk.

use std::collections::HashMap;

mod const_data;
mod const_fn;
pub use const_fn::{ConstFn, ConstFns};

mod shipped;
pub use shipped::{
    Builtins, arch_intrinsic_message, arch_missing, builtin_trait, builtin_trait_alternatives,
    builtin_trait_module, builtin_trait_required, trait_provided_members,
};
use shipped::{
    arch_intrinsic, locate_builtins, mark_floor, materialisable_builtin_bound, mirror_floor_items,
    not_built_reason, prelude_trait_name, push_floor_module, register_floor, trait_member_signature,
};

use busty_diag::{Code, Diags};
use busty_meta::MetaIndex;
use busty_span::{FileId, Footprint, Span};
use busty_store::{
    BuiltinAdt, BuiltinKind,
    def_kind, AdtDef, AdtKind, AdtLayout, CallKind, DefId, DefRow, ElemTy, FieldDef, FieldVis, FloatTy, FnSig,
    ImplRow, IntTy, Store, StrId, Ty,
    TyData, TyId, TyKind, VariantDef, VariantLayout,
};
use busty_syntax::{
    BoundTree, ConstTree, DynBound, EnumTree, ExprKind, ExprTree, FieldsStyle, FnTree, ImplTree, ItemData, ItemTree,
    ModTree, ParsedFile, ReceiverKind, StructTree, TraitTree, TySrc, TypeAliasTree, UseLeaf, Vis,
};

/// The dependencies this compilation can name, in `--extern` order: the name
/// the build addresses each one by, and its decoded image.
///
/// The name is `--extern`'s own, not the image's: `--extern other=libdep.rlib`
/// renames the crate for this build, exactly as rustc does, and a path resolves
/// through the name the build wrote.
#[derive(Default)]
pub struct Externs {
    pub crates: Vec<(String, MetaIndex)>,
}

/// One module of the tree. The crate root is [`CRATE_ROOT`]; every other module
/// is named by a `mod` item and has a def.
pub type ModuleId = u32;

/// The crate root's module id.
pub const CRATE_ROOT: ModuleId = 0;

/// A name bound in a module, in one namespace.
pub struct Name {
    pub name: StrId,
    pub def: DefId,
    pub vis: Vis,
    /// Whether a `use` bound it, which is what decides between `E0255` (an item
    /// and an import under one name) and `E0252` (two imports under one name).
    pub imported: bool,
    /// The item whose body declared this one, for a name a block declares: rustc
    /// gives a block's items the block's scope, so `helper` inside one function is
    /// no name another function can see and no clash with the `helper` next door.
    /// `None` for an item of the module itself.
    pub owner: Option<DefId>,
}

/// A submodule, by the name its parent holds it under.
pub struct Child {
    pub name: StrId,
    pub module: ModuleId,
    pub vis: Vis,
    pub imported: bool,
}

/// One module: the names declared in it, the modules under it, and the `use`
/// declarations written in it.
pub struct Module {
    /// The def of the `mod` item that created this module; `None` for the root.
    pub def: Option<DefId>,
    pub parent: Option<ModuleId>,
    pub name: String,
    /// The value namespace: functions, unit structs, and what `use` brings in.
    pub values: Vec<Name>,
    /// The type namespace: structs, enums, and what `use` brings in.
    pub types: Vec<Name>,
    /// The modules declared here, and module names a `use` bound.
    pub children: Vec<Child>,
    /// The `use` leaves written here, kept until every name in the crate exists
    /// and then resolved into the three lists above.
    imports: Vec<Import>,
    /// The `use path::*` declarations written here. A glob names a set rather
    /// than a name, so it is not resolved into the lists above ad hoc: the
    /// sources are recorded and the names they bring are written once every
    /// explicit binding in the crate exists, which is what makes an explicit
    /// `use` and a local item shadow a glob.
    globs: Vec<Glob>,
}

/// One `use path::*` in a module.
#[derive(Clone)]
pub struct Glob {
    pub source: GlobSource,
    /// The visibility the glob itself was written with: a name it brings is at
    /// most this visible *and* at most as visible as the item it names.
    pub vis: Vis,
    pub span: Span,
}

/// What a glob names: a module whose public items it brings in, or an enum
/// whose variants it brings in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GlobSource {
    Module(ModuleId),
    Enum(DefId),
}

/// One name a glob brings into scope.
#[derive(Clone, Debug)]
pub struct GlobEntry {
    pub name: String,
    /// The submodule of that name, when the source has one.
    pub module: Option<ModuleId>,
    /// The items of that name, in the type and value namespaces: `struct x` and
    /// `fn x` are two declarations one glob brings together.
    pub defs: Vec<DefId>,
    /// The enum and variant index, when the source is an enum.
    pub variant: Option<(DefId, u32)>,
    /// How visible the name is in the source module, before the glob's own
    /// visibility narrows it.
    pub vis: Vis,
}

/// One module of the crate, in the order the tree was walked.
#[derive(Default)]
pub struct ModuleTree {
    pub modules: Vec<Module>,
}

impl ModuleTree {
    fn get(&self, id: ModuleId) -> Option<&Module> {
        self.modules.get(id as usize)
    }

    /// Whether `maybe_ancestor` is `module` or one of its ancestors: the rule a
    /// private name is readable by, because rustc lets a module's descendants see
    /// everything the module itself can see.
    fn is_ancestor(&self, maybe_ancestor: ModuleId, module: ModuleId) -> bool {
        let mut cursor = Some(module);
        while let Some(id) = cursor {
            if id == maybe_ancestor {
                return true;
            }
            cursor = self.get(id).and_then(|m| m.parent);
        }
        false
    }
}

struct Import {
    vis: Vis,
    leaf: UseLeaf,
}

/// What a path names: a module, or an item in one.
#[derive(Clone, Debug)]
pub struct Target {
    /// The module of that name, when the path named one.
    pub module: Option<ModuleId>,
    /// Every item of that name the path reached, in the type and value namespaces:
    /// `struct x` beside `fn x` is two declarations, and one `use` binds both.
    pub defs: Vec<DefId>,
    /// The enum and variant index, when the path named a variant. A variant is
    /// not an item and has no def of its own, so a `use` of one binds here rather
    /// than in `defs`.
    pub variants: Vec<(DefId, u32)>,
}

/// The namespace a final path segment is looked up in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Namespace {
    Value,
    Type,
}

/// How far a chain of `use` re-exports is followed before this build says the chain
/// is longer than it follows. Reported as a limit rather than as "unresolved
/// import", which would claim rustc refuses a program it accepts.
const ALIAS_DEPTH_LIMIT: usize = 8;

/// The answer a walk over one module's macro re-exports gives.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum AliasWalk {
    Found,
    Absent,
    TooDeep,
}

/// Why a path did not resolve, in rustc's code and rustc's words. The caller
/// decides whether to print it: a type checker that is trying a struct literal
/// against a type path wants to try the variant reading before saying anything.
#[derive(Clone, Debug)]
pub struct PathError {
    pub code: Code,
    pub message: String,
}

/// One generic parameter: its name, the traits it must satisfy, the callable
/// signature a `Fn`/`FnMut`/`FnOnce` bound gives it, and the span a refusal about
/// it points at.
#[derive(Clone, Debug)]
pub struct GenericParam {
    pub name: String,
    pub bounds: Vec<DefId>,
    /// The marker bounds written on the parameter (`Copy`, `Send`, `Sync`,
    /// `Sized`, `Unpin`), by name. Nothing checks them at a call, where they are
    /// accepted as no restriction; coherence does see them, because an impl
    /// `impl<T: Copy> Show for T` covers fewer types than one that writes no
    /// bound, and reading the two as the same reported an `E0119` rustc does not.
    pub markers: Vec<String>,
    /// `F: Fn(i64) -> i64`: which call trait, and the signature it must have. A
    /// closure satisfies it when its own kind is at least as strong and its
    /// signature is the same; nothing else in this build does.
    pub call: Option<CallBound>,
    /// `I: IntoIterator<Item = Comparator>`: what the bound asks of an associated
    /// type of the instantiation. Carried so a call settles it against the impl's
    /// own binding, and refused by name where nothing can answer it.
    pub assoc: Vec<AssocBound>,
    /// `C: Carrier<K>`: the type arguments a bound wrote on a trait that takes
    /// them, by trait def. The def itself is in `bounds` — a bound is a promise
    /// about the trait either way — and this is what tells `Carrier<u8>` from
    /// `Carrier<i64>` when a call asks whether a type satisfies it. A trait may be
    /// bounded twice at two argument lists, so this is a list and not a map.
    pub applied: Vec<(DefId, Vec<Ty>)>,
    /// The traits this parameter is bound to by a higher-ranked binder:
    /// `T: for<'de> Deserialize<'de>`. The definition is in `bounds` like every
    /// other — an erased bound is the trait — and this is the promise the binder
    /// adds: the impl that answers must hold for *every* lifetime, not for one.
    pub higher_ranked: Vec<DefId>,
    /// `const N: usize`: a parameter that stands for a *value*. It occupies an
    /// argument position like a type parameter — `Cell<T, 3>` names it in that
    /// list — and an argument there is a constant rather than a type.
    pub is_const: bool,
    /// The type a const parameter was declared with, resolved: a body's read
    /// of the parameter (`VALUE` in `AArch64Mem<const VALUE: u64>::get`) is a
    /// value of this type. `None` for a type parameter, and for a const
    /// parameter whose declared type this build does not read as a `Ty`.
    pub const_ty: Option<Ty>,
    /// `trait Add<Rhs = Self>`: the type this position takes when a use writes
    /// none, resolved in the trait's own parameter scope (`Self` is parameter 0,
    /// so the default itself is a `Ty::Param`). A trait's parameters are the
    /// only ones that may carry one.
    pub default: Option<Ty>,
    /// `where &'a T: IntoIterator`, `where I::Item: Pair`: a bound whose subject
    /// is a type *built from* this parameter rather than the parameter itself.
    /// The subject is resolved where the clause is written, and each
    /// instantiation judges it — the point a bound on the parameter is judged,
    /// which is where rustc finds `&u8` is not an iterator.
    pub subject: Vec<SubjectBound>,
    pub span: Span,
}

/// One predicate of a `where` clause whose subject is not a parameter: the type
/// it constrains, as the item's own parameters spell it, and the traits it asks
/// of that type.
#[derive(Clone, Debug)]
pub struct SubjectBound {
    /// The subject, resolved in the item's parameter space: `Ty::ParamRef { .. }`
    /// for `&'a T`, a projection for `I::Item`.
    pub ty: Ty,
    /// What the clause asks of it, in `GenericParam::bounds`' own shape.
    pub bounds: Vec<DefId>,
    /// The argument list each bound was written at (`C: Carrier<K>`).
    pub applied: Vec<(DefId, Vec<Ty>)>,
    /// What a bound pins on an associated type of the subject: `where I::Item:
    /// Pair<Key = u8>` asks `Key` to be `u8` at every instantiation. Carried in
    /// `GenericParam::assoc`' own shape and judged by the same arm, because it is
    /// the same question — only the carrier of the bound differs.
    pub assoc: Vec<AssocBound>,
    pub span: Span,
}

/// One associated type a bound pins: `I: IntoIterator<Item = Comparator>` asks the
/// instantiation's `Item` to be `Comparator`.
#[derive(Clone, Debug, PartialEq)]
pub struct AssocBound {
    pub trait_def: DefId,
    pub name: String,
    pub ty: Ty,
}

/// One bound an opaque `impl Trait` return type was written with, resolved:
/// the trait, any type arguments it was applied to (`Into<U>`), and any
/// associated bindings it carried (`Iterator<Item = u8>`). The checker
/// validates the concrete tail type against each when the opaque settles.
#[derive(Clone, Debug)]
pub struct OpaqueBound {
    pub trait_def: DefId,
    pub assoc: Vec<(String, Ty)>,
    pub args: Vec<Ty>,
    /// `impl Fn(i64) -> i64`: the call trait and signature the concrete
    /// closure must answer. `trait_def` is unused (0) on such a bound.
    pub call: Option<CallBound>,
}

/// One opaque `impl Trait` return type: the item that declares it, the
/// bounds it was written with, where it was written (the settle check
/// reports there), and the concrete type its body's tail settled it to.
#[derive(Clone, Debug)]
pub struct OpaqueInfo {
    pub owner: DefId,
    pub bounds: Vec<OpaqueBound>,
    pub span: Span,
    pub settled: Option<Ty>,
}

/// A call-trait bound as a signature: `Fn(u8) -> u8` is `Fn` with
/// `fn(u8) -> u8`.
#[derive(Clone, Debug, PartialEq)]
pub struct CallBound {
    pub kind: CallKind,
    pub sig: FnSig,
}

/// One method or associated function, as resolution found it: the self type it
/// belongs to (a template — parameters included), the trait it implements when it
/// came from a trait impl, the name a call writes, and the signature the call is
/// checked against — receiver included, because the receiver is the callee's
/// first parameter in the ABI this compiler emits.
///
/// The signature's [`Ty::Param`] space is the impl's parameters first, then the
/// method's own: instantiating a call substitutes the receiver's instantiation
/// arguments and then unifies the written arguments against the rest.
#[derive(Clone, Debug)]
pub struct Method {
    pub self_ty: Ty,
    /// The `impl` block that declares this method. A type may carry two impls of
    /// one trait with different arguments — a derived `PartialEq` beside
    /// `impl PartialEq<Mask> for Flag` — and both declare `eq` with the same self
    /// type, so the block is what tells their methods apart.
    pub impl_def: DefId,
    /// The type a call writes before `::` or `.`, and the module the method was
    /// declared in: a private method is reachable only from there and its
    /// descendants, which is rustc's `E0624`.
    pub self_def: DefId,
    pub vis: Vis,
    pub at: ModuleId,
    /// The impl's parameters and the method's own, boxed together and absent when
    /// both are empty — which is every method of a non-generic impl, and at
    /// `tier:100k` that is most of 9,874 rows whose two empty `Vec` headers were
    /// 48 of their 176 bytes. The rows are live from the impls pass to the end of
    /// the compile and copied as the table grows, so a row's bytes cost slightly
    /// more than their own size at the peak.
    params: Option<Box<MethodParams>>,
    pub trait_def: Option<DefId>,
    pub name: String,
    pub def: DefId,
    pub receiver: Option<ReceiverKind>,
    pub sig: FnSig,
    /// Set on the row a trait's *provided* method gets on an impl that does not
    /// override it: the arguments the declaration's body is instantiated with, in
    /// the impl's own parameter scope — the implementing type first, then the
    /// arguments the impl header wrote. The row's `def` is the declaration's body,
    /// whose parameters are the trait's with `Self` at position 0, so a call
    /// substitutes these into it exactly as a generic function's call substitutes
    /// its arguments.
    ///
    /// `None` on every other row: an impl's own method is one body, and a
    /// declaration's row without a body is read for its signature alone.
    pub provided: Option<Box<[Ty]>>,
}

/// The generic parameters a method is checked with: the impl's, which a candidate
/// test settles the receiver against, and the method's own, in the positions they
/// hold *after* the impl's.
#[derive(Clone, Debug, Default)]
pub struct MethodParams {
    pub impl_params: Vec<GenericParam>,
    pub own_params: Vec<GenericParam>,
}

/// A method's two parameter lists, boxed when either is non-empty.
fn boxed_method_params(impl_params: Vec<GenericParam>, own_params: Vec<GenericParam>) -> Option<Box<MethodParams>> {
    if impl_params.is_empty() && own_params.is_empty() {
        return None;
    }
    Some(Box::new(MethodParams { impl_params, own_params }))
}

impl Method {
    /// The impl's parameters, which a candidate test settles the receiver against.
    pub fn impl_params(&self) -> &[GenericParam] {
        self.params.as_deref().map_or(&[], |params| &params.impl_params)
    }

    /// The method's own parameters, in the positions they hold after the impl's.
    pub fn own_params(&self) -> &[GenericParam] {
        self.params.as_deref().map_or(&[], |params| &params.own_params)
    }
}

/// One associated type a `trait` declares: `type Buffer;` with the bounds every
/// binding of it must satisfy.
#[derive(Clone, Debug)]
pub struct AssocTyDecl {
    pub name: String,
    /// The traits a binding must implement, each with the arguments and
    /// associated-type bindings the declaration wrote after the name.
    ///
    /// A bound after the colon is the same promise a supertrait list writes —
    /// `type SerializeSeq: SerializeSeq<Ok = Self::Ok, Error = Self::Error>` says
    /// the binding implements `SerializeSeq` at that instantiation *and* binds
    /// `Ok` to `Self::Ok` — so it is carried as the same row: [`SuperTrait`]'s
    /// `def`, `args` and `bindings`, resolved in the declaring trait's parameter
    /// scope, where `Ty::Param(0)` is `Self`. Returning the bare def would accept
    /// a binding that implements `Carrier<i64>` where the declaration asked for
    /// `Carrier<u8>`.
    pub bounds: Vec<SuperTrait>,
    /// Whether the declaration wrote `: 'static`. Nothing is checked for it: a
    /// binding this build can name holds no borrowed reference, so the bound holds.
    pub static_bound: bool,
    pub span: Span,
}

/// One projection: a type written as `Self::Buffer` or `T::Item`. The row is the
/// self type and the name; the type it stands for is read from the `impl` that
/// supplies the binding, at the point the self type is concrete.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProjRow {
    pub self_ty: Ty,
    pub trait_def: DefId,
    pub name: StrId,
    /// `<S as Tr<u8>>::Out` written with the trait's arguments: the application
    /// the binding is read from, so `impl Tr<u8> for S` and `impl Tr<u16> for S`
    /// answer two different projections rather than one ambiguous row. `None` for
    /// the unapplied spellings (`T::Out`, `<S as Tr>::Out`) this build already
    /// answered by uniqueness.
    pub trait_app: Option<Ty>,
}

/// One method a `trait` declares. Its own signature is a template with `Self` as
/// [`Ty::Param`] 0 and is read for arity, receiver kind and diagnostics; the body
/// a call runs is the impl's own method, whose signature is concrete — or, for a
/// method the declaration gave a body, this method's own body, instantiated at
/// the implementing type.
#[derive(Clone, Debug)]
pub struct TraitMethod {
    pub name: String,
    pub receiver: Option<ReceiverKind>,
    pub params: Vec<Ty>,
    pub ret: Ty,
    /// The parameters the *method* declares, in the positions after the trait's
    /// own: `trait Hash { fn hash<H: Hasher>(&self, state: &mut H); }` is one
    /// parameter at position 1, and an impl settles it at each call.
    pub own_params: Vec<GenericParam>,
    /// Whether the declaration wrote `where Self: Sized` on this method.
    ///
    /// rustc's rule: a method that asks for a sized `Self` is not one a trait
    /// object carries — it holds for every type an impl can be written for and for
    /// none that `dyn` stands for — so it occupies no vtable slot, and a call to it
    /// through one is refused rather than dispatched. Without the bound a body may
    /// not assume `Self` is sized, which is the other half of the same rule.
    pub sized_self: bool,
    /// The def the declaration's own body was lowered to, when it wrote one.
    ///
    /// A method with a body is *provided*: an impl may leave it out and the
    /// call then runs this body with `Self` bound to the implementing type, and
    /// an impl that writes it overrides that. The body is a template like a
    /// generic function's — its parameters are the trait's, `Self` first — so the
    /// same per-instantiation monomorphisation compiles it once per implementing
    /// type.
    pub default: Option<DefId>,
    pub span: Span,
}

/// One bound a trait writes after its colon: the supertrait, the type arguments
/// it was written with, and any associated-type binding it named.
///
/// The arguments are kept because `Carrier<u8>` and `Carrier<i64>` are different
/// promises: an impl of the sub-trait owes exactly the instantiation the
/// declaration wrote, and an obligation asked without them can never be answered
/// by an impl row that is keyed with them. They are resolved in the scope of the
/// trait that wrote the bound (`Self` is `Ty::Param(0)`, its own parameters follow)
/// here, and substituted into the implementing type's parameters before the
/// obligation is asked, on [`ImplHeader::super_bounds`].
#[derive(Clone, Debug)]
pub struct SuperTrait {
    pub def: DefId,
    /// The arguments the declaration wrote, in the writing trait's parameter
    /// scope. `None` when the bound named arguments this build could not resolve:
    /// the obligation is then not asked at all, because asking it without the
    /// arguments would fail every impl of a trait whose impl row is keyed with
    /// them.
    pub args: Option<Vec<Ty>>,
    /// `trait UInt: Add<Output = Self>`: what the bound asks of the supertrait's
    /// associated types, in the same scope.
    pub bindings: Vec<(String, Ty)>,
    /// How many arguments the declaration *wrote*. `args` may hold more when a
    /// parameter default filled a position, and a diagnostic names the bound the
    /// source wrote (`Add2<i64>`, not `Add2<i64, i64>`), as rustc does.
    pub written: usize,
}

/// One associated constant a `trait` declaration names.
#[derive(Clone, Debug)]
pub struct TraitConst {
    pub name: String,
    /// The type the declaration wrote, in the trait's own parameter scope: a
    /// `Self` in it stands for whichever type implements the trait.
    pub ty: Ty,
    pub span: Span,
    /// The initialiser the declaration wrote, when it wrote one. A constant with
    /// a default is *provided*: an impl may leave it out and a read of the name
    /// then folds this expression with `Self` bound to the implementing type,
    /// which is how a trait states a value derived from ones it does not know.
    pub default: Option<busty_syntax::ExprTree>,
}

/// A `trait` declaration.
#[derive(Clone, Debug)]
pub struct TraitDef {
    pub def: DefId,
    pub name: String,
    pub methods: Vec<TraitMethod>,
    /// The associated constants the declaration names, in the order written. An
    /// impl owes a value for each one that carries no default.
    pub consts: Vec<TraitConst>,
    /// The associated types the declaration promises, in the order written. An
    /// impl owes a binding for each; a use of one is a projection.
    pub assoc_types: Vec<AssocTyDecl>,
    /// The bounds written after the colon, resolved in the order the declaration
    /// wrote them. An impl of this trait exists only where the type implements each
    /// of them — at the arguments the declaration wrote, which is why an argument
    /// list that is dropped here makes every such impl unsatisfiable — a bound on
    /// this trait implies them (which is how `T: Encode` reaches `Sealed`'s
    /// associated type), and a trait object's vtable flattens them, so this is what
    /// says which methods a `dyn` value has beyond its own.
    pub supertraits: Vec<SuperTrait>,
    /// Whether this is one of the language's own traits (`Drop`, `Deref`,
    /// `DerefMut`) rather than one the crate declares. A user `trait Drop` shadows
    /// the prelude's name and is not the lang item, exactly as rustc reads it, so
    /// the glue lookup and the deref lookup need the difference.
    pub prelude: bool,
    /// Whether this row was synthesised for a *prelude* trait the crate never
    /// declared (`Copy`, `Clone`, `PartialEq`): a row an `impl` of the name
    /// produced, not a `trait` item. It is what a query about the marker's meaning
    /// must key on — a crate that declares its own `trait Copy {}` has a row of the
    /// same name and is not this one.
    pub builtin: bool,
    /// Whether this is one of the language's *auto* traits (`Send`, `Sync`), whose
    /// implementation the compiler derives and which only an `unsafe impl` may
    /// write. Set for the floor's two, never for a trait the crate declares.
    pub auto: bool,
    /// The text this declaration's `#[diagnostic::on_unimplemented(…)]` said a
    /// failed bound on it prints, read from the attribute and left with its
    /// placeholders unfilled: `{Self}` and a declared parameter stand for what the
    /// instantiation gave them, and only the failure site knows that.
    ///
    /// It decides nothing about the program — rustc's own reading — so it is
    /// carried and never checked here. Only a `trait` item has one: the rows
    /// synthesised for the prelude's markers are not declarations anyone wrote.
    pub on_unimplemented: Option<busty_syntax::OnUnimplemented>,
    /// The crate that *declared* this trait, when it is one a dependency's
    /// metadata image carried rather than one this crate wrote. A foreign
    /// declaration is a name a dependent can import and put in a bound; the
    /// methods it lists are names only, because the impl a call would run lives in
    /// the crate that wrote it, and its symbol is not in this image.
    pub foreign: Option<String>,
    /// Whether this row's `methods` are the declaration's whole list.
    ///
    /// A crate-declared trait gets a row before its methods are read — a field
    /// written between the two passes may name the trait, and a signature may name
    /// its associated types — and `register_trait` fills the methods in last. When
    /// it stops early on a member it cannot read, that placeholder row is what the
    /// trait keeps for the rest of the compile: no methods, every associated type.
    /// An `impl` of it is then compared against a list that was never read, so the
    /// member check would report every method the impl declares as `E0407`. A
    /// declaration this build could not read whole cannot judge its impls'
    /// members, and it has already reported the member that stopped it.
    pub methods_read: bool,
}

/// The four lists an `impl` header carries, together.
///
/// A header is one row per `impl`, and at `tier:100k` there are 9,750 of them,
/// live from the impls pass to the end of the compile. Four `Vec` headers are 96
/// of its 160 bytes and every one of them is empty for an impl that declares no
/// parameters, implements a trait that takes no arguments, binds no associated
/// type and has no supertrait to substitute — which is most of them. Boxed
/// together and absent when empty, the row is 72 bytes, and a row's bytes cost
/// slightly *more* than their own size at the peak here because the impls pass
/// copies the rows as its vector grows (measured: 64 padded bytes per header
/// moved `tier:100k` by 924 kB).
#[derive(Clone, Debug, Default)]
pub struct ImplLists {
    pub params: Vec<GenericParam>,
    /// The type arguments the header wrote, in the impl's parameter scope:
    /// `Carrier<u8>` and `Carrier<K>` are two rows. Empty for a trait that takes
    /// none, and what `implements` matches when a bound names arguments.
    pub trait_args: Vec<Ty>,
    /// The associated type bindings the block declares, with the types it gave
    /// them; a projection reads one of these through the self type's match.
    pub assoc: Vec<(String, Ty)>,
    /// The trait's supertraits at *this* impl's instantiation: the declaration's
    /// bounds with `Self` replaced by the impl's self type and the trait's own
    /// parameters by the arguments the header wrote. Substituted once, here,
    /// because the obligation is asked after every impl exists and the pass that
    /// asks it cannot intern the types it would have to build.
    pub super_bounds: Vec<SuperTrait>,
}

/// One `impl` block's header: the type it is for (a template), the trait it
/// implements, and the parameters the block declares.
#[derive(Clone, Debug)]
pub struct ImplHeader {
    pub def: DefId,
    pub trait_def: Option<DefId>,
    /// The one lifetime the header wrote as a lifetime of its own instead of a
    /// parameter of the block: `impl Tr<'static> for X` names `'static` here and
    /// `impl<'a> Tr<'a> for X` names nothing. Lifetimes are erased, so the two are
    /// one row — and the first holds for a lifetime where the second holds for
    /// every one, which is what a `for<'a>` bound asks about.
    pub trait_lifetime_specific: Option<String>,
    pub self_ty: Ty,
    pub span: Span,
    /// The parameters, trait arguments, associated-type bindings and substituted
    /// supertraits, present only when one of them is non-empty.
    lists: Option<Box<ImplLists>>,
    /// Whether a builtin `#[derive(…)]` wrote this impl rather than the crate.
    ///
    /// rustc's derive writes the field walk itself, so the traits it names oblige
    /// every field's *element* to implement them too; a hand-written impl obliges
    /// only what its own body uses. The difference is a diagnostic rustc has and
    /// this pass may not invent for a body someone wrote by hand.
    pub derived: bool,
}

impl ImplHeader {
    /// The block's own generic parameters.
    pub fn params(&self) -> &[GenericParam] {
        self.lists.as_deref().map_or(&[], |lists| &lists.params)
    }

    /// The type arguments the header wrote after the trait's name.
    pub fn trait_args(&self) -> &[Ty] {
        self.lists.as_deref().map_or(&[], |lists| &lists.trait_args)
    }

    /// The associated types the block binds, with the type it gave each.
    pub fn assoc(&self) -> &[(String, Ty)] {
        self.lists.as_deref().map_or(&[], |lists| &lists.assoc)
    }

    /// The trait's supertraits at this impl's instantiation.
    pub fn super_bounds(&self) -> &[SuperTrait] {
        self.lists.as_deref().map_or(&[], |lists| &lists.super_bounds)
    }
}

/// A header's four lists, boxed when any of them is non-empty and absent
/// otherwise: `None` *is* the four-empty-lists case, so nothing has to ask twice.
fn impl_lists(params: Vec<GenericParam>, trait_args: Vec<Ty>, assoc: Vec<(String, Ty)>, super_bounds: Vec<SuperTrait>) -> Option<Box<ImplLists>> {
    if params.is_empty() && trait_args.is_empty() && assoc.is_empty() && super_bounds.is_empty() {
        return None;
    }
    Some(Box::new(ImplLists { params, trait_args, assoc, super_bounds }))
}

/// One `impl Deref for T` (or `DerefMut`): what `T` dereferences to and the
/// method that produces the reference.
#[derive(Clone, Debug)]
pub struct DerefImpl {
    pub self_ty: Ty,
    pub target: Ty,
    pub method: DefId,
    /// `true` for `DerefMut`, `false` for `Deref`.
    pub mutable: bool,
}

/// A constant's value. Only what a constant initialiser of this layer can be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ConstVal {
    Int(i128),
    Float(f64),
    Bool(bool),
}

/// One module-level `const` or `static`: its declared type, and the initialiser
/// the checker expands where the value is read.
///
/// The initialiser is kept as a source expression rather than folded here: a
/// constant may build a generic tuple struct (`Align8([0u8; 512])`), whose
/// instantiation only the checker can name, so the value is checked in the
/// constant's own module at the read site and inlined there.
#[derive(Clone, Debug)]
pub struct ValueItem {
    pub def: DefId,
    pub module: ModuleId,
    pub name: String,
    pub ty: Ty,
    pub value: ExprTree,
    pub is_static: bool,
    /// `static mut NAME: T`: a place whose writes need an `unsafe` block.
    pub mutable: bool,
    /// A `static`'s initialiser, evaluated at compile time into the value its
    /// storage starts with — one address for the program, never a per-body copy.
    /// `None` for a `const` (whose value is the initialiser itself) and for a
    /// `static` whose initialiser could not be folded, with the reason in
    /// [`ValueItem::fold_refusal`].
    pub folded: Option<busty_store::ConstData>,
    pub fold_refusal: Option<String>,
    pub span: Span,
}

/// An associated constant's initialiser: the value when it folds to a scalar, and
/// the source expression when it does not.
///
/// A constant is a value, not a body, so the scalar case folds here and is read as
/// that value everywhere. An aggregate — `const DEFAULT: Op = Op::Caret`, a struct
/// literal, a tuple, an array, a string — carries no compile-time arithmetic to do:
/// what it needs is the checker, to build the value where it is read, exactly as a
/// module-level constant's initialiser is inlined there.
#[derive(Clone, Debug)]
pub enum ConstInit {
    Scalar(ConstVal),
    Inlined(busty_syntax::ExprTree),
}

/// One associated constant: `const K: i64 = 5;`.
#[derive(Clone, Debug)]
pub struct ConstDef {
    pub name: String,
    pub self_ty: Ty,
    pub impl_params: Vec<GenericParam>,
    pub trait_def: Option<DefId>,
    /// Whether a dependent may name this constant: `pub const` in an inherent
    /// `impl`, or a constant of a trait impl (as reachable as the trait is, which
    /// the metadata writer checks by publishing the trait's path). A `bool` rather
    /// than the [`Vis`] it was written with: the only question anything asks of it
    /// is this one, and a `Vis` carries a `String` in its `pub(in path)` variant.
    pub public: bool,
    pub ty: Ty,
    pub init: ConstInit,
    /// The module the initialiser was written in: an inlined one is resolved and
    /// checked there, because its paths are that module's.
    pub module: ModuleId,
    pub span: Span,
}

/// One instantiation whose body the item pass still has to check.
#[derive(Clone, Debug)]
pub struct InstanceJob {
    pub def: DefId,
    pub template: DefId,
    pub args: Vec<Ty>,
    /// The templates this body's instantiation chain came through, outermost
    /// first: the depth of the chain *and* what it repeated.
    pub chain: Vec<DefId>,
}

/// How many times one template may appear in a body's instantiation chain before
/// the instantiation is refused: a generic that instantiates itself under a fresh
/// type at every step has no last instantiation, and without a bound the item pass
/// would walk it forever.
///
/// A *repeat* is what does not terminate, not a depth. A long finite chain of
/// distinct generics (`f140` calling `f139` … calling `f0`) is ordinary code —
/// rustc builds 300 levels of it — so counting depth refused programs both
/// compilers call well-formed, and named whichever item happened to cross the
/// bound. Repeating one template with arguments that grow every time is the shape
/// that has no end, and it is the item the diagnostic should name.
pub const INSTANTIATION_REPEAT_LIMIT: usize = 16;

/// The hard ceiling on a chain's length, whatever its templates: a chain that
/// never repeats and never ends would still be caught here, and 512 is far past
/// anything written by hand.
pub const INSTANTIATION_DEPTH_LIMIT: usize = 512;

/// One instantiation: the clone a template produced for a tuple of arguments.
#[derive(Clone, Debug)]
pub struct InstRow {
    pub def: DefId,
    pub template: DefId,
    pub args: Box<[Ty]>,
}

/// A `(DefId, V)` table indexed by its key.
///
/// The checker asks a def-keyed question on nearly every expression it reads — a
/// call's signature, a type's layout, a def's parameters — and a crate with
/// thousands of instantiations makes a scan of the whole table the dominant cost
/// of the item pass: `tier:10k` made 11 million instantiation lookups over 104
/// seconds, every one of them a walk of the table. The rows stay the
/// source-ordered list every reader already walks — [`Deref`] hands out that
/// slice, so a loop over the table is unchanged — and the index remembers the
/// position of the *first* row for a key, which is the row a scan would have
/// found: a second row for one def is dead weight the scan never reached.
pub struct Table<V> {
    rows: Vec<(DefId, V)>,
    at: HashMap<DefId, u32>,
}

impl<V> Table<V> {
    pub fn new() -> Self {
        Table { rows: Vec::new(), at: HashMap::new() }
    }

    /// Append a row and index its key if this is the first row for it.
    pub fn push(&mut self, def: DefId, value: V) {
        self.at.entry(def).or_insert(self.rows.len() as u32);
        self.rows.push((def, value));
    }

    /// The row for `def`: the first one written for it.
    pub fn get(&self, def: DefId) -> Option<&V> {
        self.at.get(&def).map(|at| &self.rows[*at as usize].1)
    }

    /// The first row for `def`, to be written over. A def with no row still
    /// answers `None`, which is what the scan this replaced reported.
    pub fn get_mut(&mut self, def: DefId) -> Option<&mut V> {
        match self.at.get(&def) {
            Some(at) => self.rows.get_mut(*at as usize).map(|row| &mut row.1),
            None => None,
        }
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn iter(&self) -> std::slice::Iter<'_, (DefId, V)> {
        self.rows.iter()
    }

    /// Return the index's and rows' slack to the allocator. Registration
    /// grows these tables by doubling, so at the end of the pass a table
    /// holding N rows can sit on up to 2N capacity; the item pass then holds
    /// that slack resident through codegen and the archive. Callers shrink
    /// once registration is done and no row will be pushed again without a
    /// fresh grow being cheaper than the peak it avoids.
    pub fn shrink_to_fit(&mut self) {
        self.rows.shrink_to_fit();
        self.at.shrink_to_fit();
    }

    pub fn clear(&mut self) {
        self.rows.clear();
        self.rows.shrink_to_fit();
        self.at.clear();
        self.at.shrink_to_fit();
    }

    /// The rows, for the footprint rows that price a table by its capacity.
    pub fn capacity_bytes(&self) -> u64 {
        busty_span::vec_capacity_bytes(&self.rows) + self.index_bytes()
    }

    /// What the index itself holds: one `(key, position)` pair and one control
    /// byte per slot, at the capacity the map has grown to.
    pub fn index_bytes(&self) -> u64 {
        self.at.capacity() as u64 * (std::mem::size_of::<(DefId, u32)>() as u64 + 1)
    }
}

impl<V> Default for Table<V> {
    fn default() -> Self {
        Table::new()
    }
}

impl<V> std::ops::Deref for Table<V> {
    type Target = [(DefId, V)];

    fn deref(&self) -> &Self::Target {
        &self.rows
    }
}

impl<'a, V> IntoIterator for &'a Table<V> {
    type Item = &'a (DefId, V);
    type IntoIter = std::slice::Iter<'a, (DefId, V)>;

    fn into_iter(self) -> Self::IntoIter {
        self.rows.iter()
    }
}

impl<V> FromIterator<(DefId, V)> for Table<V> {
    fn from_iter<T: IntoIterator<Item = (DefId, V)>>(iter: T) -> Self {
        let mut table = Table::new();
        for (def, value) in iter {
            table.push(def, value);
        }
        table
    }
}

/// Every instantiation this crate made, in the order it made them, indexed by
/// the clone def each one created.
///
/// [`InstanceIndex`](busty_mono) asks for a clone's row on every substituted
/// type, which on a crate that instantiates much is tens of millions of
/// questions across one compile.
pub struct Instances {
    rows: Vec<InstRow>,
    at: HashMap<DefId, u32>,
}

impl Instances {
    pub fn new() -> Self {
        Instances { rows: Vec::new(), at: HashMap::new() }
    }

    pub fn push(&mut self, row: InstRow) {
        self.at.entry(row.def).or_insert(self.rows.len() as u32);
        self.rows.push(row);
    }

    pub fn get(&self, def: DefId) -> Option<&InstRow> {
        self.at.get(&def).map(|at| &self.rows[*at as usize])
    }

    /// The row at `position`, for a caller that already knows where it is.
    pub fn at(&self, position: usize) -> Option<&InstRow> {
        self.rows.get(position)
    }

    /// Every row appended since `from`: the instantiation rows one body created,
    /// for a caller that has already folded the ones before them.
    pub fn rows_since(&self, from: usize) -> &[InstRow] {
        self.rows.get(from..).unwrap_or(&[])
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn iter(&self) -> std::slice::Iter<'_, InstRow> {
        self.rows.iter()
    }

    pub fn shrink_to_fit(&mut self) {
        self.rows.shrink_to_fit();
        self.at.shrink_to_fit();
    }

    pub fn clear(&mut self) {
        self.rows.clear();
        self.rows.shrink_to_fit();
        self.at.clear();
        self.at.shrink_to_fit();
    }

    pub fn capacity_bytes(&self) -> u64 {
        busty_span::vec_capacity_bytes(&self.rows)
            + self.at.capacity() as u64 * (std::mem::size_of::<(DefId, u32)>() as u64 + 1)
    }
}

impl Default for Instances {
    fn default() -> Self {
        Instances::new()
    }
}

impl std::ops::Deref for Instances {
    type Target = [InstRow];

    fn deref(&self) -> &Self::Target {
        &self.rows
    }
}

impl<'a> IntoIterator for &'a Instances {
    type Item = &'a InstRow;
    type IntoIter = std::slice::Iter<'a, InstRow>;

    fn into_iter(self) -> Self::IntoIter {
        self.rows.iter()
    }
}

/// Every method and associated function the crate declares, indexed three ways:
/// by the method's own def, which the item pass asks for once per body; by the
/// self type's def, under which a name is then found; and by the head of the
/// self type, which is what a method *call* asks about — `cell.total()` on one
/// `Cell<Mark7, 5>` must not read the methods of every other `Cell` in the
/// crate, and a crate that instantiates one type per item makes that scan the
/// whole of the call's cost.
///
/// Each of the last two keeps a list per key rather than a map keyed by
/// `(key, name)`, because a type carries a handful of methods and the name is
/// already in the row: an owned copy of every method name in the crate is
/// memory the index does not need to hold.
pub struct Methods {
    rows: Vec<Method>,
    by_def: HashMap<DefId, u32>,
    by_self: HashMap<DefId, Vec<u32>>,
    by_head: HashMap<Ty, Vec<u32>>,
    /// Methods of a *blanket* impl — one whose self type is still a parameter
    /// (`impl<T> Borrow<T> for T`, `impl<T> Show for &T`). They have no head to
    /// be filed under, so a call on a concrete receiver asks this list by name.
    blanket: Vec<u32>,
}

impl Methods {
    pub fn new() -> Self {
        Methods { rows: Vec::new(), by_def: HashMap::new(), by_self: HashMap::new(), by_head: HashMap::new(), blanket: Vec::new() }
    }

    /// Append a method under the three keys it is looked up by; `head` is the
    /// head of its self type, which the caller has already resolved.
    pub fn push(&mut self, method: Method, head: Ty) {
        let at = self.rows.len() as u32;
        self.by_def.entry(method.def).or_insert(at);
        self.by_self.entry(method.self_def).or_default().push(at);
        self.by_head.entry(head).or_default().push(at);
        if !method.impl_params().is_empty() && open_head(head) {
            // A blanket impl's self type is open: the call that reaches it is
            // every type at once, and `candidate_fits` is what settles whether
            // this receiver is one of them.
            self.blanket.push(at);
        }
        self.rows.push(method);
    }

    /// Every method whose self type's head is `head`.
    pub fn with_head(&self, head: Ty) -> impl Iterator<Item = &Method> {
        self.by_head
            .get(&head)
            .into_iter()
            .flatten()
            .map(|at| &self.rows[*at as usize])
    }

    /// The blanket impls' methods named `name`: the candidates a concrete
    /// receiver's call would never find through a head.
    pub fn blanket_named(&self, name: &str) -> impl Iterator<Item = &Method> {
        self.blanket
            .iter()
            .map(|at| &self.rows[*at as usize])
            .filter(move |method| method.name == name)
    }

    /// The method whose own def is `def`.
    pub fn by_def(&self, def: DefId) -> Option<&Method> {
        self.by_def.get(&def).map(|at| &self.rows[*at as usize])
    }

    /// The method `name` on the type `self_def`, if the crate has one.
    pub fn named(&self, self_def: DefId, name: &str) -> Option<&Method> {
        let positions = self.by_self.get(&self_def)?;
        positions
            .iter()
            .map(|at| &self.rows[*at as usize])
            .find(|method| method.name == name)
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Method> {
        self.rows.iter()
    }

    pub fn shrink_to_fit(&mut self) {
        self.rows.shrink_to_fit();
        self.by_def.shrink_to_fit();
        self.by_self.shrink_to_fit();
        for positions in self.by_self.values_mut() {
            positions.shrink_to_fit();
        }
        self.by_head.shrink_to_fit();
        for positions in self.by_head.values_mut() {
            positions.shrink_to_fit();
        }
        self.blanket.shrink_to_fit();
    }

    pub fn capacity_bytes(&self) -> u64 {
        busty_span::vec_capacity_bytes(&self.rows)
            + self.by_def.capacity() as u64 * (std::mem::size_of::<(DefId, u32)>() as u64 + 1)
            + self
                .by_self
                .values()
                .map(|positions| busty_span::vec_capacity_bytes(positions) + 16)
                .sum::<u64>()
            + self.by_head.capacity() as u64 * (std::mem::size_of::<(Ty, Vec<u32>)>() as u64 + 1)
            + self
                .by_head
                .values()
                .map(|positions| busty_span::vec_capacity_bytes(positions) + 16)
                .sum::<u64>()
    }
}

impl Default for Methods {
    fn default() -> Self {
        Methods::new()
    }
}

/// Whether `head` is one of the open self types `impl_head` never files an impl
/// under — a parameter, a variable still being settled, a projection, or an array
/// whose element is one of those. A method of such an impl is a blanket
/// candidate: no receiver's head finds it, so the call site asks
/// [`Methods::blanket_named`] by name instead.
fn open_head(head: Ty) -> bool {
    matches!(
        head,
        Ty::IntVar(_)
            | Ty::FloatVar(_)
            | Ty::Param(_)
            | Ty::ParamRef { .. }
            | Ty::GenVar(_)
            | Ty::GenRef { .. }
            | Ty::Assoc(_)
            | Ty::AssocRef { .. }
            | Ty::ConstParam(_)
    ) || matches!(
        head,
        Ty::Array { elem, .. } | Ty::Vec { elem } | Ty::Option { elem } | Ty::RawPtr { elem, .. } | Ty::Slice { elem, .. }
            if elem.is_open()
    )
        // Every box is a blanket head. `Ty::Box`'s pointee is a row in the store
        // and this predicate has no store to ask whether that row is still open, so
        // `impl<T> Show for Box<T>` would otherwise be filed under the one pointee
        // it was written with — its own parameter — and a subject of `Box<Num>`
        // would find no impl at all. A box impl is a handful per crate, so keeping
        // all of them in the blanket list is the price of not threading the store
        // through here; the pointee itself is what `match_template_in` compares, so
        // nothing is accepted that the two boxes' pointees do not agree on.
        || box_shaped(head)
}

/// The five shapes a box has: `Box<T>` and `Box<unsized T>`, which name their
/// pointee by a row in the store's pointee table, and the three that carry it
/// inline — the text box, the boxed slice and the owning trait object. Every
/// question that treats a box as a box asks this rather than spelling the list.
fn box_shaped(ty: Ty) -> bool {
    matches!(ty, Ty::Box(_) | Ty::BoxUnsized(_) | Ty::BoxStr | Ty::BoxSlice { .. } | Ty::Dyn { owned: true, .. })
}

impl std::ops::Deref for Methods {
    type Target = [Method];

    fn deref(&self) -> &Self::Target {
        &self.rows
    }
}

impl<'a> IntoIterator for &'a Methods {
    type Item = &'a Method;
    type IntoIter = std::slice::Iter<'a, Method>;

    fn into_iter(self) -> Self::IntoIter {
        self.rows.iter()
    }
}

pub use busty_store::Intrinsic;

/// One type alias: the type its right-hand side names, with the alias's own
/// parameters standing in place as [`Ty::Param`] slots. A use site substitutes
/// its arguments into this template with [`Resolution::subst_ty`].
#[derive(Clone, Copy, Debug)]
pub struct AliasDef {
    pub rhs: Ty,
}

/// One derive a `--crate-type proc-macro` crate declares: the name it is invoked
/// by, the function that expands it, and the helper attributes it registers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcMacroDerive {
    /// The name written in `#[proc_macro_derive(Name)]`, which is how a use site
    /// asks for this derive.
    pub name: String,
    /// The function the attribute sits on. It is the expander: one `TokenStream`
    /// in, one out.
    pub function: String,
    /// The helper attributes in `attributes(a, b)`, which rustc registers so a
    /// use site may write `#[a]` beside the derive.
    pub attributes: Vec<String>,
}

/// One dependency's decoded metadata image, indexed by the module that roots it
/// in this crate's tree.
///
/// It exists so a path a crate wrote into a dependency is answered from what the
/// image *has*: a name the crate exports and the image cannot spell is refused by
/// the shape that withheld it, a macro is named as a macro, and only a name the
/// crate does not export at all is left as an unresolved import — the one answer
/// rustc gives too.
#[derive(Clone, Debug, Default)]
pub struct ExternImage {
    /// The crate's own name, as its image spells it: `--extern other=libdep.rlib`
    /// renames the crate in this one's scope, and a refusal names the crate.
    pub krate: String,
    /// The module the image roots this crate at in this crate's tree.
    pub root: ModuleId,
    /// The public items the image could not carry, with the shape that withheld
    /// them, by the path *inside* that dependency (`inner::Holder`, `Named`).
    pub withheld: Vec<(String, busty_meta::MetaShape)>,
    /// The `#[macro_export]` macros the dependency put at its crate root, by name,
    /// with whether the image carried the arms. A name the image carries arms for
    /// is one a `use` binds; a name it carries without arms is one a `use` is
    /// refused by, with the reason.
    pub macros: Vec<(String, bool)>,
}

impl ExternImage {
    /// The shape that kept `path` (a path inside the dependency) out of its image.
    pub fn withheld(&self, path: &str) -> Option<busty_meta::MetaShape> {
        self.withheld.iter().find(|(item, _)| item == path).map(|(_, shape)| *shape)
    }

    /// Whether the dependency exports a macro `name` whose arms the image carried.
    pub fn macro_with_arms(&self, name: &str) -> bool {
        self.macros.iter().any(|(exported, arms)| exported == name && *arms)
    }
}

/// One name a crate re-exported with `pub use`: what the name bound, and the
/// module when the leaf named one (`pub use crate::ser as codec;`).
#[derive(Clone, Debug, Default)]
pub struct Reexport {
    pub name: String,
    pub module: Option<ModuleId>,
    pub defs: Vec<DefId>,
}

pub struct Resolution {
    pub modules: ModuleTree,
    /// The `core`/`std` modules this compiler ships, by id: the roots the driver
    /// splices beside the crate root and every module the floor adds to them — the
    /// crates it *is*, as opposed to the crate it compiles.
    ///
    /// A spliced root carries items of its own, so this is not a list of empty
    /// modules: `core::fmt` is real source. A name inside one of these modules that
    /// is missing is a surface this build has not built yet.
    pub floor: Vec<ModuleId>,
    /// The floor's roots by the first name a path may start with. The driver
    /// splices `core` and `std`, so the root recorded here is the spliced module
    /// and the floor adds only the children it does not have.
    pub floor_roots: Vec<(String, ModuleId)>,
    /// The modules this crate's spliced surface left out, each with the fragment
    /// that declares it: `std::collections` in a crate whose splice carried no
    /// `collections` fragment.
    ///
    /// The floor table stands a module node up for every name a shipped crate
    /// could declare, so a path through one answers with the surface this build
    /// owes instead of a bare `E0433`. That is the right answer for a name *no*
    /// fragment declares (`std::net`, `core::task`). It is the wrong answer for a
    /// module a fragment does declare and this crate's splice omitted: the text
    /// exists in this build and not in the crate, so an answer here names a module
    /// the emitted crate does not contain. The two states are kept apart by
    /// [`Resolution::is_unspliced`], so a path's answer is keyed on what the
    /// splice carried rather than on what the table declares.
    pub unspliced: Vec<(ModuleId, &'static str)>,
    /// Every def this crate names from a dependency's metadata, and the linker
    /// symbol the dependency exported it under. The symbol cannot be derived
    /// here — it was chosen when the dependency was compiled, from that crate's
    /// own def ids — so the image carries it and this table is the only place
    /// codegen may read it.
    pub extern_symbols: Vec<(DefId, String)>,
    /// Every `extern "C"` declaration in this crate, by def. A def here is called
    /// with another object's calling convention — SysV, not this compiler's — and
    /// its symbol is the name the source wrote, which is the row `extern_symbols`
    /// beside it holds.
    pub c_abi: Table<()>,
    /// The macros a crate compiled by this compiler exported, by name, each with
    /// the module it was written in and whether `#[macro_export]` put it at the
    /// crate root. Only the exported ones are reachable from another crate, and
    /// only by name: a macro's tokens are not an item a metadata image carries.
    pub macros: Vec<(String, ModuleId, bool)>,
    /// The derives a `--crate-type proc-macro` crate declares, in the order it
    /// wrote them: the name the macro is invoked by, the `pub fn` that expands it,
    /// and the helper attributes it registered. Only a proc-macro build can carry
    /// one — an attribute that declares a derive outside one is an error the driver
    /// raises before this list is read — and the registration the driver appends to
    /// such a crate is generated from this list, so a derive the crate wrote and
    /// this list does not hold is a derive nothing could expand.
    pub proc_macro_derives: Vec<ProcMacroDerive>,
    /// What a dependency's metadata image holds, by the module that roots it, so a
    /// path a dependent wrote into a crate this build *did* read is answered with
    /// the shape that withheld the item rather than as a name that does not exist.
    pub extern_images: Vec<ExternImage>,
    /// The methods a dependency's traits declare, by trait def, method name and
    /// crate: a call to one is refused by name, because the method it would run
    /// belongs to an impl in the crate that wrote it.
    pub foreign_methods: Vec<(DefId, String, String)>,
    /// The items of the shipped `core::fmt` floor, for the formatting dispatch.
    pub builtins: Builtins,
    /// The crate's `fn main`, when it has one.
    pub main: Option<DefId>,
    /// Each item a function body declares, and the item whose body declared it.
    /// rustc gives a block's items the block's scope, so this is the scope a name
    /// a body writes is looked up in; a module-level item has no entry here.
    nested: HashMap<DefId, DefId>,
    /// The block an expansion declared an item in, by the item's def: the scope
    /// [`Resolution::nested_name`] keeps the name to, beside the owner that keeps
    /// it out of the module.
    block_scoped: HashMap<DefId, (FileId, u32)>,
    /// Every function's signature, keyed by def — templates included, and every
    /// instantiation appended as its own row. A call is checked against this
    /// table, which is what makes forward and recursive references ordinary.
    pub sigs: Table<FnSig>,
    /// Every struct and enum, keyed by def.
    pub adts: Table<AdtDef>,
    /// Every ADT's layout, keyed by def and computed once.
    pub layouts: Table<AdtLayout>,
    /// Every method and associated function, inherent and through a trait.
    pub methods: Methods,
    pub traits: Vec<TraitDef>,
    /// The body a `trait` declaration wrote for a provided method, by the def
    /// lowering wrote for it, mapped to the trait it belongs to. A def here is a
    /// *template*: its parameters are the trait's with `Self` first, and a call on
    /// an impl that does not override the method instantiates it at the
    /// implementing type.
    pub provided_bodies: HashMap<DefId, DefId>,
    pub impls: Vec<ImplHeader>,
    /// The trait arguments an `impl` header wrote that this build could not name,
    /// rendered in the order written, by the impl's def.
    ///
    /// Only an impl of a trait this build materialises (`AsRef`, `From`, …) can
    /// land here: those arguments are read without a diagnostic of their own and
    /// the header is left argument-less, so what was written is the only record
    /// of which type the impl means. Coherence reads it, because two such impls
    /// otherwise look like one impl of one type — `anyhow`'s `AsRef<dyn Error>`
    /// beside `AsRef<dyn Error + Send + Sync>` was `E0119`. Empty for every crate
    /// that writes no such argument.
    pub open_impl_args: Vec<(DefId, Vec<String>)>,
    /// Where each impl sits in `impls`, by the trait it implements: the query
    /// `ty: Trait` reads only the impls of that trait, where it used to match
    /// its way down every impl in the crate.
    impls_by_trait: HashMap<DefId, Vec<u32>>,
    /// The same rows again by the head of the type they are for: `impl Kernel
    /// for Mark7` is one row here, so asking `Mark7: Kernel` reads one impl
    /// rather than every impl of `Kernel` the crate wrote. A crate that writes
    /// one such impl per item — which is every generated tier — makes the
    /// difference between a lookup per obligation and a scan of the crate.
    impls_by_head: HashMap<(DefId, Ty), Vec<u32>>,
    /// The impls of one trait whose self type is a bare parameter or a reference
    /// to one: `impl<T> Trait for T`. They answer a subject of any head, so a
    /// question about one head has to read them too.
    blanket_impls: HashMap<DefId, Vec<u32>>,
    /// The impls that name no trait — an inherent `impl Ty` — which no
    /// `ty: Trait` question can answer.
    inherent_impls: Vec<u32>,
    /// Every projection the crate wrote, by index: the self type and the name it
    /// selects. [`Ty::Assoc`] holds the index, and a projection reaches a concrete
    /// type only when its self type does.
    pub projections: Vec<ProjRow>,
    /// The types a `Copy` impl covers, by head def: what [`Resolution::is_copy`]
    /// asks on every read, answered in one lookup rather than a scan of every impl
    /// in the crate.
    pub copies: std::collections::HashSet<DefId>,
    /// Every `Deref`/`DerefMut` impl: the type it is for, the `Target` it names
    /// and the method that produces the reference. Method lookup walks one of
    /// these when the receiver's own type has no such method, which is the
    /// coercion `Box` and user types share.
    pub derefs: Vec<DerefImpl>,
    /// Every `Drop` impl: the type's head def and the `drop` method body glue
    /// calls. Keyed by the template, since a generic type's glue is one body.
    pub drops: Vec<(DefId, DefId)>,
    pub consts: Vec<ConstDef>,
    /// The crate's `const fn`s by name, for the folders that evaluate a constant
    /// initialiser: a call is a constant expression only when its body can be
    /// evaluated, and that needs the body.
    pub const_fns: ConstFns,
    /// The same bodies by the def the name resolved to. A call site knows the
    /// callee's def, and two constructors called `new` are two bodies: the name
    /// table cannot tell them apart, so the one that folds a `static` reads this
    /// one.
    pub const_fn_bodies: std::collections::HashMap<DefId, ConstFn>,
    /// Whether every `impl` has been read, so a constant's impl can no longer
    /// appear: a length written as an associated constant waits for it silently
    /// and is an error only afterwards.
    pub consts_settled: bool,
    /// Every module-level `const` and `static`, keyed by def.
    pub values: Vec<ValueItem>,
    /// The module every item was declared in, keyed by def: the context a body's
    /// paths are resolved from, and the module a private item is readable in.
    pub places: Vec<(DefId, ModuleId)>,
    /// The unit structs, and every enum's variant names: both read from the
    /// declared shape, because an import resolves before the ADT table exists.
    unit_structs: Vec<DefId>,
    enum_variants: Vec<(DefId, Vec<String>)>,
    /// The `static`s among the module-level values: a `const` and a `static` share
    /// one def kind, and a privacy refusal names the one the crate wrote.
    statics: Vec<DefId>,
    /// The reasons an accepted-and-not-applied attribute has already reported in
    /// this crate. A namespace attribute is written once per item that carries it —
    /// `serde_core` writes `#[diagnostic::on_unimplemented]` on 21 traits — so a
    /// warning per attribute turns one decision into 21 lines of stderr for code
    /// rustc compiles in silence. One line per reason per crate keeps the promise
    /// that an accepted attribute is never dropped without a word, and stops the
    /// promise from being the reason nobody reads the output.
    reported_attr_reasons: std::collections::BTreeSet<&'static str>,
    /// Every def's generic parameters: a function's own, an ADT's, a trait's
    /// (`Self` first), or an impl's followed by a method's.
    pub generics: Table<Vec<GenericParam>>,
    /// Every type alias's right-hand side, keyed by def: the type it names with
    /// its parameters held as `Ty::Param` slots. A use site substitutes its
    /// arguments into this template and interns the result.
    pub aliases: Table<AliasDef>,
    /// One row per instantiation, the template it came from and its arguments.
    pub instances: Instances,
    /// The parameter list an instantiated body is checked against: its template's
    /// list with the bounds and bindings stripped, held **once per template**
    /// rather than once per instance. A crate that instantiates one generic
    /// function with a thousand argument shapes has one row here and a thousand
    /// entries in `instantiated_from`, where it used to have a thousand copies of the
    /// same parameter names. [`Resolution::params`] is what reads it.
    instance_params: HashMap<DefId, Vec<GenericParam>>,
    /// The template each clone def was made from, so `params` can answer for a
    /// def that has no row of its own. Only a function or method instance is in
    /// here: a struct or enum instance has no body to check, and its parameter
    /// list stays empty.
    instantiated_from: HashMap<DefId, DefId>,
    /// Applied types whose arguments are still open: `Pair<?0>` inside a body the
    /// checker has not finalised. Indices are [`Ty::App`] values.
    pub apps: Vec<(DefId, Box<[Ty]>)>,
    /// Every opaque `impl Trait` return type in the crate, by the index
    /// [`Ty::Opaque`] carries: the bounds it was written with, and the
    /// concrete type its declaring body's tail settled it to, once that
    /// body has been checked.
    pub opaques: Vec<OpaqueInfo>,
    app_by_def: HashMap<DefId, HashMap<Box<[Ty]>, u32>>,
    /// The instantiation cache: a template and an argument tuple name one clone.
    clones: HashMap<DefId, HashMap<Box<[Ty]>, DefId>>,
    /// Instances whose bodies are waiting for the item pass.
    pub pending: Vec<InstanceJob>,
    /// The template chain the body being checked came through, outermost first:
    /// empty for a body the crate calls directly, one entry per instantiation
    /// above it. The driver sets it per body; [`instantiate`](Resolution::instantiate)
    /// reads it to bound a generic that instantiates itself.
    pub chain: Vec<DefId>,
    /// Whether the chain bound was reached. `instantiate` returns `None` there
    /// without a span to report at, so the caller — which has one — says so.
    pub recursion_limit: bool,
    /// The template a chain repeat was found on: the item the diagnostic names,
    /// which is the one that instantiates itself rather than the last one to ask.
    pub recursing: Option<DefId>,
    /// The template whose instantiation failure has already been reported, so a
    /// second call site in the same body does not print the recursion twice.
    pub reported_instantiation: Option<DefId>,
    /// The last associated-type binding break reported, so one instantiation is one
    /// diagnostic: the same break is reached from the call and from the type it
    /// names.
    pub reported_assoc: Option<(Ty, DefId, String)>,
    /// `where u8: Show`, `where Self::Item: Clone` in an `impl`: predicates whose
    /// subject names none of the item's parameters, so they are settled by the
    /// declaration alone. Carried to the end of registration, where the impls they
    /// ask about exist, and judged there whether or not anything uses the item.
    pub closed_subjects: Vec<SubjectBound>,
    /// The templates currently being instantiated, so a type that contains itself
    /// with no indirection is caught before its layout is an infinite walk.
    building: Vec<DefId>,
    /// The template whose instantiation turned out to be infinitely deep, once one
    /// has: the type a caller reports as `E0072`.
    pub infinite: Option<DefId>,
    /// An instantiation whose field is a projection over a parameter that its
    /// arguments left bound to nothing: the template has no size there, and the
    /// layout is refused by name rather than laid out at the width an unsettled
    /// projection reads as.
    pub stuck_projection: Option<DefId>,
    /// The declarations whose layout never settled, and the field that stopped it.
    /// An instantiation of one of them quotes this, so the refusal says which
    /// field has no layout rather than only that the type has none.
    layout_refusals: Vec<(DefId, String)>,
    /// Instantiations built while reading declarations, before the impls that
    /// bind their projections exist: their fields are substituted again once the
    /// bindings are in, and the layouts follow from that answer.
    pub pending_layouts: Vec<(DefId, DefId, Vec<Ty>)>,
    /// Whether the impls that bind associated types have been read. A projection
    /// that is still open before this point may yet be bound; after it, an
    /// instantiation that still carries one is one nothing binds.
    pub impls_read: bool,
    /// Whether every declared struct's fields have been settled. Until they have,
    /// an instantiation a path asks for can be missing because its fields are
    /// still waiting on an alias, which is an ordering fact rather than a defect:
    /// the alias pass runs before the fields and again after them, and only the
    /// second answer is about the program (`type A2 = Foo<u8>` where `Foo`'s field
    /// is itself an alias).
    pub instantiation_settled: bool,
    /// The bounds each trait's declaration puts on its associated types, keyed by
    /// the trait and the *interned* name a projection row holds. Written as each
    /// declaration is read, because an impl registered later asks about them
    /// (`type Variant = A::Variant` owes what the declaration promised `Self::Error`)
    /// and those queries carry no `Store` to resolve a name with.
    pub assoc_decl_bounds: Vec<((DefId, StrId), Vec<SuperTrait>)>,
    /// Where a declaration-time instantiation was written: the field or the
    /// signature that named it, so a refusal about it can point there once the
    /// impls are in and the answer is known.
    pub pending_sites: HashMap<DefId, Span>,
    /// The last template whose instantiation failed because one of its *fields*
    /// names a type this build cannot form: the field that stopped it, so a
    /// refusal can say which one.
    pub unlaid_field: Option<(DefId, String)>,
    /// Whether the caller asking for an instantiation is a declaration's own field
    /// walk. That walk names the field the program wrote (`field `rest` of variant
    /// `Buffered``), so it speaks for a type it cannot lay out and
    /// [`report_instantiation_failure`] leaves the sentence to it. Every other
    /// caller — a parameter, a return type, an annotation, a type argument — has
    /// no field of the program's to name and is refused at the type it wrote.
    pub in_layout_walk: bool,
    /// The enclosing item's own type while a length is folded: `Self::N` in a
    /// body is the impl's type, which only the checker knows.
    pub len_self_ty: Option<Ty>,
    /// The standard library items this build implements itself, by the path the
    /// prelude declares them at.
    pub builtin: Builtins,
    /// Names two glob imports brought into one module with different targets.
    /// rustc's `E0659` is reported where such a name is *used*, never at either
    /// import: a crate may write both globs and use neither name.
    ambiguous: Vec<(ModuleId, String, Namespace)>,
    /// The enum variants a glob brought into a module, by the name it brought
    /// them under: `use a::E::*;` makes a bare `V` a value of `a::E`.
    glob_variants: Vec<(ModuleId, String, DefId, u32)>,
    /// The enum variants a `use` named one at a time: `use a::E::V;` binds the
    /// same bare name a glob would, and an explicit import wins over a glob
    /// wherever the two name the same thing. Kept apart from the table above for
    /// that reason alone — one accessor answers both.
    variant_imports: Vec<(ModuleId, String, DefId, u32)>,
}

impl Resolution {
    /// What standard library type a def names, template or instantiation. The
    /// answer is read from the instantiation table rather than stored, because an
    /// `Arc<Point>` comes into existence while a body is being checked and a table
    /// written before that would not have it.
    pub fn builtin_kind(&self, def: DefId) -> Option<(BuiltinKind, Vec<Ty>)> {
        let (template, args) = match self.instance(def) {
            Some(row) => (row.template, row.args.to_vec()),
            None => (def, Vec::new()),
        };
        let (_, kind) = self.builtins.templates().into_iter().find(|(id, _)| *id == Some(template))?;
        Some((kind, args))
    }

    /// The argument a smart pointer is of: `Arc<Point>` and `MutexGuard<i64>`
    /// answer with it, everything else with `None`.
    pub fn builtin_argument(&self, def: DefId) -> Option<Ty> {
        match self.builtin_kind(def) {
            Some((BuiltinKind::Arc | BuiltinKind::MutexGuard, args)) => args.first().copied(),
            _ => None,
        }
    }

    /// Whether a value of this def owns an allocation that dropping it releases.
    pub fn builtin_is_released(&self, def: DefId) -> bool {
        matches!(self.builtin_kind(def), Some((BuiltinKind::Arc, _)))
    }

    /// Whether a def is the shipped `Option`, template or instantiation. There
    /// is one `Option` in this build — the tag-and-payload [`Ty::Option`] that
    /// `Some`/`None` build — so a name that resolves to its declared item has to
    /// read as that type, whether it was written bare or bound by a `use`.
    pub fn is_option_def(&self, def: DefId) -> bool {
        let template = match self.instance(def) {
            Some(row) => row.template,
            None => def,
        };
        self.builtins.option == Some(template)
    }

    /// Every standard library type this crate names, template and instantiation.
    pub fn builtin_adts(&self) -> Vec<BuiltinAdt> {
        let mut out = Vec::new();
        let templates = self.builtins.templates();
        for (def, kind) in templates {
            if let Some(def) = def {
                out.push(BuiltinAdt { def, kind, args: Vec::new() });
            }
        }
        let mut kind_of: HashMap<DefId, BuiltinKind> = HashMap::new();
        for (def, kind) in templates {
            if let Some(def) = def {
                kind_of.insert(def, kind);
            }
        }
        for row in &self.instances {
            if let Some(kind) = kind_of.get(&row.template) {
                out.push(BuiltinAdt { def: row.def, kind: *kind, args: row.args.to_vec() });
            }
        }
        out
    }

    fn module(&self, id: ModuleId) -> &Module {
        &self.modules.modules[id as usize]
    }

    /// The names one module re-exported with `pub use`, each with what the path
    /// bound — the items, and the module when the leaf named one: what a metadata
    /// image records so a dependent can spell the path the crate's re-export made.
    ///
    /// A leaf that does not resolve is left out: the crate's own build already
    /// reported it, and an image cannot record a path to nothing.
    pub fn public_reexports(&self, store: &Store, module: ModuleId) -> Vec<Reexport> {
        let mut out: Vec<Reexport> = Vec::new();
        for import in &self.modules.modules[module as usize].imports {
            if !matches!(import.vis, Vis::Public) || import.leaf.glob {
                continue;
            }
            let Some(last) = import.leaf.segments.last() else { continue };
            let name = import.leaf.alias.clone().unwrap_or_else(|| last.clone());
            let Ok((target, _)) = resolve_leaf(self, store, module, &import.vis, &import.leaf) else {
                continue;
            };
            out.push(Reexport { name, module: target.module, defs: target.defs });
        }
        // A public glob re-exports a *set*, not one name: `pub use inner::*` over a
        // private module is the whole public surface of a crate that flattens its
        // API, and the image has no glob in it, so each name the glob bound here is
        // a re-export of its own.
        //
        // Only a name the glob still holds is written. A local declaration or an
        // explicit `use` shadows a glob in its namespace (`place_glob` is where that
        // rule lives), and a name two globs disagree about is bound to nothing at
        // all — in both cases the module's own entry is the answer, and that name is
        // published by the walk that reads the declaration. Only a `pub` item is
        // re-exported publicly; the glob's own visibility narrows what it brings.
        for glob in self.module(module).globs.clone() {
            if !matches!(glob.vis, Vis::Public) {
                continue;
            }
            let GlobSource::Module(source) = glob.source else { continue };
            for entry in glob_entries(self, store, GlobSource::Module(source), module) {
                if !matches!(entry.vis, Vis::Public) || out.iter().any(|written| written.name == entry.name) {
                    continue;
                }
                let bound = match entry.module {
                    Some(child) => self.child(store, module, &entry.name).is_some_and(|held| held.imported && held.module == child),
                    None => {
                        !entry.defs.is_empty()
                            && entry.defs.iter().all(|def| {
                                namespaces_of(self, store, *def).iter().all(|ns| {
                                    self.binding(store, module, &entry.name, *ns)
                                        .is_some_and(|held| held.imported && held.def == *def)
                                })
                            })
                    }
                };
                if bound {
                    out.push(Reexport { name: entry.name, module: entry.module, defs: entry.defs });
                }
            }
        }
        out
    }

    /// The shipped `core`/`std` root a first path segment names. The crate's own
    /// module of that name wins, which is why this is only consulted after a
    /// lookup in the crate has failed.
    pub fn floor_root(&self, name: &str) -> Option<ModuleId> {
        self.floor_roots.iter().find(|(root, _)| root == name).map(|(_, id)| *id)
    }

    /// Whether `module` already imports a name `name`.
    ///
    /// A spliced library root can provide a module by re-export rather than by
    /// declaring it — `std` re-exports `core::fmt` — so the floor asks this before
    /// adding a module of its own there: two definitions of one name in a module is
    /// rustc's `E0255`, and a floor module must never shadow the real one.
    fn imports_name(&self, module: ModuleId, name: &str) -> bool {
        self.module(module).imports.iter().any(|import| {
            let leaf = &import.leaf;
            if leaf.glob {
                return false;
            }
            leaf.alias.as_deref().or_else(|| leaf.segments.last().map(String::as_str)) == Some(name)
        })
    }

    /// Whether a module is one the compiler ships rather than one the crate
    /// declares: a name missing inside it is a surface this build has not built
    /// yet, not a typo in the crate.
    pub fn is_floor(&self, module: ModuleId) -> bool {
        self.floor.contains(&module)
    }

    /// What a dependency's image holds, and how far the queried module sits below
    /// the module the image roots, when `module` is inside a crate this build read
    /// metadata for. `None` is a module this crate declares, or one of the
    /// shipped floor's.
    pub fn extern_image_of(&self, module: ModuleId) -> Option<(&ExternImage, Vec<String>)> {
        let mut path: Vec<String> = Vec::new();
        let mut at = module;
        loop {
            if let Some(image) = self.extern_images.iter().find(|image| image.root == at) {
                path.reverse();
                return Some((image, path));
            }
            let row = self.module(at);
            let parent = row.parent?;
            path.push(row.name.clone());
            at = parent;
        }
    }

    /// The module a crate name roots: an `--extern` crate this build read an image
    /// for, or one of the crates it ships. A module of the crate's own that happens
    /// to share the name is not a crate and never answers one — a `::name` path
    /// names the crate or nothing, which is what makes `$crate` in an imported
    /// macro unambiguous.
    fn crate_root_named(&self, store: &Store, name: &str) -> Option<ModuleId> {
        if matches!(name, "crate" | "self" | "super" | "") {
            return None;
        }
        if let Some(root) = self.floor_root(name) {
            return Some(root);
        }
        let root = self.child(store, CRATE_ROOT, name)?.module;
        self.extern_images.iter().any(|image| image.root == root).then_some(root)
    }

    /// Why a name inside a dependency's image is not one this crate can spell,
    /// when the image says the dependency *does* export it: the shape that
    /// withheld it, or the macro it is. `None` when the dependency does not export
    /// the name at all — the one case where "cannot find" is the true answer,
    /// because rustc says it too.
    /// The shape that kept an associated name of a *type* out of a dependency's
    /// image — `Effects::BOLD`, `Tag::N` — when the type is one this crate took an
    /// image for.
    ///
    /// A type's own name and the names under it are two paths in the image, and
    /// only the second has a record a dependent can be told about: without this a
    /// name the image withheld reads as `E0599 cannot find variant `BOLD` in struct
    /// `Eff``, which names a variant the program never wrote.
    pub fn extern_associated_reason(&self, store: &Store, ty: Ty, name: &str) -> Option<String> {
        let Ty::Adt(def) = ty else { return None };
        let module = self.module_of(def);
        let (image, mut inside) = self.extern_image_of(module)?;
        let type_name = store.get_str(store.defs.get(def as usize)?.name)?;
        inside.push(type_name.to_owned());
        inside.push(name.to_owned());
        let path = inside.join("::");
        let shape = image.withheld(&path)?;
        Some(format!(
            "`{}` exports `{path}`, which is {}, so a dependent cannot name it yet",
            image.krate,
            shape.description()
        ))
    }

    pub fn extern_reason(&self, module: ModuleId, last: &str) -> Option<String> {
        let (image, mut inside) = self.extern_image_of(module)?;
        let at_root = inside.is_empty();
        inside.push(last.to_owned());
        let path = inside.join("::");
        if let Some(shape) = image.withheld(&path) {
            return Some(format!(
                "`{}` exports `{path}`, which is {}, so a dependent cannot name it yet",
                image.krate,
                shape.description()
            ));
        }
        // `#[macro_export]` puts a macro at the dependency's crate root and nowhere
        // else: a path naming one is a macro, and a macro's *name* is not an item
        // this crate can reach with an item path. An image that carried the arms is
        // answered by the import rule in `resolve_import` and never reaches here; a
        // name it recorded without them is refused by that shape.
        if at_root && image.macros.iter().any(|(exported, arms)| exported == last && !*arms) {
            return Some(format!(
                "`{last}` is a macro `{}` exports, and this build's metadata image carries no arms for it: a macro a dependent cannot invoke",
                image.krate
            ));
        }
        None
    }

    /// Whether `last` is a `#[macro_export]` macro of the dependency `module` roots
    /// whose arms its image carried — the one shape a `use` of a macro binds.
    pub fn extern_macro_with_arms(&self, module: ModuleId, last: &str) -> bool {
        self.extern_image_of(module).is_some_and(|(image, inside)| inside.is_empty() && image.macro_with_arms(last))
    }

    /// Whether this crate writes a macro named `last` in `module`, or exports one
    /// by that name — the two shapes a `use` of a macro this crate wrote binds.
    ///
    /// An exported definition belongs to the crate root whatever module its text
    /// sits in, which is why the second clause reads the module the path walked to
    /// rather than the one the definition was written in.
    pub fn macro_named(&self, module: ModuleId, last: &str) -> bool {
        self.macros
            .iter()
            .any(|(name, at, exported)| name == last && (*at == module || (*exported && module == CRATE_ROOT)))
    }

    /// Whether `module` offers the macro name `last` to an import path that reaches
    /// it *through* that module: `use crate::m::mac;` after `m` writes
    /// `pub(crate) use mac;`, and `use crate::m::other;` after `m` writes
    /// `pub(crate) use mac as other;`. A `#[macro_export]` macro is the crate
    /// root's, so `use crate::name;` is the same question asked of the root.
    ///
    /// A `macro_rules!` a module merely *writes* is not path-addressable — rustc's
    /// `E0432` — which is the whole difference between this and
    /// [`macro_named`](Resolution::macro_named): a definition answers a textual
    /// call, and only a binding answers a path.
    pub fn macro_reexported(&self, store: &Store, module: ModuleId, last: &str, from: ModuleId) -> bool {
        let exported = module == CRATE_ROOT && self.macros.iter().any(|(name, _, exported)| name == last && *exported);
        exported || self.alias_binds_macro(store, module, last, from, 0, true, &mut Vec::new()) == AliasWalk::Found
    }

    /// Whether `module` holds the macro name `last` through a `use` only the
    /// module itself may see: a private alias is rustc's E0603, `macro import
    /// `last` is private`, and naming it beats the "unresolved import" the walk
    /// would reach without this.
    pub fn macro_alias_hidden(&self, store: &Store, module: ModuleId, last: &str, from: ModuleId) -> bool {
        self.alias_binds_macro(store, module, last, from, 0, false, &mut Vec::new()) == AliasWalk::Found
    }

    /// Whether the re-export chain that would name `last` is longer than this build
    /// follows. Reported as a limit of the build rather than as "unresolved
    /// import", which would claim rustc refuses a program it accepts.
    pub fn macro_alias_too_deep(&self, store: &Store, module: ModuleId, last: &str, from: ModuleId) -> bool {
        self.alias_binds_macro(store, module, last, from, 0, true, &mut Vec::new()) == AliasWalk::TooDeep
    }

    fn alias_binds_macro(
        &self,
        store: &Store,
        module: ModuleId,
        name: &str,
        from: ModuleId,
        depth: usize,
        visible_only: bool,
        visited: &mut Vec<(ModuleId, String)>,
    ) -> AliasWalk {
        if depth >= ALIAS_DEPTH_LIMIT {
            return AliasWalk::TooDeep;
        }
        // `use crate::root;` on the plain macro `root` is its own witness: the
        // import would be the re-export that makes it addressable. A question that
        // meets itself is unanswered, not too deep.
        if visited.iter().any(|(at, seen)| *at == module && seen == name) {
            return AliasWalk::Absent;
        }
        visited.push((module, name.to_owned()));
        for import in &self.module(module).imports {
            let leaf = &import.leaf;
            if leaf.glob || leaf.leading_colon {
                continue;
            }
            if visible_only && !self.visible(&import.vis, module, from) {
                continue;
            }
            let Some((bound_to, path)) = leaf.segments.split_last() else { continue };
            if leaf.alias.as_deref().unwrap_or(bound_to) != name {
                continue;
            }
            let Some(target) = self.module_at(store, module, path) else { continue };
            // A bare name is textual scope, so it may name the macro written beside
            // the import — which is what `pub(crate) use mac;` re-exports. A path
            // (`crate::named`, `self::mac`) is not: it reaches only a name *that*
            // module re-exports, or an exported one at the crate root, so
            // `use crate::root;` on a plain `macro_rules!` stays rustc's E0432.
            if path.is_empty() {
                if self.macro_named(module, bound_to) {
                    return AliasWalk::Found;
                }
                continue;
            }
            let exported = target == CRATE_ROOT
                && self.macros.iter().any(|(name, _, exported)| name == bound_to && *exported);
            if exported {
                return AliasWalk::Found;
            }
            match self.alias_binds_macro(store, target, bound_to, from, depth + 1, visible_only, visited) {
                AliasWalk::Absent => {}
                found => return found,
            }
        }
        AliasWalk::Absent
    }

    /// The module a `use` path's leading segments name, walked from the module the
    /// import stands in: `crate` is the crate root, `self` this module, `super` its
    /// parent, and any other segment a module below the one reached so far.
    fn module_at(&self, store: &Store, from: ModuleId, path: &[String]) -> Option<ModuleId> {
        let mut segments = path;
        let mut at = match segments.first().map(String::as_str) {
            None => return Some(from),
            Some("crate") => {
                segments = &segments[1..];
                CRATE_ROOT
            }
            Some("self") => {
                segments = &segments[1..];
                from
            }
            Some(_) => from,
        };
        while let Some(segment) = segments.first() {
            at = match segment.as_str() {
                "super" => self.module(at).parent?,
                name => self.child(store, at, name)?.module,
            };
            segments = &segments[1..];
        }
        Some(at)
    }

    /// The trait a method call could be answered by when the trait is one a
    /// dependency declared, and the crate it came from. The impl such a call would
    /// run is in that crate, so the call is refused by name rather than left as
    /// "no method named", which would claim the method does not exist.
    pub fn foreign_method(&self, store: &Store, name: &str, from: ModuleId) -> Option<(DefId, &str)> {
        self.foreign_methods.iter().find_map(|(trait_def, method, krate)| {
            (method == name && self.trait_in_scope(store, *trait_def, from)).then_some((*trait_def, krate.as_str()))
        })
    }

    /// Record that this crate's spliced surface left `omitted` out: each entry is a
    /// module the surface declares and the fragment that declares it.
    ///
    /// A name is recorded only where the tree has no text for it — a module the
    /// splice carried is never in here, whatever the caller says — so the record
    /// cannot turn a spliced module into a missing one. A name the surface table
    /// never stood up is not recorded either: the floor table is what makes a
    /// shipped name answerable at all. Only a shipped root's own children are
    /// read, which is where every demand-only fragment declares its module; a
    /// module below one is refused with the parent it hangs from.
    pub fn mark_unspliced(&mut self, omitted: &[(&str, &'static str)]) {
        let roots: Vec<ModuleId> = self.floor_roots.iter().map(|(_, root)| *root).collect();
        let mut marked: Vec<(ModuleId, &'static str)> = Vec::new();
        for root in roots {
            for child in &self.module(root).children {
                let scope = self.module(child.module);
                let Some((_, fragment)) = omitted.iter().find(|(name, _)| *name == scope.name.as_str()) else { continue };
                if scope.def.is_none() {
                    marked.push((child.module, *fragment));
                }
            }
        }
        for entry in marked {
            if !self.unspliced.contains(&entry) {
                self.unspliced.push(entry);
            }
        }
    }

    /// Whether this crate's surface carries no text for `module`: a module whose
    /// fragment the splice left out. Distinct from a module no fragment declares,
    /// which the floor table answers as the surface this build owes.
    pub fn is_unspliced(&self, module: ModuleId) -> bool {
        self.unspliced.iter().any(|(id, _)| *id == module)
    }

    /// The module an item was declared in. An item this table does not know (a
    /// def the caller made up) reads as the crate root, which is where a
    /// resolution that never happened has to start.
    pub fn module_of(&self, def: DefId) -> ModuleId {
        // `places` is sorted by def before `register` returns, so this is a
        // binary search: the linear scan made every body's module lookup cost
        // one walk of the whole crate.
        match self.places.binary_search_by_key(&def, |(id, _)| *id) {
            Ok(at) => self.places[at].1,
            Err(_) => CRATE_ROOT,
        }
    }

    /// Whether `vis`, declared in `at`, lets a reader in `from` name it.
    pub fn visible(&self, vis: &Vis, at: ModuleId, from: ModuleId) -> bool {
        match vis {
            Vis::Public => true,
            // `pub(crate)` and a plain name in a single-crate build: the crate is
            // the boundary, so every module inside it may see it. Only a private
            // name is narrowed, and only to the module's own subtree.
            Vis::Crate => true,
            Vis::Private | Vis::SelfOnly => self.modules.is_ancestor(at, from),
            Vis::Super => match self.module(at).parent {
                Some(parent) => self.modules.is_ancestor(parent, from),
                None => false,
            },
            // `pub(in path)` needs a path resolved against the crate root at the
            // declaration, and this build refuses it there rather than guess.
            Vis::In(_) => false,
        }
    }

    fn find<'a>(names: &'a [Name], store: &Store, name: &str) -> Option<&'a Name> {
        names.iter().find(|entry| store.get_str(entry.name) == Some(name))
    }

    /// A keyword (`crate`/`self`/`super`) used anywhere but at the start of a path.
    fn keyword_in_step(name: &str) -> Option<PathError> {
        matches!(name, "crate" | "self" | "super").then(|| PathError {
            code: Code::RESOLVE_FAILED,
            message: format!("`{name}` in paths can only be used in start position"),
        })
    }

    fn child(&self, store: &Store, module: ModuleId, name: &str) -> Option<&Child> {
        // A module two globs both brought in resolves to neither: rustc's E0659
        // is reported where the name is used, and the caller that wants to say
        // so asks [`ambiguous_name`](Resolution::ambiguous_name) first.
        if self.ambiguous_name(module, name, Namespace::Type) {
            return None;
        }
        self.module(module).children.iter().find(|child| store.get_str(child.name) == Some(name))
    }

    /// A name declared in or imported into `module`, in one namespace.
    fn binding(&self, store: &Store, module: ModuleId, name: &str, ns: Namespace) -> Option<&Name> {
        // One name two globs disagree about is bound to nothing: it is an error
        // only where a body uses it.
        if self.ambiguous_name(module, name, ns) {
            return None;
        }
        let scope = self.module(module);
        let names = if ns == Namespace::Type { &scope.types } else { &scope.values };
        // A name a block declared is in scope inside that block and the items it
        // declares, and nowhere else: it is not the module's name, so the
        // module's own lookups never see it ([`Resolution::nested_name`] is how a
        // body asks).
        names.iter().find(|entry| entry.owner.is_none() && store.get_str(entry.name) == Some(name))
    }

    /// Whether `owner`'s own block already declares `name` in this namespace:
    /// rustc's `E0428` inside one body, and nothing at all between two bodies.
    fn nested_taken(&self, store: &Store, module: ModuleId, name: &str, ns: Namespace, owner: DefId, block: Option<(FileId, u32)>) -> bool {
        if name == "_" {
            return false;
        }
        let scope = self.module(module);
        let names = if ns == Namespace::Type { &scope.types } else { &scope.values };
        // A name a block declares collides inside that block and nowhere else: two
        // arms that each declare `FN` are two blocks one body holds, which rustc
        // accepts, and a name written in the body itself is a third block that
        // shadows them both.
        names.iter().any(|entry| {
            entry.owner == Some(owner)
                && store.get_str(entry.name) == Some(name)
                && self.block_scoped.get(&entry.def).copied() == block
        })
    }

    /// The item a body's own name names, in one namespace: the innermost block's
    /// declaration wins, then the block around it, then the item that holds both.
    /// `None` leaves the module's names — and the prelude's — to answer.
    pub fn nested_name(
        &self,
        store: &Store,
        module: ModuleId,
        name: &str,
        ns: Namespace,
        owner: DefId,
        blocks: &[(FileId, u32)],
    ) -> Option<DefId> {
        let scope = self.module(module);
        let names = if ns == Namespace::Type { &scope.types } else { &scope.values };
        let mut at = Some(owner);
        while let Some(current) = at {
            if let Some(entry) = names.iter().find(|entry| {
                entry.owner == Some(current)
                    && store.get_str(entry.name) == Some(name)
                    // A name an expansion declared lives in the block it declared it
                    // in, and in no block that merely sits in the same body: the
                    // caller names the blocks it has open, and a name from another
                    // invocation's block is not one of them.
                    && match self.block_scoped.get(&entry.def) {
                        Some(block) => blocks.contains(block),
                        None => true,
                    }
            }) {
                return Some(entry.def);
            }
            at = self.nested.get(&current).copied();
        }
        None
    }

    /// Whether `want` is `owner` or an item that encloses it: the chain a block's
    /// declarations reach along.
    fn owner_reaches(&self, owner: Option<DefId>, want: DefId) -> bool {
        let mut at = owner;
        while let Some(current) = at {
            if current == want {
                return true;
            }
            at = self.nested.get(&current).copied();
        }
        false
    }

    /// The item a bare name names in `module`, if the module declares or imports
    /// one in the value namespace.
    pub fn lookup_value(&self, store: &Store, module: ModuleId, name: &str) -> Option<DefId> {
        self.binding(store, module, name, Namespace::Value).map(|entry| entry.def)
    }

    /// The block an expansion declared this item in, when one did: the scope its
    /// name belongs to, and the only place it belongs.
    pub fn block_of(&self, def: DefId) -> Option<(FileId, u32)> {
        self.block_scoped.get(&def).copied()
    }

    /// A module-level constant or static by def.
    pub fn value_item(&self, def: DefId) -> Option<&ValueItem> {
        self.values.iter().find(|item| item.def == def)
    }

    /// What a value-namespace def is called in a diagnostic, in rustc's words:
    /// its notes read "a constant named `C`", "a static named `S`", "a function
    /// named `f`".
    pub fn value_kind_word(&self, store: &Store, def: DefId) -> &'static str {
        match store.defs.get(def as usize).map(|row| row.kind) {
            Some(def_kind::CONST) => match self.value_item(def) {
                Some(item) if item.is_static => "static",
                _ => "constant",
            },
            Some(def_kind::FN) | Some(def_kind::METHOD) => "function",
            _ => "value",
        }
    }

    /// What a type-namespace def is called in a diagnostic, in rustc's words: its
    /// notes read "a trait named `T`", "a type alias named `A`", "a struct named
    /// `S`". A name that is a type answers a call only when it is a constructor,
    /// so the word is what tells a reader where the name they wrote went.
    pub fn type_kind_word(&self, store: &Store, def: DefId) -> &'static str {
        match store.defs.get(def as usize).map(|row| row.kind) {
            Some(def_kind::TRAIT) => "trait",
            Some(def_kind::ALIAS) => "type alias",
            Some(def_kind::STRUCT) => "struct",
            Some(def_kind::UNION) => "union",
            Some(def_kind::ENUM) => "enum",
            Some(def_kind::MOD) => "module",
            _ => "type",
        }
    }

    /// The item a *type* name names in `module`, if the module declares or
    /// imports one.
    pub fn lookup_type(&self, store: &Store, module: ModuleId, name: &str) -> Option<DefId> {
        self.binding(store, module, name, Namespace::Type).map(|entry| entry.def)
    }

    /// The module a submodule name names, from `module`.
    pub fn child_module(&self, store: &Store, module: ModuleId, name: &str) -> Option<ModuleId> {
        self.child(store, module, name).map(|child| child.module)
    }

    /// The crate root's module id.
    pub fn root(&self) -> ModuleId {
        0
    }

    /// The module a bare name names in `module`, if the module declares or
    /// imports one.
    pub fn lookup_module(&self, store: &Store, module: ModuleId, name: &str) -> Option<ModuleId> {
        self.child(store, module, name).map(|child| child.module)
    }

    /// Whether `name` in `module` is one two globs landed on with different
    /// targets. It is not bound at all, and rustc's `E0659` is reported where a
    /// body uses it rather than where either glob was written.
    pub fn ambiguous_name(&self, module: ModuleId, name: &str, ns: Namespace) -> bool {
        self.ambiguous.iter().any(|(at, seen, namespace)| *at == module && *namespace == ns && seen == name)
    }

    /// The enum and variant index a bare name in `module` means, brought there by
    /// an explicit `use a::E::V;` or by a glob: both bind the variant, and the
    /// explicit import is the one that wins, as it does over any glob.
    pub fn variant_binding(&self, module: ModuleId, name: &str) -> Option<(DefId, u32)> {
        self.variant_imports
            .iter()
            .chain(self.glob_variants.iter())
            .find(|(at, seen, _, _)| *at == module && seen == name)
            .map(|(_, _, def, index)| (*def, *index))
    }

    /// Whether an explicit `use a::E::V;` bound `name` in `module`.
    fn variant_imported(&self, module: ModuleId, name: &str) -> bool {
        self.variant_imports.iter().any(|(at, seen, _, _)| *at == module && seen == name)
    }

    /// One function's signature, or `None` for a def that is not a function.
    pub fn sig(&self, def: DefId) -> Option<&FnSig> {
        self.sigs.get(def)
    }

    /// One struct or enum's definition.
    pub fn adt(&self, def: DefId) -> Option<&AdtDef> {
        self.adts.get(def)
    }

    pub fn adt_name(&self, def: DefId) -> Option<&str> {
        self.adt(def).map(|adt| adt.name.as_str())
    }

    /// Register an ADT and its layout for a def the checker synthesised — a
    /// closure's environment — replacing whatever an earlier call wrote for it. A
    /// closure body projects into its environment while the capture list is still
    /// being discovered, so the row exists empty first and is filled in once the
    /// body has been checked.
    pub fn set_adt(&mut self, def: DefId, adt: AdtDef) {
        let layout = layout_from_adt(&adt);
        match self.adts.get_mut(def) {
            Some(row) => *row = adt,
            None => self.adts.push(def, adt),
        }
        match self.layouts.get_mut(def) {
            Some(row) => *row = layout,
            None => self.layouts.push(def, layout),
        }
    }

    /// One ADT's layout.
    pub fn layout(&self, def: DefId) -> Option<&AdtLayout> {
        self.layouts.get(def)
    }

    /// How a diagnostic names a type: a primitive's own spelling, or the ADT's
    /// declared name.
    /// An element under this module's spelling: a container element is the
    /// store's row and keeps the placeholder `ElemTy::name` gives it.
    fn ty_name_in(&self, elem: ElemTy) -> String {
        match elem.inline_ty() {
            Some(ty) => self.ty_name(ty),
            None => elem.name(),
        }
    }

    /// [`Resolution::ty_name`] with the store in reach, for the two shapes whose names
    /// live in a table this function can read: a tuple's members and an array whose
    /// element is itself a tuple. Everything else delegates, because a decl order that
    /// names a `Box`, a closure or a captured address is better served by whichever
    /// caller wants it — an arm no call site can reach is a claim nobody checks.
    ///
    /// A caller without a store asks [`Resolution::ty_name`] and gets `{tuple}` for a
    /// tuple rather than a wrong name; the bound-failure sentence is the caller that
    /// can always have one, and rustc names the members there.
    pub fn ty_name_with(&self, store: &Store, ty: Ty) -> String {
        match ty {
            Ty::Tuple(index) => match store.tuple_of(index) {
                Some(elements) => {
                    let listed: Vec<String> = elements.iter().map(|element| self.ty_name_with(store, *element)).collect();
                    match elements.len() {
                        1 => format!("({},)", listed[0]),
                        _ => format!("({})", listed.join(", ")),
                    }
                }
                None => "{tuple}".to_owned(),
            },
            // An element carried inline is the only one `ty_name_in` can see, so a
            // tuple element is where `[{tuple}; 2]` came from.
            Ty::Array { elem, len } => match elem.inline_ty() {
                Some(element) => format!("[{}; {len}]", self.ty_name_with(store, element)),
                None => format!("[{}; {len}]", self.ty_name(elem.ty(store))),
            },
            other => self.ty_name(other),
        }
    }

    pub fn ty_name(&self, ty: Ty) -> String {
        match ty {
            Ty::Adt(def) => self.adt_name(def).unwrap_or("{struct}").to_owned(),
            // A closure, a pointer signature and a function item are named by the
            // checker, which holds the store their rows live in; here they keep the
            // spellings `Ty::name` gives them.
            Ty::Ref { def, mutable: false } => format!("&{}", self.adt_name(def).unwrap_or("{struct}")),
            Ty::Ref { def, mutable: true } => format!("&mut {}", self.adt_name(def).unwrap_or("{struct}")),
            // A trait object is named by the trait it carries: `&dyn Error`, not
            // `&dyn {trait}`, because the trait is the whole of what the diagnostic
            // is telling a reader about.
            Ty::Dyn { def, mutable, owned, markers } => {
                let trait_name = self.trait_name_of(def);
                let markers = markers.suffix();
                match (owned, mutable) {
                    (true, _) => format!("Box<dyn {trait_name}{markers}>"),
                    (false, false) => format!("&dyn {trait_name}{markers}"),
                    (false, true) => format!("&mut dyn {trait_name}{markers}"),
                }
            }
            // A container is named by its element under this module's own spelling,
            // so a diagnostic that ends at a field's type reads `[MaybeUninit<u8>; 40]`
            // rather than `[{struct}; 40]`: `Ty::name` renders an element it cannot
            // see into as `{struct}`, and a store is not needed for the ones here.
            Ty::Array { elem, len } => format!("[{}; {len}]", self.ty_name_in(elem)),
            Ty::Slice { elem, mutable: false } => format!("&[{}]", self.ty_name_in(elem)),
            Ty::Slice { elem, mutable: true } => format!("&mut [{}]", self.ty_name_in(elem)),
            Ty::Vec { elem } => format!("Vec<{}>", self.ty_name_in(elem)),
            Ty::Option { elem } => format!("Option<{}>", self.ty_name_in(elem)),
            Ty::BoxSlice { elem } => format!("Box<[{}]>", self.ty_name_in(elem)),
            // An instantiation is named by its template and its arguments —
            // `MaybeUninit<u8>`, not `{struct}` — because the type is the whole of
            // what a diagnostic like `field `bytes` has type `[MaybeUninit<u8>; 40]`
            // is telling a reader. An argument this cannot spell keeps its own
            // spelling rather than making the whole name anonymous.
            Ty::App(id) => match self.apps.get(id as usize) {
                Some((def, args)) => {
                    let name = self.adt_name(*def).unwrap_or("{struct}").to_owned();
                    match args.is_empty() {
                        true => name,
                        false => {
                            let listed: Vec<String> = args.iter().map(|arg| self.ty_name(*arg)).collect();
                            format!("{name}<{}>", listed.join(", "))
                        }
                    }
                }
                None => "{struct}".to_owned(),
            },
            Ty::AppRef { app, mutable } => {
                let pointee = self.ty_name(Ty::App(app));
                match mutable {
                    true => format!("&mut {pointee}"),
                    false => format!("&{pointee}"),
                }
            }
            // A settled opaque is named by the type it settled to; an
            // unsettled one keeps the spelling the source wrote.
            Ty::Opaque(id) => match self.opaques.get(id as usize).and_then(|info| info.settled) {
                Some(ty) => self.ty_name(ty),
                None => "impl Trait".to_owned(),
            },
            other => other.name(),
        }
    }

    /// The opaque row `def`'s return type carries, when `def` declares one:
    /// the item pass checks such owners first so their concrete type is
    /// settled before a caller's body reads it.
    pub fn opaque_of(&self, def: DefId) -> Option<u32> {
        self.opaques.iter().position(|info| info.owner == def).map(|id| id as u32)
    }

    /// Whether any opaque return type is still waiting for its declaring
    /// body to be checked. The item pass retries a body that met one rather
    /// than compiling it against a type nobody has named yet.
    pub fn has_unsettled_opaque(&self) -> bool {
        self.opaques.iter().any(|info| info.settled.is_none())
    }

    /// The method or associated function `name` on `self_def`, if the crate has
    /// one. The lookup is by name alone: this build declares no traits, so there
    /// is one method namespace per type.
    /// Record a method under the head of its self type, which is what a call is
    /// looked up by.
    pub fn push_method(&mut self, method: Method) {
        let head = self.head(method.self_ty);
        self.methods.push(method, head);
    }

    pub fn method(&self, self_def: DefId, name: &str) -> Option<&Method> {
        self.methods.named(self_def, name)
    }

    /// Whether a caller in module `from` may name `method`: a private method is
    /// reachable only from the module that declares it and its descendants, which
    /// is rustc's `E0624`.
    pub fn method_visible(&self, method: &Method, from: ModuleId) -> bool {
        self.visible(&method.vis, method.at, from)
    }

    /// The module a path's first segment starts from: `crate` is the root,
    /// `self` this module, `super` its parent — repeated as written — and any
    /// other name resolves in `from` itself, which is what a uniform path means.
    ///
    /// The segments consumed by `crate`/`self`/`super` are returned with the
    /// module so the caller can walk what is left.
    fn start(&self, store: &Store, from: ModuleId, segments: &[String], leading: bool, span: Span) -> Result<(ModuleId, usize), PathError> {
        let _ = span;
        if segments.is_empty() {
            return Ok((from, 0));
        }
        // A leading `::` is carried as its own first segment, so every position —
        // a type, an expression, a pattern — answers it the same way: it names a
        // crate, and it is the *crate*, not a module of the caller's that happens to
        // share the name. That distinction is why `$crate` in a macro re-read from
        // another crate's metadata is written `::dep` rather than `dep`: a module
        // called `dep` at the call site must not answer it.
        if segments[0] == "::" {
            let named = segments.get(1).cloned().unwrap_or_default();
            return match self.crate_root_named(store, &named) {
                Some(root) => Ok((root, 2)),
                None => Err(PathError {
                    code: Code::RESOLVE_FAILED,
                    message: format!("a path starting with `::` names a crate, and `{named}` is not one this build can name"),
                }),
            };
        }
        if leading {
            // `::name` is a crate's name and nothing else. The keywords are not
            // crate names: rustc refuses a global path that starts with one, and it
            // is a resolve failure rather than an unresolved import.
            if matches!(segments[0].as_str(), "crate" | "self" | "super") {
                return Err(PathError {
                    code: Code::RESOLVE_FAILED,
                    message: format!("global paths cannot start with `{}`", segments[0]),
                });
            }
            return match self.crate_root_named(store, &segments[0]) {
                Some(root) => Ok((root, 1)),
                None => Err(PathError {
                    code: Code::RESOLVE_FAILED,
                    message: format!(
                        "a path starting with `::` names a crate, and `{}` is not one this build can name",
                        segments[0]
                    ),
                }),
            };
        }
        let mut module = from;
        let mut consumed = 0;
        // A keyword names a start, not a step: `crate::a` is legal and
        // `crate::crate::a` is rustc's "`crate` in paths can only be used in start
        // position" — so at most one `crate`/`self`, or a run of `super`s, is
        // consumed here and anything after that is an ordinary name.
        match segments[0].as_str() {
            "crate" => {
                module = CRATE_ROOT;
                consumed = 1;
            }
            "self" => consumed = 1,
            "super" => {
                while consumed < segments.len() && segments[consumed] == "super" {
                    match self.module(module).parent {
                        Some(parent) => {
                            module = parent;
                            consumed += 1;
                        }
                        None => {
                            return Err(PathError {
                                code: Code::RESOLVE_FAILED,
                                message: "too many leading `super` keywords".to_owned(),
                            })
                        }
                    }
                }
            }
            _ => {}
        }
        if consumed == 0 && self.ambiguous_name(module, &segments[0], Namespace::Type) {
            return Err(PathError { code: Code::AMBIGUOUS_GLOB, message: format!("`{}` is ambiguous", segments[0]) });
        }
        if consumed == 0 && self.child(store, module, &segments[0]).is_none() {
            // A first segment that names no module here may name a crate this
            // compiler ships: `core` and `std` are resolved from the floor rather
            // than from metadata this build does not read.
            if let Some(root) = self.floor_root(&segments[0]) {
                module = root;
                consumed = 1;
            }
        }
        let _ = store;
        Ok((module, consumed))
    }

    /// Walk `segments` as modules, starting at `module`, and return where they
    /// land. Each step is checked for visibility from `from`, the module the
    /// path was written in.
    fn walk_modules(
        &self,
        store: &Store,
        mut module: ModuleId,
        segments: &[String],
        from: ModuleId,
    ) -> Result<ModuleId, PathError> {
        for segment in segments {
            if let Some(error) = Self::keyword_in_step(segment) {
                return Err(error);
            }
            if self.ambiguous_name(module, segment, Namespace::Type) {
                return Err(PathError { code: Code::AMBIGUOUS_GLOB, message: format!("`{segment}` is ambiguous") });
            }
            let Some(child) = self.child(store, module, segment) else {
                // A name a dependency exports and its image withholds — a module a
                // `pub use` reached through a private one — is not a module this
                // crate may walk through, and the refusal names the shape rather
                // than claiming the name does not exist.
                if let Some(reason) = self.extern_reason(module, segment) {
                    return Err(PathError { code: Code::UNSUPPORTED, message: reason });
                }
                return Err(PathError {
                    code: Code::RESOLVE_FAILED,
                    message: format!(
                        "could not find `{segment}` in `{}`",
                        self.module_name(module)
                    ),
                });
            };
            if !self.visible(&child.vis, module, from) {
                return Err(PathError {
                    code: Code::PRIVATE_ITEM,
                    message: format!("module `{segment}` is private"),
                });
            }
            // A module the surface declares and this crate's splice left out is not
            // a module the crate has: the answer names the fragment that owes it
            // rather than resolving into a module the emitted crate does not
            // contain, which would leave the disagreement to surface wherever the
            // path is used.
            if let Some((_, fragment)) = self.unspliced.iter().find(|(id, _)| *id == child.module) {
                return Err(PathError {
                    code: Code::UNSUPPORTED,
                    message: format!(
                        "`{}` is the module the `{fragment}` fragment declares, and this crate's surface was spliced without that fragment",
                        self.module_name(child.module)
                    ),
                });
            }
            module = child.module;
        }
        Ok(module)
    }

    /// The path a program writes for `def`, for the image to spell a type or a trait
    /// the **floor** declares: every module name on the chain, the shipped crate's own
    /// root included (`core::ops::Add`, `core::fmt::Formatter`), then the item's name.
    ///
    /// [`Resolution::module_name`] stops at the first module with no parent, which
    /// for a shipped crate's root is that crate itself — the name a dependent has to
    /// write. This keeps it. A def at this crate's own root has no prefix.
    pub fn item_path_of(&self, store: &Store, def: DefId) -> Option<String> {
        let name = store.get_str(store.defs.get(def as usize)?.name)?.to_owned();
        let mut parts: Vec<String> = Vec::new();
        let mut cursor = Some(self.module_of(def));
        while let Some(id) = cursor {
            let scope = self.module(id);
            if !scope.name.is_empty() {
                parts.push(scope.name.clone());
            }
            cursor = scope.parent;
        }
        parts.reverse();
        parts.push(name);
        Some(parts.join("::"))
    }

    /// How a diagnostic names a module: `crate` for the root, and the full path
    /// below it otherwise.
    ///
    /// The root segment of the shipped surface is spelled the way a crate spells
    /// it, not the way this compiler keeps it: the `alloc` crate is a module of the
    /// crate root named `__busty_alloc_crate`, and a refusal that said so would name
    /// an internal symbol at a program that wrote `use alloc::…`.
    pub fn module_name(&self, module: ModuleId) -> String {
        let mut parts: Vec<String> = Vec::new();
        let mut cursor = Some(module);
        while let Some(id) = cursor {
            let scope = self.module(id);
            if let Some(parent) = scope.parent {
                parts.push(scope.name.clone());
                cursor = Some(parent);
            } else {
                break;
            }
        }
        if parts.is_empty() {
            return "the crate root".to_owned();
        }
        parts.reverse();
        let mut out = parts.join("::");
        // Each shipped sysroot crate is a root module under an internal name, and
        // each is spelled here the way a program spells it. `proc_macro` is bound by
        // `extern crate proc_macro;` and never reached by a bare path (rustc keeps it
        // out of the extern prelude), but a member this build does not implement is
        // still reported against the crate the program wrote.
        for (internal, spelled) in [("__busty_alloc_crate", "alloc"), ("__busty_proc_macro_crate", "proc_macro")] {
            if let Some(rest) = out.strip_prefix(internal) {
                out = format!("{spelled}{rest}");
                break;
            }
        }
        out
    }

    /// Resolve a path whose last segment names an item in `ns`, from the module
    /// `from`. Every segment before the last names a module.
    pub fn item_path(
        &self,
        store: &Store,
        from: ModuleId,
        segments: &[String],
        leading: bool,
        ns: Namespace,
        span: Span,
    ) -> Result<DefId, PathError> {
        let (start, consumed) = self.start(store, from, segments, leading, span)?;
        let rest = &segments[consumed..];
        let Some((last, prefix)) = rest.split_last() else {
            return Err(PathError {
                code: Code::RESOLVE_FAILED,
                message: format!("`{}` names a module, not a value", segments.join("::")),
            });
        };
        let module = self.walk_modules(store, start, prefix, from)?;
        if self.ambiguous_name(module, last, ns) {
            return Err(PathError { code: Code::AMBIGUOUS_GLOB, message: format!("`{last}` is ambiguous") });
        }
        let Some(entry) = self.binding(store, module, last, ns) else {
            // A name a dependency exports and its image cannot carry is the one
            // case where "cannot find" is false: the shape that withheld it is
            // named instead, exactly as an import of it is.
            if let Some(reason) = self.extern_reason(module, last) {
                return Err(PathError { code: Code::UNSUPPORTED, message: reason });
            }
            // A name under a module this build ships and has not built is not a
            // name that does not exist: rustc resolves `std::slice::from_raw_parts`
            // and this build refuses it, so `E0425 cannot find value` stated
            // something false about a legal program and left a build system a code
            // it reads as a broken crate. The import path said this already
            // ([`Resolution::import_leaf`]); a *path* — a call's callee, a constant
            // read, a type's name — went through to the missing-name arm.
            if self.is_floor(module) {
                let written = segments.join("::");
                return Err(PathError {
                    code: Code::UNSUPPORTED,
                    message: format!(
                        "a path to `{written}` is not implemented in this build: `{}` ships as a module and `{last}` is not built in it yet{}",
                        self.module_name(module),
                        not_built_reason(&written)
                    ),
                });
            }
            // A missing type is `E0425`, the same code as a missing value: rustc
            // reports both from one resolution error (probed on 1.96 for a field
            // type, a parameter, a return type and a qualified field type).
            let code = match ns {
                Namespace::Type => Code::TYPE_NOT_FOUND,
                Namespace::Value => Code::NAME_NOT_FOUND,
            };
            let what = match ns {
                Namespace::Type => "type",
                Namespace::Value => "value",
            };
            return Err(PathError { code, message: format!("cannot find {what} `{last}` in this scope") });
        };
        if !self.visible(&entry.vis, module, from) {
            return Err(PathError {
                code: Code::PRIVATE_ITEM,
                message: format!("{} `{last}` is private", noun_of(self, store, entry.def)),
            });
        }
        Ok(entry.def)
    }

    /// Resolve a path whose segments all name modules, from the module `from`.
    /// The caller wants to know whether a prefix is a real module path at all —
    /// a struct literal asks this to tell `m::Missing` (a module that exists, no
    /// struct in it) from `nosuch::Missing` (no module either).
    ///
    /// `Ok` is a module this crate's surface carries the text for: a module a
    /// fragment declares and the splice left out is refused by fragment name, so
    /// the answer cannot name a module the emitted crate does not contain.
    pub fn module_path(
        &self,
        store: &Store,
        from: ModuleId,
        segments: &[String],
        leading: bool,
        span: Span,
    ) -> Result<ModuleId, PathError> {
        let (start, consumed) = self.start(store, from, segments, leading, span)?;
        self.walk_modules(store, start, &segments[consumed..], from)
    }

    /// What a struct literal's path named instead of a struct, when it named
    /// something at all: `"module"` or `"function"`, which rustc reports as
    /// `E0574` rather than as a name that does not exist.
    pub fn non_struct_kind(&self, store: &Store, from: ModuleId, segments: &[String]) -> Option<&'static str> {
        let (start, consumed) = self.start(store, from, segments, false, Span::DUMMY).ok()?;
        if self.walk_modules(store, start, &segments[consumed..], from).is_ok() {
            return Some("module");
        }
        let (last, prefix) = segments[consumed..].split_last()?;
        let at = self.walk_modules(store, start, prefix, from).ok()?;
        if self.binding(store, at, last, Namespace::Value).is_some() {
            return Some("function");
        }
        None
    }

    /// Whether the reading module `from` may see a field of `owner`, declared with
    /// `vis`. rustc's E0616 is this check, made at every field access.
    pub fn can_read_field(&self, _store: &Store, owner: DefId, vis: FieldVis, from: ModuleId) -> bool {
        let at = self.module_of(owner);
        match vis {
            FieldVis::Public | FieldVis::Crate => true,
            FieldVis::Private => self.modules.is_ancestor(at, from),
            FieldVis::Super => self.module(at).parent.is_some_and(|parent| self.modules.is_ancestor(parent, from)),
        }
    }

    /// Resolve a path that names an item, printing what went wrong: the shape a
    /// type checker asks for when it has no second reading to try.
    pub fn item_at(
        &self,
        store: &Store,
        from: ModuleId,
        segments: &[String],
        ns: Namespace,
        span: Span,
        diags: &mut Diags,
    ) -> Option<DefId> {
        match self.item_path(store, from, segments, false, ns, span) {
            Ok(def) => Some(def),
            Err(error) => {
                diags.error(error.code, span, error.message);
                None
            }
        }
    }

    /// The trait a name names, if the crate declares one.
    pub fn lookup_trait(&self, store: &Store, name: &str) -> Option<&TraitDef> {
        if let Some(found) =
            self.traits.iter().find(|trait_def| store.get_str(store.defs[trait_def.def as usize].name) == Some(name))
        {
            return Some(found);
        }
        // A trait the crate does not declare but the prelude provides: `From` is
        // nameable, plain or through `core::fmt::`-style path, and an `impl` of it
        // carries its methods like any other impl.
        let last = name.rsplit("::").next().unwrap_or(name);
        let qualifier = name.strip_suffix(last).map(|head| head.trim_end_matches("::")).unwrap_or("");
        if builtin_trait(last) && (qualifier.is_empty() || builtin_trait_module(qualifier)) {
            return self.traits.iter().find(|trait_def| {
                trait_def.name == last && store.get_str(store.defs[trait_def.def as usize].name) == Some(last)
            });
        }
        None
    }

    /// How a trait is spelled in a diagnostic, by its def.
    pub fn trait_name_of(&self, def: DefId) -> String {
        self.trait_of(def).map(|declared| declared.name.clone()).unwrap_or_else(|| "{trait}".to_owned())
    }

    /// Whether `ty` implements one of the prelude's traits by name — `Copy`,
    /// `Clone`, `PartialEq` — which is what a `#[derive(…)]` writes and what a
    /// value's copy, comparison and clone are keyed by.
    pub fn implements_builtin(&self, store: &Store, ty: Ty, name: &str) -> bool {
        // Keyed on the synthesised row, not the name: a crate that declares its own
        // `trait Copy {}` has a row of the same name and is not the marker.
        match self.traits.iter().find(|decl| decl.builtin && decl.name == name) {
            Some(decl) => self.implements(store, ty, decl.def),
            None => false,
        }
    }

    /// The synthesised row of a prelude trait, when an `impl` of the name exists —
    /// what a comparison is keyed on, because a crate's own `trait PartialEq` is a
    /// different trait with the same name.
    /// The builtin trait row for `name`, materialising it if this crate has not
    /// named it yet. A row is synthesised on first mention, so a caller reading a
    /// trait by path — `<u8 as core::convert::TryFrom<i64>>::Error` in a crate that
    /// never writes `TryFrom` anywhere else — meets a row that does not exist yet
    /// and has no way to create one itself.
    pub fn ensure_builtin_trait(&mut self, store: &mut Store, name: &str) -> Option<DefId> {
        if !builtin_trait(name) {
            return None;
        }
        Some(ensure_builtin_trait(store, self, name))
    }

    pub fn builtin_trait_def(&self, name: &str) -> Option<DefId> {
        self.traits.iter().find(|decl| decl.builtin && decl.name == name).map(|decl| decl.def)
    }

    /// The def of a trait rustc's prelude carries, by its bare name, made on
    /// demand. `None` for a name the prelude does not name.
    ///
    /// A prelude trait reaches a `Trait::method(…)` path with no `use` to bind it
    /// and no `impl` to materialise its row first — `Default::default()`,
    /// `ToString::to_string(&v)`. The prelude flag is the whole gate: `Borrow` is
    /// not in it, so a bare `Borrow::borrow` stays the `E0433` rustc reports.
    pub fn prelude_trait_def(&mut self, store: &mut Store, name: &str) -> Option<DefId> {
        if !prelude_trait_name(name) {
            return None;
        }
        Some(ensure_builtin_trait(store, self, name))
    }

    /// The receiver shape of one member of a trait, when the trait names that
    /// member: `Some(None)` for an associated function that takes no receiver.
    ///
    /// A provided member the row does not declare still belongs to the trait, and
    /// the area carrying the trait writes rustc's own signature for it — the same
    /// table an `impl` override is judged against. `ToString::to_string` is one.
    pub fn trait_member_receiver(
        &mut self,
        store: &mut Store,
        trait_def: DefId,
        item: &str,
    ) -> Option<Option<ReceiverKind>> {
        let decl = self.trait_of(trait_def)?.clone();
        trait_member_signature(store, self, &decl, item).map(|(receiver, _, _)| receiver)
    }

    /// What a subject yields under `IntoIterator`, for the shapes this build's `for`
    /// lowering walks directly: a `Vec<T>` and a `[T; N]` yield their element. Those
    /// shapes are the trait's impls here — there is no `impl` block to write them in,
    /// since `Vec` is intrinsic and `[T; N]` needs a const parameter — so this is
    /// also the answer `implements` gives for the trait. A `&[T]` yields `&T`, which
    /// is not the by-value item this build's slice iteration binds, so it is left
    /// out rather than answered with the wrong type.
    fn builtin_iter_item(&self, ty: Ty) -> Option<Ty> {
        match ty {
            // A container element's own type is the store's row, so this answers
            // only the inline ones: a `Vec<Vec<T>>` yields no item the projection
            // can name here, which is a refusal and never a wrong type.
            Ty::Vec { elem } => elem.inline_ty(),
            Ty::Array { elem, .. } => elem.inline_ty(),
            _ => None,
        }
    }

/// The element a sequence carries, read out of the store's pointee table: the
/// shapes [`Resolution::builtin_iter_item`] cannot answer without a `Store` —
/// a reference an element row names (`Vec<&i64>`), a container of containers.
fn elem_item(store: &Store, ty: Ty) -> Option<Ty> {
    match ty {
        Ty::Vec { elem } | Ty::Array { elem, .. } => Some(elem.ty(store)),
        _ => None,
    }
}

    /// The element a range *value* iterates, when `ty` is one of the floor's range
    /// types rustc walks: `Range<T>`, `RangeFrom<T>` and `RangeInclusive<T>`. The
    /// two shapes with an unwritten end (`RangeTo`, `RangeToInclusive`) and
    /// `RangeFull` are not iterators in rustc and name no element here. A range is
    /// an application in this build rather than a builtin kind, so it is read by
    /// the def the floor declares and not by a shape the `for` lowering knows.
    pub fn range_iter_item(&self, ty: Ty) -> Option<Ty> {
        let (def, args) = self.decompose(ty)?;
        if args.len() != 1 || !self.is_floor(self.module_of(def)) {
            return None;
        }
        match self.adt_name(def)? {
            "Range" | "RangeFrom" | "RangeInclusive" => args.first().copied(),
            _ => None,
        }
    }

    /// Whether a value of `ty` is copied rather than moved: the `Copy` marker's
    /// impl *for this instantiation*.
    /// Whether a value of `ty` is *copied* rather than *moved*: one recursion over
    /// `Ty`, and the only answer to that question in the compiler.
    ///
    /// A value that owns an allocation is never `Copy` — a copy of it is two owners
    /// of one buffer, and whichever released first would leave the other dangling —
    /// so the shapes that own one answer false by their own shape, not by a list of
    /// heads a caller has to keep up to date: `String`, every spelling of `Vec`, of
    /// `Box`, and the owning `dyn`. An aggregate answers by its members: a tuple, an
    /// array, an `Option`, and a struct or enum through the `impl Copy` the crate
    /// wrote (which `#[derive(Copy)]` only gets once every field has been checked,
    /// so a struct holding a buffer has no such impl to find).
    ///
    /// Anything this build cannot see through — an open parameter or generic
    /// argument, an unresolved application, a projection, an unsettled opaque —
    /// answers **false**. A copy is a claim about an allocation, and a shape nothing
    /// has settled cannot make it.
    ///
    /// The struct arm asks the *instantiation*: `copies` answers by head — an impl
    /// exists at all — and the head is not enough, because `impl<T: Copy> Copy for
    /// W<T>` covers `W<u64>` and not `W<String>`, and reading the template alone
    /// would copy a `String` twice. The bound is what `implements` checks, so the
    /// second question is asked there.
    pub fn is_copy(&self, store: &Store, ty: Ty) -> bool {
        match ty {
            // One buffer behind these words; a copy hands it to a second owner.
            Ty::String
            | Ty::Vec { .. }
            | Ty::Box(_)
            | Ty::BoxUnsized(_)
            | Ty::BoxSlice { .. }
            | Ty::BoxStr
            | Ty::Dyn { owned: true, .. } => false,
            // The text family shares one head, so the head cannot answer this: `&str`
            // is a copyable pair, `&mut str` is a mutable borrow like any other, and
            // the bare `str` is unsized and never a value — rustc's E0277 for
            // `fn f<T: Copy>(x: &T)` given a `&str` is about the pointee, not the
            // reference.
            Ty::StrMut | Ty::StrPointee | Ty::DynPointee { .. } => false,
            // A number, a `char`, a `bool`, and the shapes that name storage someone
            // else owns: a word or two that copies no owner.
            Ty::Bool
            | Ty::Char
            | Ty::Int(_)
            | Ty::Float(_)
            | Ty::IntVar(_)
            | Ty::FloatVar(_)
            | Ty::Unit
            | Ty::Never
            | Ty::Ref { .. }
            | Ty::PrimRef { .. }
            | Ty::AppRef { .. }
            | Ty::RefTo { .. }
            | Ty::ParamRef { .. }
            | Ty::GenRef { .. }
            | Ty::AssocRef { .. }
            | Ty::RawPtr { .. }
            | Ty::OptRef { .. }
            | Ty::Slice { .. }
            | Ty::Str
            | Ty::Ptr(_)
            | Ty::FnPtr(_)
            | Ty::FnItem(_)
            // `&dyn Trait` / `&mut dyn Trait`: two words naming an object someone else
            // owns. The owning spelling is `Box<dyn Trait>` and answers above.
            | Ty::Dyn { owned: false, .. } => true,
            // An array and an `Option` are their element's answer: a length and a
            // tag own nothing.
            Ty::Array { elem, .. } | Ty::ArrayParam { elem, .. } | Ty::Option { elem } => {
                self.is_copy(store, elem.ty(store))
            }
            // A tuple is `Copy` exactly when each of its members is, which is
            // rustc's builtin impl.
            Ty::Tuple(index) => match store.tuple_of(index) {
                Some(elements) => elements.iter().all(|member| self.is_copy(store, *member)),
                None => false,
            },
            Ty::Adt(_) | Ty::App(_) => match (self.builtin_trait_def("Copy"), self.head(ty)) {
                (Some(copy_marker), Ty::Adt(def)) => self.copies.contains(&def) && self.implements(store, ty, copy_marker),
                _ => false,
            },
            // A closure copies when its environment does: a capture that was written
            // to, or that was taken by value and owns something, is one environment
            // two copies would share.
            Ty::Closure(id) => match store.closures.get(id as usize) {
                Some(row) => row
                    .captures
                    .iter()
                    .all(|capture| !capture.mutable && (capture.by_ref || self.is_copy(store, capture.ty))),
                None => false,
            },
            // A shape nothing has settled, and a const argument that is not a value
            // at all.
            Ty::Param(_) | Ty::GenVar(_) | Ty::Assoc(_) | Ty::Opaque(_) | Ty::Const(_) | Ty::ConstParam(_) => false,
        }
    }

    /// The trait a bound or an `impl` header names, resolved from the module the
    /// item was written in: a bare name, a module-qualified path (`private::Sealed`,
    /// which is how a sealed trait is spelled), or one of the prelude's own. The
    /// path walk is what makes a private module's trait nameable from inside it and
    /// unnameable outside, which is the whole of what sealing a trait means here.
    pub fn trait_path(&self, store: &Store, from: ModuleId, path: &str) -> Option<DefId> {
        // In scope first, then the prelude, which is the order rustc resolves in:
        // a crate that declares its own `Read` means *that* one in a bound, and
        // `std::io::Read` is reached only by a path that names it. This is also how
        // an impl header resolves its trait, and the two agreeing is what makes a
        // bound and the impl that answers it the same trait — asked the other way
        // round, a name a prelude trait also has (`Read`, `Write`, `Error`) put the
        // bound on the prelude's row and the impl on the crate's, so a bound on a
        // type the crate implements was reported unsatisfied.
        let segments: Vec<String> = path.split("::").map(|part| part.to_owned()).collect();
        if let Ok(def) = self.item_path(store, from, &segments, false, Namespace::Type, Span::DUMMY) {
            if self.trait_of(def).is_some() {
                return Some(def);
            }
        }
        self.lookup_trait(store, path).map(|found| found.def)
    }

    pub fn trait_of(&self, def: DefId) -> Option<&TraitDef> {
        self.traits.iter().find(|trait_def| trait_def.def == def)
    }

    /// The impl of one of the two dereference traits for this type: `mutable`
    /// picks `DerefMut` over `Deref`.
    pub fn deref_impl(&self, ty: Ty, mutable: bool) -> Option<&DerefImpl> {
        let head = self.head(ty);
        self.derefs
            .iter()
            .find(|row| row.mutable == mutable && self.head(row.self_ty) == head)
    }

    /// The `drop` method a type's glue runs, if it implements `Drop`.
    pub fn drop_method(&self, ty: Ty) -> Option<DefId> {
        let Ty::Adt(def) = ty else { return None };
        let head = match self.head(ty) {
            Ty::Adt(head) => head,
            _ => def,
        };
        self.drops.iter().find(|(id, _)| *id == head).map(|(_, method)| *method)
    }

    pub fn trait_name(&self, store: &Store, def: DefId) -> String {
        store.get_str(store.defs.get(def as usize).map(|row| row.name).unwrap_or(0)).unwrap_or("Trait").to_owned()
    }

    /// The parameters a def declares, or an empty slice for a non-generic one.
    /// The template an instantiated def was built from, when it is one: the def
    /// whose parameter rows keep the bounds the instantiation dropped.
    pub fn instantiation_of(&self, def: DefId) -> Option<DefId> {
        self.instantiated_from.get(&def).copied()
    }

    /// Record a def's generic parameters. A def that declares none gets no row:
    /// the table is read through [`Resolution::params`], which answers `&[]` for an
    /// absent row, and an empty row per non-generic def was 98.8% of the rows on a
    /// 100k-line crate — 19,550 of 19,785 — at 32 bytes in the row vector and a
    /// hash entry each, for a list nothing could ever read differently.
    pub fn push_params(&mut self, def: DefId, params: Vec<GenericParam>) {
        if !params.is_empty() {
            self.generics.push(def, params);
        }
    }

    /// How many trailing positions of `def`'s parameter list carry a default, so a
    /// use may write fewer arguments than the list has parameters.
    pub fn defaulted_slots(&self, def: DefId) -> usize {
        self.params(def)
            .iter()
            .rev()
            .take_while(|slot| slot.default.is_some())
            .count()
    }

    /// The type arguments an instantiation needs, given the ones a use wrote: the
    /// written arguments followed by each omitted position's declared default,
    /// with the arguments already read substituted into it (`struct Pair<T, S = T>`
    /// at `Pair<i64>` is `Pair<i64, i64>`). A position that is omitted and has no
    /// default is left to the caller's `E0107`.
    pub fn fill_defaults(&mut self, store: &mut Store, def: DefId, concrete: &mut Vec<Ty>) {
        let slots = self.params(def).to_vec();
        for slot in slots.iter().skip(concrete.len()) {
            match slot.default {
                Some(default) => {
                    let filled = self.subst_shape(store, default, concrete);
                    concrete.push(filled);
                }
                None => break,
            }
        }
    }

    /// The argument list a name written with **no argument list** takes from the
    /// declaration's own defaults: `struct Proxy<T = ()>` written bare is
    /// `Proxy<()>`, while `struct Pair<T, S = T>` written bare is still rustc's
    /// `E0107` because its first position has no default.
    ///
    /// A use that writes no arguments writes no parameter scope either, so a
    /// default naming another parameter substitutes nothing into it; the list is
    /// the declaration's own, which is where rustc resolves it too. `None` after
    /// reporting the missing arguments, with the count rustc names: "at least N"
    /// when a declared default sits behind a required position, the whole list
    /// otherwise.
    pub fn bare_defaults(
        &mut self,
        store: &mut Store,
        def: DefId,
        name: &str,
        span: Span,
        diags: &mut Diags,
    ) -> Option<Vec<Ty>> {
        let expected = self.params(def).len();
        let mut concrete = Vec::with_capacity(expected);
        self.fill_defaults(store, def, &mut concrete);
        if concrete.len() == expected {
            return Some(concrete);
        }
        let required = expected - self.defaulted_slots(def);
        let count = if required < expected { format!("at least {required}") } else { expected.to_string() };
        let plural = if required == 1 { "" } else { "s" };
        diags.error(
            Code::GENERIC_ARGS,
            span,
            format!("missing generics for struct `{name}`: expected {count} generic argument{plural}, found 0"),
        );
        None
    }

    /// The tail every application of a type shares, whether its arguments were
    /// written by the crate (`Pair<i64>`) or filled from the declaration's own
    /// defaults (`Proxy`): instantiate the template, record the site the
    /// instantiation was named at — a declaration names one before the impls that
    /// answer for it are read, and the bound that breaks is reported there once
    /// they are — and refuse a value this backend cannot lay out.
    fn finish_application(
        &mut self,
        store: &mut Store,
        def: DefId,
        concrete: &[Ty],
        span: Span,
        diags: &mut Diags,
    ) -> Option<Ty> {
        match self.instantiate(store, def, concrete) {
            Some(clone) => {
                self.pending_sites.insert(clone, span);
                // Substitution composes, so the bound is measured on the
                // instance: `Pair<[i64; 40000]>` is 80000 elements although
                // every length in the source is small.
                let elements = aggregate_elements(self, Ty::Adt(clone));
                if elements > busty_store::MAX_ARRAY_LEN {
                    refusal(
                        diags,
                        span,
                        &format!(
                            "an instance holding {} elements in total (more than the {} this backend lays out)",
                            elements,
                            busty_store::MAX_ARRAY_LEN
                        ),
                    );
                    return None;
                }
                Some(Ty::Adt(clone))
            }
            None => {
                report_instantiation_failure(store, self, def, concrete, span, diags);
                None
            }
        }
    }

    pub fn params(&self, def: DefId) -> &[GenericParam] {
        if let Some(params) = self.generics.get(def) {
            return params.as_slice();        }
        // An instantiation has no row of its own: its body is checked against its
        // template's parameters, stripped of the bounds the template's row keeps
        // (those were a promise about the template, not about this argument list).
        self.instantiated_from
            .get(&def)
            .and_then(|template| self.instance_params.get(template))
            .map(|params| params.as_slice())
            .unwrap_or(&[])
    }

    /// The position a name has in a def's parameter list.
    pub fn param_index(&self, def: DefId, name: &str) -> Option<u32> {
        self.params(def).iter().position(|param| param.name == name).map(|index| index as u32)
    }

    /// The instantiation a clone def came from.
    pub fn instance(&self, def: DefId) -> Option<&InstRow> {
        self.instances.get(def)
    }

    /// The impls of `trait_def`, in the order they were written: the whole of
    /// what a `ty: Trait` question can be answered by.
    pub fn impls_of(&self, trait_def: DefId) -> impl Iterator<Item = &ImplHeader> {
        self.impls_by_trait
            .get(&trait_def)
            .into_iter()
            .flatten()
            .map(|at| &self.impls[*at as usize])
    }

    /// The impls of `trait_def` that could answer `ty`: the ones whose self type
    /// has `ty`'s head, and the blanket ones, which have no head to rule them
    /// out. A subject that is still open keeps the whole trait's list, because
    /// nothing about it rules an impl out yet.
    ///
    /// The order is the impls of the head first and then the blanket ones, which
    /// is not the source order — a question here is yes/no over all of them, so
    /// no answer depends on which is read first.
    pub fn implementers_of(&self, ty: Ty, trait_def: DefId) -> impl Iterator<Item = &ImplHeader> {
        let head = self.impl_head(ty);
        let matching = head
            .and_then(|head| self.impls_by_head.get(&(trait_def, head)))
            .into_iter()
            .flatten();
        let blanket = self.blanket_impls.get(&trait_def).into_iter().flatten();
        let all = self.impls_by_trait.get(&trait_def).into_iter().flatten();
        let pick: Box<dyn Iterator<Item = &u32> + '_> = match head {
            Some(_) => Box::new(matching.chain(blanket)),
            None => Box::new(all),
        };
        pick.map(|at| &self.impls[*at as usize])
    }

    /// The head a subject's impls are bucketed by, or `None` for a subject that
    /// can be answered by an impl of any head — a parameter, a variable still
    /// being settled, or a projection that has not resolved.
    fn impl_head(&self, ty: Ty) -> Option<Ty> {
        if open_head(ty) {
            return None;
        }
        Some(self.head(ty))
    }

    /// Record an impl header under the trait it implements and the head of the
    /// type it is for, which is the index a `ty: Trait` question is answered from.
    pub fn push_impl(&mut self, header: ImplHeader) {
        let at = self.impls.len() as u32;
        match header.trait_def {
            Some(trait_def) => {
                self.impls_by_trait.entry(trait_def).or_default().push(at);
                match self.impl_head(header.self_ty) {
                    Some(head) => self.impls_by_head.entry((trait_def, head)).or_default().push(at),
                    None => self.blanket_impls.entry(trait_def).or_default().push(at),
                }
            }
            None => self.inherent_impls.push(at),
        }
        self.impls.push(header);
    }

    /// Intern an applied type with open arguments: two `Pair<?0>` rows that name
    /// the same template and the same arguments are one row.
    pub fn app(&mut self, def: DefId, args: Vec<Ty>) -> Ty {
        if args.is_empty() {
            return Ty::Adt(def);
        }
        // Keyed by template, then by the argument tuple (`app_by_def`): a
        // per-template Vec scan is still linear in that template's distinct
        // applications, which at `tier:200k` is thousands per template and
        // made `app` quadratic. `apps` stays the canonical row store.
        let boxed: Box<[Ty]> = args.into_boxed_slice();
        if let Some(ids) = self.app_by_def.get(&def) {
            if let Some(&id) = ids.get(&boxed[..]) {
                return Ty::App(id);
            }
        }
        let position = self.apps.len() as u32;
        self.apps.push((def, boxed.clone()));
        self.app_by_def.entry(def).or_default().insert(boxed, position);
        Ty::App(position)
    }

    /// The template a type names and the arguments it was applied to: `('Pair',
    /// [i32])` for `Pair<i32>`, and a primitive's own type with no arguments.
    pub fn decompose(&self, ty: Ty) -> Option<(DefId, Vec<Ty>)> {
        match ty {
            Ty::Adt(def) => match self.instance(def) {
                Some(row) => Some((row.template, row.args.to_vec())),
                None => Some((def, Vec::new())),
            },
            Ty::App(id) => self.apps.get(id as usize).map(|(def, args)| (*def, args.to_vec())),
            _ => None,
        }
    }

    /// A type's shape for matching: its template and its arguments, with a bare
    /// template standing for its own parameters. An `impl<T>` block's self type is
    /// stored as the bare template, and it has to read as `Wrap<T>` when it meets
    /// `Wrap<i64>` rather than as `Wrap` with no arguments at all.
    pub fn shape_of(&self, ty: Ty) -> Option<(DefId, Vec<Ty>)> {
        self.shape(ty)
    }

    fn shape(&self, ty: Ty) -> Option<(DefId, Vec<Ty>)> {
        match ty {
            Ty::Adt(def) => Some(match self.instance(def) {
                Some(row) => (row.template, row.args.to_vec()),
                None => (def, (0..self.params(def).len() as u32).map(Ty::Param).collect()),
            }),
            Ty::App(id) => self.apps.get(id as usize).map(|(def, args)| (*def, args.to_vec())),
            _ => None,
        }
    }

    /// Whether a type is settled: no parameter and no inference variable anywhere
    /// inside it. `Cell<?0>` is not, however concrete its head is, and a bound over
    /// it has to wait for the argument rather than be judged against the variable.
    pub fn is_closed(&self, ty: Ty) -> bool {
        match ty {
            Ty::Bool | Ty::Char | Ty::Unit | Ty::Never | Ty::Int(_) | Ty::Float(_) => true,
            Ty::Ref { def, .. } => self.is_closed(Ty::Adt(def)),
            Ty::AppRef { app, .. } => self.is_closed(Ty::App(app)),
            Ty::Adt(_) | Ty::App(_) => match self.shape(ty) {
                Some((_, args)) => args.iter().all(|arg| self.is_closed(*arg)),
                None => true,
            },
            // A closure, a function pointer, a function item and a captured
            // address are concrete types: they hold no parameter and no variable.
            Ty::Closure(_) | Ty::FnPtr(_) | Ty::FnItem(_) | Ty::Ptr(_) => true,
            // The builtin containers are concrete types too: `String` holds no
            // parameter, and a `Vec<u8>`'s element is written at the head. They
            // were "open" here, so `fn g<T: Copy>(x: T)` given a `String` skipped
            // the bound question altogether.
            // `str` and its two references are concrete: a `&mut str` holds no
            // parameter, so an obligation on one is decided now rather than left for
            // an argument to settle — `need::<str>` under a `Copy` bound included.
            Ty::String | Ty::Str | Ty::StrMut | Ty::StrPointee | Ty::Slice { .. } | Ty::Vec { .. } | Ty::Option { .. } | Ty::Array { .. } => true,
            Ty::Tuple(_) | Ty::RawPtr { .. } | Ty::OptRef { .. } => true,
            // The pointee's row lives in the store, which this method cannot read;
            // a reference to a container is settled as far as a bound is concerned,
            // and the container's own arguments are substituted at instantiation.
            Ty::RefTo { .. } => true,
            // A projection is never a settled type: it stands for a binding an
            // `impl` supplies, and it reaches one only where the self type does.
            Ty::Assoc(_) | Ty::AssocRef { .. } => false,
            _ => false,
        }
    }

    /// Whether `args` satisfy the bounds on `params`: the obligations an impl's own
    /// parameters carry, checked where a candidate is selected. An argument that is
    /// still open may yet satisfy the bound, so it is not refused here.
    pub fn bounds_hold(&self, store: &Store, params: &[GenericParam], args: &[Ty]) -> bool {
        params.iter().enumerate().all(|(index, param)| {
            let Some(arg) = args.get(index).copied() else { return param.bounds.is_empty() && param.markers.is_empty() };
            // A marker is not enforced at a call, but coherence reads it: an open
            // argument satisfies one only by declaring it, and a closed one only
            // when it owns nothing — which is what `Copy` means for the types this
            // build can name.
            if !param.markers.is_empty() && !self.markers_hold(store, &param.markers, arg) {
                return false;
            }
            if !self.is_closed(arg) {
                return true;
            }
            self.param_bounds(param).into_iter().all(|(bound, bound_args)| {
                self.bound_holds_in(store, arg, bound, bound_args, args)
                    && (!param.higher_ranked.contains(&bound) || self.higher_ranked_holds(arg, bound))
            })
        })
    }

    /// The lifetime an impl of `trait_def` for `ty` names outright, where that is
    /// what answers the obligation: `impl Tr<'static> for X` and a `for<'a> Tr<'a>`
    /// bound. Lifetimes are erased in this build, so both impls are one row and the
    /// difference between "for `'static`" and "for every lifetime" survives only as
    /// the written text recorded on the header — which is what makes a
    /// higher-ranked bound decidable at all here: the bound fails where the impl
    /// that answers it holds for one lifetime, exactly as rustc's `E0277` refuses
    /// `for<'a> Tr<'a>` for a type implemented at `Tr<'static>`.
    pub fn higher_ranked_breaks(&self, ty: Ty, trait_def: DefId) -> Option<String> {
        self.implementers_of(ty, trait_def).find_map(|header| header.trait_lifetime_specific.clone())
    }

    /// Whether every impl that answers a higher-ranked bound for `ty` holds for
    /// every lifetime. A bound nothing implements is not this question: `bounds_hold`
    /// has already refused it with rustc's own sentence.
    pub fn higher_ranked_holds(&self, ty: Ty, trait_def: DefId) -> bool {
        self.higher_ranked_breaks(ty, trait_def).is_none()
    }

    fn markers_hold(&self, store: &Store, markers: &[String], arg: Ty) -> bool {
        match self.representative_arg(arg) {
            // Another impl's parameter says nothing here: it stands for any type,
            // and some of those are the ones the marker admits.
            Ty::Param(_) | Ty::GenVar(_) | Ty::Assoc(_) => true,
            // `Copy` is asked of the impls this crate writes (and derives), which is
            // the same question rustc answers; the rest are unchecked markers.
            other => markers.iter().all(|marker| marker != "Copy" || self.is_copy(store, other)),
        }
    }

    /// A type an argument names, without a reference in front of it.
    fn representative_arg(&self, ty: Ty) -> Ty {
        match ty {
            Ty::Ref { def, .. } => Ty::Adt(def),
            Ty::AppRef { app, .. } => Ty::App(app),
            other => other,
        }
    }

    /// Substitute under an instantiation *without* materialising: a parameter
    /// becomes its argument and an applied type keeps its arguments substituted, so
    /// `Pair<T>`'s fields read as `Pair<i32>`'s fields while the arguments may
    /// still be open. This is the type a body is checked in.
    ///
    /// This is the *second* place a `Ty` is walked under an instantiation —
    /// `subst_ty` serves a declared type, and this serves the shape a call is
    /// checked against — so every `Ty` variant a shape can hold belongs in the match
    /// below, not only the ones a program has needed so far. An arm missing here
    /// leaves the callee's own parameter inside the shape, and the argument then
    /// meets `T` itself: the symptom is a mismatch naming `{type parameter}` in a
    /// program whose failing expression has no generic in it. Two arms were added
    /// that way, `Ty::Option` and `Ty::Tuple`.
    ///
    /// Still unsubstituted, and each one reproduces today: a `Param` *element* of
    /// `Ty::Vec` or `Ty::Array` (`fn vec_len<T>(v: Vec<T>)` at `vec_len(vec![1i64])`
    /// and `fn take_arr<T>(xs: [T; 2])` at `take_arr([3i64, 4])` both refuse as a
    /// mismatch on `T`), the same element of `Ty::Slice`/`Ty::RawPtr`, and
    /// `Ty::Closure`, `Ty::Dyn`, `Ty::GenRef` and `Ty::Assoc`/`Ty::AssocRef` past the
    /// normalisation in front of the substitution.
    pub fn subst_shape(&mut self, store: &mut Store, ty: Ty, args: &[Ty]) -> Ty {
        // A projection is resolved before the empty-argument return: its self type
        // may already be concrete, and then there is nothing left to substitute.
        match ty {
            Ty::Assoc(id) => {
                let Some(row) = self.projection_row(id) else { return ty };
                let self_ty = self.subst_shape(store, row.self_ty, args);
                return self.normalise_assoc(store, row, self_ty).unwrap_or(ty);
            }
            Ty::AssocRef { assoc, mutable } => {
                let Some(row) = self.projection_row(assoc) else { return ty };
                let self_ty = self.subst_shape(store, row.self_ty, args);
                let Some(resolved) = self.normalise_assoc(store, row, self_ty) else { return ty };
                return match resolved {
                    Ty::Adt(def) => Ty::Ref { def, mutable },
                    Ty::App(app) => Ty::AppRef { app, mutable },
                    Ty::Assoc(id) => Ty::AssocRef { assoc: id, mutable },
                    Ty::Param(index) => Ty::ParamRef { index, mutable },
                    Ty::GenVar(var) => Ty::GenRef { var, mutable },
                    other => other,
                };
            }
            // An option's payload substitutes like any other type, and
            // `Option<Self::Item>` is how every iterator's `next` is declared:
            // a binding written `type Item = I::Item` normalises to the type the
            // instantiation selects (`Option<Counter::Item>` is `Option<u32>`),
            // which is what the empty-argument return below would have skipped.
            Ty::Option { elem } => {
                let inner = self.subst_shape(store, elem.ty(store), args);
                let resolved = match inner {
                    Ty::Ref { def, mutable } => Some(Ty::OptRef { elem: ElemTy::Adt(def), mutable, raw: false }),
                    Ty::PrimRef { elem, mutable } => Some(Ty::OptRef { elem, mutable, raw: false }),
                    Ty::RawPtr { elem, mutable } => Some(Ty::OptRef { elem, mutable, raw: true }),
                    // A payload this shape cannot name — `Wrap<T>` comes back an
                    // open application, which `ElemTy::of` has no element for — is
                    // *not* answered here. Returning the still-open `ty` shadowed
                    // the general substitution below (which normalises the payload
                    // to the one instance a written `Option<Wrap<i32>>` names, the
                    // reason #353 exists), so an `Option<Wrap<T>>` return stayed
                    // `{type parameter}` and every read of its field refused.
                    // Falling through lets that arm finish the job.
                    other => ElemTy::of(store, other).map(|elem| Ty::Option { elem }),
                };
                if let Some(resolved) = resolved {
                    return resolved;
                }
            }
            _ => {}
        }
        if args.is_empty() {
            return ty;
        }
        match ty {
            // `Box<str>` names no parameter of its own: both of its words are fixed
            // by the length of the text, so substitution has nothing to rewrite.
            Ty::BoxStr => ty,
            // The object type names its trait and its markers; neither is one of
            // this list's parameters.
            Ty::DynPointee { .. } => ty,
            Ty::Param(index) => args.get(index as usize).copied().unwrap_or(ty),
            // A const parameter's value, and an array whose length is one, fold the
            // same way they do in `subst_ty`: a literal builds its field types from
            // this path, so a length has to become a number here too.
            Ty::ConstParam(index) => args.get(index as usize).copied().unwrap_or(ty),
            Ty::ArrayParam { elem, param } => match args.get(param as usize).copied() {
                Some(Ty::Const(len)) => Ty::Array { elem, len },
                Some(Ty::ConstParam(index)) => Ty::ArrayParam { elem, param: index },
                _ => ty,
            },
            Ty::Adt(def) => match self.instance(def).cloned() {
                Some(row) => {
                    let mapped: Vec<Ty> = row.args.iter().map(|arg| self.subst_shape(store, *arg, args)).collect();
                    self.app(row.template, mapped)
                }
                None => ty,
            },
            Ty::App(id) => match self.apps.get(id as usize).map(|(d, a)| (*d, a.to_vec())) {
                Some((def, app_args)) => {
                    let mapped: Vec<Ty> = app_args.iter().map(|arg| self.subst_shape(store, *arg, args)).collect();
                    self.app(def, mapped)
                }
                None => ty,
            },
            // An option substitutes its payload, and to the same instance a
            // signature substitution names: `Option<Wrap<T>>` at `Wrap<i64>` is
            // `Option<Wrap<i64>>`, not the template's option with the parameter
            // still open. The payload is an element rather than a `Ty`, so it goes
            // through `subst_ty` — the substitution `instantiate` uses for a
            // declared type — and a payload with no element shape (an option of an
            // option) is left as it stands rather than guessed at.
            Ty::Option { elem } => match self.subst_ty(store, elem.ty(store), args) {
                Some(mapped) => ElemTy::of(store, mapped).map(|elem| Ty::Option { elem }).unwrap_or(ty),
                None => ty,
            },
            // A vector's, a slice's and an array's element substitutes like an
            // option's payload: `fn take<T>(v: Vec<T>)`, `fn first<T>(s: &[T])`
            // and `fn span<T>(a: [T; N])` each name one, so the element goes
            // through the declared-type substitution and the container is rebuilt
            // at the argument's element. Without these arms the parameter reached
            // the call still open and a legal program was `E0308` against
            // `Vec<{type parameter}>` — a wall wearing a type error's code, naming
            // a type the program never wrote.
            Ty::Vec { elem } if elem.is_open() => match self.subst_ty(store, elem.ty(store), args) {
                Some(mapped) => ElemTy::of(store, mapped).map(|elem| Ty::Vec { elem }).unwrap_or(ty),
                None => ty,
            },
            Ty::Slice { elem, mutable } if elem.is_open() => match self.subst_ty(store, elem.ty(store), args) {
                Some(mapped) => ElemTy::of(store, mapped).map(|elem| Ty::Slice { elem, mutable }).unwrap_or(ty),
                None => ty,
            },
            Ty::Array { elem, len } if elem.is_open() => match self.subst_ty(store, elem.ty(store), args) {
                Some(mapped) => ElemTy::of(store, mapped).map(|elem| Ty::Array { elem, len }).unwrap_or(ty),
                None => ty,
            },
            Ty::Ref { def, mutable } => match self.instance(def).cloned() {
                Some(row) => {
                    let mapped: Vec<Ty> = row.args.iter().map(|arg| self.subst_shape(store, *arg, args)).collect();
                    match self.app(row.template, mapped) {
                        Ty::Adt(def) => Ty::Ref { def, mutable },
                        Ty::App(id) => Ty::AppRef { app: id, mutable },
                        _ => ty,
                    }
                }
                None => ty,
            },
            Ty::ParamRef { index, mutable } => match args.get(index as usize).copied() {
                // `&T` at a parameter not yet settled stays open for its position
                // to settle: `fn f<T>(x: &T)` at `f(&3)`, where the argument is the
                // only thing that can say what the element is.
                Some(Ty::GenVar(var)) => Ty::GenRef { var, mutable },
                // Every other argument is the reference `referenced` names — the
                // one function a written `&T`, a place borrow and this
                // substitution all answer through, so a pointee that is itself a
                // reference (`&&str`, `&&[T]`) is a pointer to the value and not
                // the value.
                Some(other) => referenced(store, other, mutable).unwrap_or(ty),
                None => ty,
            },
            Ty::AppRef { app, mutable } => match self.apps.get(app as usize).map(|(d, a)| (*d, a.to_vec())) {
                Some((def, app_args)) => {
                    let mapped: Vec<Ty> = app_args.iter().map(|arg| self.subst_shape(store, *arg, args)).collect();
                    Ty::AppRef { app: self.app_id(def, mapped), mutable }
                }
                None => ty,
            },
            // A tuple substitutes element by element and re-interns, as `subst_ty`
            // already does for a declared type. A *parameter* whose type is a tuple
            // is substituted here, at the call: without this arm `fn first<T>(p:
            // (T, i64)) -> T` checked its argument against `(T, i64)` with `T` the
            // callee's own parameter, so `first((3i64, 1))` was refused as a
            // mismatch — a program rustc accepts — and the sentence named a type
            // the program never wrote (`{type parameter}` beside `i64`).
            Ty::Tuple(index) => match store.tuple_of(index) {
                Some(elements) => {
                    let elements = elements.to_vec();
                    let mapped: Vec<Ty> = elements.iter().map(|element| self.subst_shape(store, *element, args)).collect();
                    Ty::Tuple(store.intern_tuple(&mapped))
                }
                None => ty,
            },
            // The pointee a container reference names holds the parameters too:
            // `&Vec<T>` at `Vec<i64>`'s instantiation points at `Vec<i64>`.
            Ty::RefTo { pointee, mutable } => match store.pointee_of(pointee) {
                Some(row) => {
                    let mapped = self.subst_shape(store, row, args);
                    Ty::RefTo { pointee: store.intern_pointee(mapped), mutable }
                }
                None => ty,
            },
            // An option-of-address whose pointee is the parameter: `OnceLock<T>`'s
            // `get` answers `Option<__ptr<T>>`, and at `OnceLock<Config>` that is
            // the one-word shape over `Config` — and over `i32`, `&str` and every
            // other element a pointee can be, not only a declared struct.
            Ty::OptRef { elem, mutable, raw } => Ty::OptRef { elem: self.subst_elem(store, elem, args), mutable, raw },
            // A reference whose pointee is an *element* carries a parameter the
            // same way a container does: `&(T, u8)` is `PrimRef` over
            // `ElemTy::Tuple`, and a tuple element is a row of `Ty` that can name a
            // parameter even though the element itself is not an open one —
            // `is_open` asks whether the element *is* a variable, not whether one
            // sits inside it. `&Wrap<T>` is the same shape over an instance.
            Ty::PrimRef { elem, mutable } => Ty::PrimRef { elem: self.subst_elem(store, elem, args), mutable },
            // The address a standard library smart pointer holds: the pointee is
            // the type argument, so `OnceLock<Config>`'s `get` returns an address of
            // `Config` once it is checked at that instantiation. A `Box`'s pointee is
            // substituted for the same reason: `Box<T::Buffer>` under an
            // instantiation holds the binding's type, not the projection.
            Ty::Ptr(pointee) | Ty::Box(pointee) | Ty::BoxUnsized(pointee) => {
                match store.pointees.get(pointee as usize).copied() {
                    Some(target) => {
                        let mapped = self.subst_shape(store, target, args);
                        match ty {
                            Ty::Ptr(_) => Ty::Ptr(store.intern_pointee(mapped)),
                            Ty::Box(_) => Ty::Box(store.intern_pointee(mapped)),
                            _ => Ty::BoxUnsized(store.intern_pointee(mapped)),
                        }
                    }
                    None => ty,
                }
            }
            // A container whose payload is an `ElemTy`: `Vec<T>`, `[T; N]`, `&[T]`
            // and `*const T` all carried the callee's own `T` into the shape, so an
            // argument met the parameter itself and was refused — `fn vec_len<T>(v:
            // Vec<T>)` at `vec_len(vec![1i64, 2])` is one of the four.
            Ty::Vec { elem } => Ty::Vec { elem: self.subst_elem(store, elem, args) },
            Ty::Array { elem, len } => Ty::Array { elem: self.subst_elem(store, elem, args), len },
            Ty::Slice { elem, mutable } => Ty::Slice { elem: self.subst_elem(store, elem, args), mutable },
            Ty::RawPtr { elem, mutable } => Ty::RawPtr { elem: self.subst_elem(store, elem, args), mutable },
            // A boxed slice owns its element the same way: `Box<[T]>` at
            // `T = i64` is `Box<[i64]>`. It is walked rather than listed as a leaf
            // because it *holds* an element — the exhaustive match is what put this
            // arm here rather than in a wildcard, when the variant landed.
            Ty::BoxSlice { elem } => Ty::BoxSlice { elem: self.subst_elem(store, elem, args) },
            // A signature over a parameter is a different signature once the
            // parameter has one: `fn() -> T` under `T = Config` is `fn() -> Config`,
            // which is what `OnceLock::get_or_init` is called with.
            Ty::FnPtr(id) => match store.fn_ptrs.get(id as usize).cloned() {
                Some(sig) => {
                    let params: Vec<Ty> = sig.params.iter().map(|param| self.subst_shape(store, *param, args)).collect();
                    let ret = self.subst_shape(store, sig.ret, args);
                    Ty::FnPtr(store.intern_fn_ptr(FnSig { unsafety: sig.unsafety, params, ret }))
                }
                None => ty,
            },
            // A projection this instantiation cannot normalise and an option whose
            // payload has no element shape are answered in the pre-match and read as
            // they stand. Every variant that cannot hold a type parameter is listed
            // below rather than folded into a `_` arm, which is what makes this walk
            // total by construction: a new `Ty` variant stops the match compiling
            // until it is classified here, so no future variant can be silently left
            // unsubstituted the way a container's element was.
            Ty::Assoc(_) | Ty::AssocRef { .. } | Ty::Option { .. } | Ty::Opaque(_) => ty,
            // `Closure` is one row per closure expression and `Dyn` one trait at its
            // declaration's parameters (`dyn` of a generic trait is refused where it
            // is written); `GenVar`/`GenRef` are the checker's own open variables,
            // settled by unification rather than by an argument's position. A
            // parameter cannot sit inside any of them.
            Ty::Bool
            | Ty::Char
            | Ty::Int(_)
            | Ty::Float(_)
            | Ty::Unit
            | Ty::Never
            | Ty::IntVar(_)
            | Ty::FloatVar(_)
            | Ty::Str
            | Ty::StrMut
            | Ty::StrPointee
            | Ty::String
            | Ty::Const(_)
            | Ty::GenVar(_)
            | Ty::GenRef { .. }
            | Ty::Closure(_)
            | Ty::FnItem(_)
            | Ty::Dyn { .. }
            | Ty::DynPointee { .. } => ty,
        }
    }

    /// One element of a container, under an instantiation: the same walk
    /// `subst_shape` does for a type, for the containers whose payload is an
    /// [`ElemTy`] rather than a [`Ty`]. An element the shape cannot name — a payload
    /// that is an open application — is left as it stands rather than guessed at.
    fn subst_elem(&mut self, store: &mut Store, elem: ElemTy, args: &[Ty]) -> ElemTy {
        match elem {
            ElemTy::Param(index) => match args.get(index as usize).copied() {
                Some(arg) => ElemTy::of(store, arg).unwrap_or(elem),
                None => elem,
            },
            ElemTy::Adt(def) => match self.instance(def).cloned() {
                Some(row) => {
                    let mapped: Vec<Ty> = row.args.iter().map(|arg| self.subst_shape(store, *arg, args)).collect();
                    match self.instantiate(store, row.template, &mapped) {
                        Some(clone) => ElemTy::Adt(clone),
                        None => elem,
                    }
                }
                None => elem,
            },
            ElemTy::Tuple(index) => match store.tuple_of(index) {
                Some(elements) => {
                    let elements = elements.to_vec();
                    let mapped: Vec<Ty> = elements.iter().map(|element| self.subst_shape(store, *element, args)).collect();
                    ElemTy::Tuple(store.intern_tuple(&mapped))
                }
                None => elem,
            },
            // A function pointer's element holds a signature, and that signature
            // carries the template's parameters: `Vec<fn(T) -> T>` under `T = u8`
            // is a vector of `fn(u8) -> u8`, re-interned as its own row exactly
            // as [`Ty::FnPtr`] substitutes.
            ElemTy::FnPtr(id) => match store.fn_ptrs.get(id as usize).cloned() {
                Some(sig) => {
                    let params: Vec<Ty> = sig.params.iter().map(|param| self.subst_shape(store, *param, args)).collect();
                    let ret = self.subst_shape(store, sig.ret, args);
                    ElemTy::FnPtr(store.intern_fn_ptr(FnSig { unsafety: sig.unsafety, params, ret }))
                }
                None => elem,
            },
            // `T::Item` as a payload: the binding the `impl` gives it at the self
            // type this instantiation names — the normalisation `subst_ty` already
            // performs for a declared type.
            ElemTy::Assoc(id) => match self.projection_row(id) {
                Some(row) => {
                    let self_ty = self.subst_shape(store, row.self_ty, args);
                    match self.normalise_assoc(store, row, self_ty) {
                        Some(other) => ElemTy::of(store, other).unwrap_or(elem),
                        None => elem,
                    }
                }
                None => elem,
            },
            other => other,
        }
    }

    fn app_id(&mut self, def: DefId, args: Vec<Ty>) -> u32 {
        match self.app(def, args) {
            Ty::App(id) => id,
            _ => u32::MAX,
        }
    }

    /// The template a def's head is: a clone's template, or the def itself.
    fn head(&self, ty: Ty) -> Ty {
        match ty {
            Ty::Adt(def) => match self.instance(def) {
                Some(row) => Ty::Adt(row.template),
                None => ty,
            },
            Ty::Ref { def, mutable } => match self.instance(def) {
                Some(row) => Ty::Ref { def: row.template, mutable },
                None => ty,
            },
            Ty::App(id) => match self.apps.get(id as usize) {
                Some((def, _)) => Ty::Adt(*def),
                None => ty,
            },
            Ty::AppRef { app, mutable } => match self.apps.get(app as usize) {
                Some((def, _)) => Ty::Ref { def: *def, mutable },
                None => ty,
            },
            // A `str` method is declared on `str`, and both references to it find
            // it: `&str` and `&mut str` are the two ways to hold the same pointee,
            // so they share one head — otherwise an `impl Mk for str` would answer
            // only the spelling its receiver happened to be registered under.
            Ty::Str | Ty::StrMut => Ty::StrPointee,
            // The object itself is what an `impl` for `dyn Trait` is keyed on, and
            // both borrows of it are how a method is reached — the same rule the
            // line above states for `str`. A boxed object is *not*: `Box<dyn T>` is
            // askable about its own impls only, which is why rustc refuses
            // `Box<dyn T>: Display` for a `dyn T` that has one.
            Ty::Dyn { def, owned: false, markers, .. } => Ty::DynPointee { def, markers },
            other => other,
        }
    }

    /// The arguments a type was instantiated with: `('Pair', [i32])` for
    /// `Pair<i32>`, `([], …)` for a type with no parameters.
    pub fn inst_args(&self, ty: Ty) -> Option<Vec<Ty>> {
        match ty {
            Ty::Adt(def) | Ty::Ref { def, .. } => match self.instance(def) {
                Some(row) => Some(row.args.to_vec()),
                None => match self.params(def).is_empty() {
                    true => Some(Vec::new()),
                    false => None,
                },
            },
            Ty::App(id) => self.apps.get(id as usize).map(|(_, args)| args.to_vec()),
            Ty::AppRef { app, .. } => self.apps.get(app as usize).map(|(_, args)| args.to_vec()),
            _ => Some(Vec::new()),
        }
    }

    fn adt_name_with_args(&self, def: DefId) -> String {
        match self.instance(def) {
            Some(row) => self.adt_name_given(row.template, &row.args),
            None => self.adt_name_given(def, &[]),
        }
    }

    fn adt_name_given(&self, def: DefId, args: &[Ty]) -> String {
        let name = self.adt_name(def).unwrap_or("{struct}");
        if args.is_empty() {
            return name.to_owned();
        }
        let args: Vec<String> = args.iter().map(|arg| self.ty_name(*arg)).collect();
        format!("{name}<{}>", args.join(", "))
    }

    /// rustc's words for a type in a trait-bound message: `struct `Point``, or the
    /// primitive's own spelling.
    pub fn type_kind_name(&self, ty: Ty) -> String {
        let head = match ty {
            Ty::Adt(def) | Ty::Ref { def, .. } => Some(Ty::Adt(def)),
            Ty::App(id) => self.apps.get(id as usize).map(|(def, _)| Ty::Adt(*def)),
            Ty::AppRef { app, .. } => self.apps.get(app as usize).map(|(def, _)| Ty::Adt(*def)),
            _ => None,
        };
        let Some(Ty::Adt(def)) = head else { return self.ty_name(ty) };
        match self.adt(def) {
            Some(adt) => {
                let kind = if adt.kind == AdtKind::Struct { "struct" } else { "enum" };
                format!("{kind} `{}`", self.ty_name(ty))
            }
            None => "type".to_owned(),
        }
    }

    /// Every method or associated function named `name` whose self type's head is
    /// `recv`'s, inherent ones first. The caller picks the first that *applies* —
    /// one impl of a trait on two instantiations of a type share a head, and only
    /// the impl whose self type is the receiver's answers for it.
    ///
    /// The head is what narrows the search to the methods of one type: a crate
    /// that instantiates one type per item has a method table as long as its item
    /// list, and every call in it would otherwise read the whole thing.
    pub fn candidates(&self, recv: Ty, name: &str) -> Vec<Method> {
        let head = self.head(recv);
        let mut found: Vec<Method> =
            self.methods.with_head(head).filter(|method| method.trait_def.is_none() && method.name == name).cloned().collect();
        found.extend(
            self.methods
                .with_head(head)
                .filter(|method| method.trait_def.is_some() && method.name == name)
                .cloned(),
        );
        // A blanket impl has no head to be filed under, so a call on a concrete
        // receiver reaches its methods here or nowhere: `impl<T> Borrow<T> for T`
        // answers `String::borrow` only because this list is asked by name.
        found.extend(self.methods.blanket_named(name).cloned());
        // A box's own impl — `impl<T> Trait for Box<T>`, serde's `Serialize for
        // Box<T>` — is filed under the pointee row the block wrote, and a call's
        // receiver names another row (`Box<i64>` is not `Box<{type parameter}>`),
        // so the head never meets it. Every box names the box as far as a call is
        // concerned: the pointee is what `candidate_fits` asks about, and an impl
        // whose pointee is another type is rejected there.
        if matches!(recv, Ty::Box(_)) {
            for method in self.methods.iter().filter(|method| method.name == name && matches!(method.self_ty, Ty::Box(_))) {
                if !found.iter().any(|found| found.def == method.def) {
                    found.push(method.clone());
                }
            }
        }
        found
    }

    /// Whether a trait is in scope where a call is written, which is what makes its
    /// methods candidates for that call. rustc's rule: the trait is named at the
    /// module the call is in — its own item there, a `use` of it, or a glob that
    /// brought it — or it is one of the prelude's, which every module has without a
    /// `use`. A trait imported anywhere else contributes no candidates, so
    /// `hasher.finish()` with only `Hash` imported is `E0599` rather than a call
    /// this build found by accident.
    pub fn trait_in_scope(&self, store: &Store, trait_def: DefId, from: ModuleId) -> bool {
        self.trait_in_scope_owned(store, trait_def, from, None)
    }

    /// [`Resolution::trait_in_scope`] from inside one item's code: a trait a block
    /// declared is in scope in that block and the items it declares, and nowhere
    /// else, so the name a method is dispatched by keeps the scope it was written
    /// in.
    pub fn trait_in_scope_owned(&self, store: &Store, trait_def: DefId, from: ModuleId, owner: Option<DefId>) -> bool {
        // The prelude's own traits: rustc puts their names in every module, so the
        // methods on `Clone`, `From`, `Default` and the comparison traits are
        // callable with no import. A trait the crate declares under one of those
        // names is a different trait, and the row says which is which.
        if let Some(declared) = self.trait_of(trait_def) {
            if declared.builtin && prelude_trait_name(&declared.name) {
                return true;
            }
            // The language's own traits — `Drop`, `Deref`, `DerefMut` — are reached
            // by the compiler's own machinery (the one `Deref` level a method call
            // walks is a `deref` call this compiler writes, not one the crate did),
            // so they are candidates wherever the machinery needs them.
            if declared.prelude {
                return true;
            }
            // A trait the *floor* declares under a prelude name — `core::iter::`'s
            // `Iterator` and `IntoIterator`, `core::convert`'s `AsRef` — is rustc's
            // prelude entry, which every module has with no `use`: the declaration is
            // the shipped one, so `bag.into_iter()` resolves where `Vec::into_iter`
            // does, and a `for` loop over a container with its own `impl
            // IntoIterator` desugars to that call. A crate that declares its *own*
            // `trait IntoIterator` is a different def outside the floor and is not in
            // scope until it is imported, exactly as before.
            if prelude_trait_name(&declared.name) && self.is_floor(self.module_of(trait_def)) {
                return true;
            }
        }
        let mut module = self.modules.get(from);
        while let Some(row) = module {
            if row
                .types
                .iter()
                .any(|name| name.def == trait_def && name.owner.is_none_or(|at| self.owner_reaches(owner, at)))
            {
                return true;
            }
            module = row.parent.and_then(|parent| self.modules.get(parent));
        }
        false
    }

    /// The trait that provides a method of this name on `recv` and is not in scope,
    /// for the diagnostic: rustc names it and suggests the import, and a caller
    /// told only "no method" would look for a missing impl instead of an import.
    pub fn out_of_scope_trait(&self, store: &Store, recv: Ty, name: &str, from: ModuleId) -> Option<DefId> {
        let head = self.head(recv);
        self.methods
            .with_head(head)
            .filter(|method| method.trait_def.is_some() && method.name == name)
            .filter_map(|method| method.trait_def)
            .find(|trait_def| !self.trait_in_scope(store, *trait_def, from))
    }

    /// Whether any method of that name exists on the head of `recv`, for the
    /// diagnostics that only need to know it is missing.
    pub fn any_named(&self, recv: Ty, name: &str) -> bool {
        !self.candidates(recv, name).is_empty()
    }

    /// One type's associated constant, inherent first.
    /// Every associated constant named `name` whose self type could be this one:
    /// the set a read has to pick from, so a constant on two impls of one type is
    /// ambiguous rather than the first one written.
    pub fn const_candidates(&self, store: &Store, self_ty: Ty, name: &str) -> Vec<&ConstDef> {
        self.consts
            .iter()
            .filter(|constant| constant.name == name && self.overlaps_with(store, constant.self_ty, &constant.impl_params, self_ty, &[]))
            .collect()
    }

    pub fn const_by_name(&self, self_ty: Ty, name: &str) -> Option<&ConstDef> {
        let head = self.head(self_ty);
        self.consts
            .iter()
            .find(|constant| constant.trait_def.is_none() && self.head(constant.self_ty) == head && constant.name == name)
            .or_else(|| {
                self.consts
                    .iter()
                    .find(|constant| constant.trait_def.is_some() && self.head(constant.self_ty) == head && constant.name == name)
            })
    }

    /// The constants a named trait provides on a self type: the set
    /// `<T as Trait>::N` picks from, which is one row when the trait is
    /// implemented once for the type.
    pub fn const_in_trait(&self, store: &Store, self_ty: Ty, trait_def: DefId, name: &str) -> Vec<&ConstDef> {
        self.consts
            .iter()
            .filter(|constant| {
                constant.name == name
                    && constant.trait_def == Some(trait_def)
                    && self.overlaps_with(store, constant.self_ty, &constant.impl_params, self_ty, &[])
            })
            .collect()
    }

    /// The row of the method whose own def is `def` — `impl_method` answers with
    /// one, and `self_def` is the *self type's* def rather than the method's.
    pub fn method_by_def(&self, def: DefId) -> Option<&Method> {
        self.methods.by_def(def)
    }

    /// The self type of the body being checked: the impl's type for a method, with
    /// `args` substituted, and `None` for a free function.
    pub fn self_ty_of_method(&self, method_def: DefId) -> Option<Ty> {
        // A provided method's body belongs to the trait, not to any one impl: it is
        // a template of its own whose first parameter is `Self`, and the
        // instantiation that asked for this body supplies the implementing type
        // there. Asked *before* the rows: a row names the impl it was written for,
        // and every impl that omits the method has one — reading that would check
        // the body, and every `Self` inside it, at whichever impl was registered
        // first.
        if self.provided_bodies.contains_key(&method_def) {
            return Some(Ty::Param(0));
        }
        self.methods.by_def(method_def).map(|method| method.self_ty)
    }

    /// The impl method `<ty as trait_def>::name`, with the impl's instantiation
    /// arguments: what a `{}`/`{:?}` of a user type calls. `None` when no impl of
    /// the trait matches the type.
    pub fn impl_method(&self, ty: Ty, trait_def: DefId, name: &str) -> Option<(DefId, Vec<Ty>)> {
        if let Some(found) = self.impl_method_where(ty, trait_def, name, |_| true) {
            return Some(found);
        }
        // An impl that came from a dependency's image is a **method row** and not
        // an `impl` header: the block is in the other crate. So the lookup that
        // answers "which body runs for `ty: Trait`" reads the rows as well, with no
        // instantiation — the row is one body for one concrete self type. This is
        // what lets `println!("{:?}", s)` reach a dependency's derived `Debug`.
        let head = self.head(ty);
        self.methods
            .with_head(head)
            .find(|method| {
                method.trait_def == Some(trait_def) && method.name == name && self.head(method.self_ty) == head
            })
            .map(|method| (method.def, Vec::new()))
    }

    /// The method an operator names: the impl whose written trait arguments are the
    /// *other* operand's type — `a == b` is `PartialEq<B>::eq` — or, when it wrote
    /// none, the impl for the operand's own type.
    ///
    /// rustc's `PartialEq<Rhs>` selects on the argument; this build's has no `Rhs`
    /// parameter, so the written argument is the only record of which impl answers.
    /// A type may carry two: a derived `PartialEq` beside `impl PartialEq<Mask> for
    /// Flag` (anstyle's `Style` does). Taking either by name alone called
    /// `eq(&self, other: &Mask)` with a `&Flag` — a mis-compiled program rather than
    /// a refusal.
    pub fn impl_method_for_operand(&self, ty: Ty, trait_def: DefId, name: &str, rhs: Ty) -> Option<(DefId, Vec<Ty>)> {
        let rhs = self.head(rhs);
        if let Some(found) = self.impl_method_where(ty, trait_def, name, |header| match header.trait_args() {
            [] => self.head(ty) == rhs,
            [written] => self.head(*written) == rhs,
            _ => false,
        }) {
            return Some(found);
        }
        // An impl from a dependency's image wrote no trait arguments the image
        // carries — a carried row is `impl PartialEq for P`, never
        // `impl PartialEq<Mask> for Flag` — so the operand rule is the `[]` one: both
        // sides are the same type. This is what lets `a == b` on two values of a
        // dependency's type reach its derived `eq`.
        let head = self.head(ty);
        match head == rhs {
            false => None,
            true => self
                .methods
                .with_head(head)
                .find(|method| {
                    method.trait_def == Some(trait_def) && method.name == name && self.head(method.self_ty) == head
                })
                .map(|method| (method.def, Vec::new())),
        }
    }

    /// How many impls of `trait_def` this crate has for `ty`.
    ///
    /// One is a choice the receiver alone settles. More than one is the question an
    /// operator's *right* operand answers — `impl Add<u8> for M` beside
    /// `impl Add<i64> for M` — and a caller that must read the operand before it
    /// can pick has to know whether the pick is a question at all.
    pub fn impl_count(&self, ty: Ty, trait_def: DefId) -> usize {
        let ty = ty_matched(self, ty);
        self.impls_of(trait_def).filter(|header| self.header_binds(header, ty).is_some()).count()
    }

    /// The binds one impl header takes from the subject, or `None` when the header
    /// describes another type.
    fn header_binds(&self, header: &ImplHeader, ty: Ty) -> Option<Vec<Option<Ty>>> {
        let mut binds: Vec<Option<Ty>> = vec![None; header.params().len()];
        if self.match_template(&[], header.self_ty, ty, &mut binds) {
            return Some(binds);
        }
        // A template header (`Wrap<T>`) against an instantiated subject (the
        // instance def of `Wrap<i64>`): the template match above compares `Ty`
        // shapes directly, and an applied template against an instance def never
        // reaches the element-wise question. `shape` reads both as (template,
        // arguments), which is that question.
        let matched = match (self.shape(header.self_ty), self.shape(ty)) {
            (Some((hdef, hargs)), Some((sdef, sargs))) if hdef == sdef && hargs.len() == sargs.len() => {
                hargs.iter().zip(sargs.iter()).all(|(harg, sarg)| self.match_template_in(&[], *harg, *sarg, &mut binds, &[]))
            }
            _ => false,
        };
        matched.then_some(binds)
    }

    /// The row for an operator trait, materialised when the crate never named it.
    ///
    /// `m += 1` asks about `AddAssign` whether or not the source spells the trait,
    /// and the answer is "no impl" (`E0368`) rather than "no such trait": a row that
    /// does not exist yet is the same empty list as one nothing implements.
    pub fn ensure_operator_trait(&mut self, store: &mut Store, name: &str) -> Option<DefId> {
        if let Some(found) = self.builtin_trait_def(name) {
            return Some(found);
        }
        operator_trait(store, self, name)
    }

    /// [`impl_method`] with the arguments a *provided* body is instantiated with.
    ///
    /// An impl's own method is one body per instantiation of the impl, so its
    /// arguments are the binds the impl takes from `ty`. A provided method's body
    /// belongs to the trait, whose parameters are `Self` and then the arguments the
    /// impl header wrote, so its arguments are those — substituted with the same
    /// binds. The vtable is the one caller that has the receiver type and needs to
    /// instantiate without a `Method` row in hand; a call site builds the same list
    /// from [`Method::provided`].
    pub fn impl_method_args(&mut self, store: &mut Store, ty: Ty, trait_def: DefId, name: &str) -> Option<(DefId, Vec<Ty>)> {
        let ty = ty_matched(self, ty);
        let found = {
            let mut found = None;
            for header in self.impls_of(trait_def) {
                let Some(binds) = self.header_binds(header, ty) else { continue };
                let Some(method) = self
                    .methods
                    .iter()
                    .find(|method| method.trait_def == Some(trait_def) && method.name == name && method.impl_def == header.def)
                else {
                    continue;
                };
                let binds: Vec<Ty> = binds.into_iter().map(|bind| bind.unwrap_or(Ty::Unit)).collect();
                found = Some((method.def, method.provided.as_deref().map(<[Ty]>::to_vec), binds));
                break;
            }
            found
        };
        let (def, provided, binds) = found?;
        match provided {
            Some(args) => {
                let mut out = Vec::with_capacity(args.len());
                for arg in args {
                    out.push(self.subst_shape(store, arg, &binds));
                }
                Some((def, out))
            }
            None => Some((def, binds)),
        }
    }

    fn impl_method_where(&self, ty: Ty, trait_def: DefId, name: &str, keep: impl Fn(&ImplHeader) -> bool) -> Option<(DefId, Vec<Ty>)> {
        let ty = ty_matched(self, ty);
        for header in self.impls_of(trait_def).filter(|header| keep(header)) {
            let Some(mut binds) = self.header_binds(header, ty) else {
                continue;
            };
            let Some(method) = self.methods.iter().find(|method| {
                method.trait_def == Some(trait_def) && method.name == name && method.impl_def == header.def
            }) else {
                continue;
            };
            let inst: Vec<Ty> = binds.into_iter().map(|bind| bind.unwrap_or(Ty::Unit)).collect();
            return Some((method.def, inst));
        }
        None
    }

    /// Whether an argument satisfies a template's bound. A scalar satisfies one of
    /// the prelude's markers without an impl row of its own — `u64: Copy` is true
    /// because the primitive is copyable, and nothing writes `impl Copy for u64` —
    /// and everything else is asked of the impls.
    fn bound_holds(&self, store: &Store, arg: Ty, bound: DefId) -> bool {
        // The text family answers a marker by its spelling and not by its head, the
        // same way `implements_args` does: `&str` is `Copy`, the bare `str` is not,
        // and a `Copy` bound is the one thing that tells the two apart here.
        let marker = self.trait_of(bound).is_some_and(|decl| decl.builtin && marker_on_text(&decl.name, arg));
        if marker && self.scalar(arg) {
            return true;
        }
        self.implements(store, arg, bound)
    }

    /// Whether a value of this type is one of the primitives: a shape that
    /// satisfies a marker without an impl of its own.
    fn scalar(&self, ty: Ty) -> bool {
        matches!(
            self.head(ty),
            Ty::Bool
                | Ty::Char
                | Ty::Int(_)
                | Ty::Float(_)
                // An unsettled number is a number: `Wrapper { inner: 41 }` has not
                // chosen its integer type yet when its `Copy` is asked for.
                | Ty::IntVar(_)
                | Ty::FloatVar(_)
                | Ty::Unit
                | Ty::Never
                // The text family's head is the pointee `str`, and all three of its
                // spellings arrive here: `&str`, `&mut str` and the bare `str` an
                // `impl` or a generic argument names. Which marker each one takes is
                // the reference's business, not the head's — `marker_on_text` says so.
                | Ty::Str
                | Ty::StrMut
                | Ty::StrPointee
                | Ty::Ref { mutable: false, .. }
                | Ty::PrimRef { mutable: false, .. }
        )
    }

    /// The self types an `impl` of `trait_def` binds `name` to `binding` for: what
    /// a projection over an argument not yet settled is read backwards through, so
    /// `&mut T::Buffer` meeting `&mut Count` can tell that `T` is `u8`. An impl with
    /// parameters of its own is left out, because its self type is not one type.
    pub fn assoc_sources(&self, trait_def: DefId, name: &str, binding: Ty) -> Vec<Ty> {
        let mut out: Vec<Ty> = Vec::new();
        for header in self.impls_of(trait_def) {
            if !header.params().is_empty() {
                continue;
            }
            let Some((_, bound)) = header.assoc().iter().find(|(declared, _)| declared == name) else { continue };
            if *bound == binding && !out.contains(&header.self_ty) {
                out.push(header.self_ty);
            }
        }
        out
    }

    /// The type an associated type names for a self type that is already resolved:
    /// the binding the impl gives it when the self type is concrete, and a
    /// projection over it when not.
    pub fn assoc_of(&mut self, store: &mut Store, self_ty: Ty, trait_def: DefId, name: &str) -> Ty {
        if self.is_closed(self_ty) {
            if let Some(ty) = self.assoc_unique(store, self_ty, trait_def, name) {
                return ty;
            }
            // No impl has been read yet — a field's type and a signature are both
            // resolved before the impls are — so the projection is carried and read
            // again at the instantiation. A field that still holds one is refused by
            // name where fields are read.
        }
        self.projection(store, self_ty, trait_def, name)
    }

    /// Intern a projection: two writes of the same `Self::Buffer` are one row.
    pub fn projection(&mut self, store: &mut Store, self_ty: Ty, trait_def: DefId, name: &str) -> Ty {
        self.projection_applied(store, self_ty, trait_def, name, None)
    }

    /// The same row for a projection written with the trait's arguments:
    /// `<S as Tr<u8>>::Out` and `<S as Tr<u16>>::Out` are two rows, because the
    /// binding each stands for is read from a different impl.
    pub fn projection_applied(
        &mut self,
        store: &mut Store,
        self_ty: Ty,
        trait_def: DefId,
        name: &str,
        trait_app: Option<Ty>,
    ) -> Ty {
        let name = store.intern_str(name);
        if let Some(position) = self.projections.iter().position(|row| {
            row.self_ty == self_ty && row.trait_def == trait_def && row.name == name && row.trait_app == trait_app
        }) {
            return Ty::Assoc(position as u32);
        }
        self.projections.push(ProjRow { self_ty, trait_def, name, trait_app });
        Ty::Assoc((self.projections.len() - 1) as u32)
    }

    /// The row a `Ty::Assoc` indexes.
    pub fn projection_row(&self, id: u32) -> Option<ProjRow> {
        self.projections.get(id as usize).copied()
    }

    /// The trait that declares an associated type of this name, walking the
    /// supertraits of `trait_def`: `T: Encode` reaches `Sealed`'s `Buffer` through
    /// `Encode: Sealed`, and the binding is read from `Sealed`'s impl because that
    /// is the trait whose block declares it.
    pub fn assoc_declaring(&self, trait_def: DefId, name: &str) -> Option<DefId> {
        let mut stack = vec![trait_def];
        let mut seen: Vec<DefId> = Vec::new();
        while let Some(def) = stack.pop() {
            if seen.contains(&def) || seen.len() > 32 {
                continue;
            }
            seen.push(def);
            let Some(decl) = self.trait_of(def) else { continue };
            if decl.assoc_types.iter().any(|assoc| assoc.name == name) {
                return Some(def);
            }
            stack.extend(decl.supertraits.iter().map(|bound| bound.def));
        }
        None
    }

    /// Whether a trait declares an associated type of this name, its own or one of
    /// its supertraits'. A name it does not declare is rustc's `E0220`.
    pub fn declares_assoc(&self, trait_def: DefId, name: &str) -> bool {
        self.assoc_declaring(trait_def, name).is_some()
    }

    /// The types the crate's impls bind to `name` when the self type is `self_ty`,
    /// one per matching impl, with the impl's own parameters substituted by what
    /// the match bound them to. An impl whose parameter bounds do not hold for
    /// those arguments does not answer.
    ///
    /// `args` is the trait's instantiation when the caller is asking about one:
    /// `impl Add2<u8> for N` and `impl Add2<i64> for N` are two rows that bind the
    /// same name to two types, and a projection over the self type selects neither
    /// (`None`), while a bound that named `Add2<i64>` selects that row and no
    /// other.
    pub fn assoc_bindings(&mut self, store: &mut Store, self_ty: Ty, trait_def: Option<DefId>, name: &str) -> Vec<Ty> {
        self.assoc_bindings_at(store, self_ty, trait_def, name, None)
    }

    /// The `Output` a primitive's own operator impl binds: rustc writes
    /// `impl Add for u32 { type Output = u32; … }` for every number, and this build
    /// has no row for any of them, so the projection over a primitive subject
    /// selects the subject itself. `None` for every other trait, name and subject.
    ///
    /// Both readers of a projection ask this one question, and the answer is
    /// rustc's library rather than a row: neither `assoc_bindings_at`, which
    /// collects every binding at an instantiation, nor `assoc_binding_for`, which
    /// answers at named arguments, can find it in the crate's impls.
    fn primitive_operator_output(&self, self_ty: Ty, trait_def: DefId, name: &str) -> Option<Ty> {
        if name != "Output" {
            return None;
        }
        let decl = self.trait_of(trait_def).filter(|decl| decl.builtin && is_operator_trait(&decl.name))?;
        let stem = decl.name.strip_suffix("Assign").unwrap_or(&decl.name);
        primitive_operator(stem, self_ty).then_some(self_ty)
    }

    /// [`Resolution::assoc_bindings`] for a binding asked about one instantiation
    /// of the trait: `args` selects the impl rows keyed with those arguments.
    pub fn assoc_bindings_at(
        &mut self,
        store: &mut Store,
        self_ty: Ty,
        trait_def: Option<DefId>,
        name: &str,
        args: Option<&[Ty]>,
    ) -> Vec<Ty> {
        // An associated type a trait does not declare itself is a supertrait's:
        // `DoubleEndedIterator<Item = u32>` asks `Iterator` for `Item`, because
        // that is where rustc declares it and an `impl DoubleEndedIterator for C`
        // binds nothing of the sort. The search follows the whole supertrait closure,
        // not one hop, and it is not a special case for the shipped iterator pair:
        // `trait Top: Mid` + `trait Mid: Base` + `type Item` on `Base` answers a
        // `Top<Item = u32>` bound the same way rustc does.
        let mut trait_def = trait_def;
        if let Some(def) = trait_def {
            if !self.trait_declares_assoc(def, name) {
                if let Some(found) = self.supertrait_declaring_assoc(def, name) {
                    trait_def = Some(found);
                }
            }
        }
        // `I: IntoIterator<Item = T>` against the shapes this build iterates: the
        // item is the element, and no impl row exists to say so.
        if let Some(trait_def) = trait_def {
            // A primitive answers its own type for every operator trait's
            // `Output`: `u32: BitOr<Output = u32>` is the impl rustc ships.
            if let Some(output) = self.primitive_operator_output(self_ty, trait_def, name) {
                return vec![output];
            }
            // The materialised iterator a chain builds is the vector it
            // collected into, so `Iterator` on that vector carries the same
            // item `IntoIterator` does: the element, by value.
            let is_into_iter = self.traits.iter().any(|decl| decl.def == trait_def && decl.name == "IntoIterator");
            let is_iter = self.traits.iter().any(|decl| decl.def == trait_def && decl.name == "Iterator");
            if (is_into_iter || is_iter) && name == "Item" {
                if let Some(item) = self.builtin_iter_item(self_ty) {
                    return vec![item];
                }
                // An element row carried out of line — a reference landed by a
                // chain (`Vec<&i64>`), a container of containers — is named by the
                // store's pointee table, which `builtin_iter_item` has no `Store`
                // to read and this question does.
                if let Some(item) = Self::elem_item(store, self_ty) {
                    return vec![item];
                }
                // A range's item is its bound: rustc's `Range<i64>` walks `i64`,
                // and the same sibling shapes `range_iter_item` names are the
                // iterators of the same element.
                if let Some(item) = self.range_iter_item(self_ty) {
                    return vec![item];
                }
            }
        }
        let headers: Vec<(Ty, Vec<GenericParam>, Vec<(String, Ty)>, Vec<Ty>)> = self
            .impls
            .iter()
            .filter(|header| trait_def.is_none_or(|wanted| header.trait_def == Some(wanted)))
            .map(|header| (header.self_ty, header.params().to_vec(), header.assoc().to_vec(), header.trait_args().to_vec()))
            .collect();
        let mut out: Vec<Ty> = Vec::new();
        for (template, params, assoc, trait_args) in headers {
            let Some((_, binding)) = assoc.iter().find(|(declared, _)| declared == name) else { continue };
            let mut binds: Vec<Option<Ty>> = vec![None; params.len()];
            if !self.match_template(&store.pointees, template, self_ty, &mut binds) {
                continue;
            }
            if let Some(wanted) = args {
                if !self.trait_args_match(store, &trait_args, wanted, &mut binds, &[]) {
                    continue;
                }
            }
            let args: Vec<Ty> = binds.into_iter().map(|slot| slot.unwrap_or(Ty::Unit)).collect();
            if !self.bounds_hold(store, &params, &args) {
                continue;
            }
            if let Some(ty) = self.subst_ty(store, *binding, &args) {
                if !out.contains(&ty) {
                    out.push(ty);
                }
            }
        }
        out
    }

    /// Whether this trait declares the associated type `name` itself.
    fn trait_declares_assoc(&self, def: DefId, name: &str) -> bool {
        self.trait_of(def).is_some_and(|declared| declared.assoc_types.iter().any(|assoc| assoc.name == name))
    }

    /// The nearest trait in `def`'s supertrait closure that declares `name`, breadth
    /// first so a trait written closer to the one asked answers first. `None` when
    /// nothing in the closure declares it, and a cycle is bounded by the visited set
    /// rather than by a count.
    fn supertrait_declaring_assoc(&self, def: DefId, name: &str) -> Option<DefId> {
        let mut seen: Vec<DefId> = vec![def];
        let mut frontier: Vec<DefId> = vec![def];
        while !frontier.is_empty() {
            let mut next: Vec<DefId> = Vec::new();
            for at in frontier {
                let Some(declared) = self.trait_of(at) else { continue };
                for sup in &declared.supertraits {
                    if seen.contains(&sup.def) {
                        continue;
                    }
                    seen.push(sup.def);
                    if self.trait_declares_assoc(sup.def, name) {
                        return Some(sup.def);
                    }
                    next.push(sup.def);
                }
            }
            frontier = next;
        }
        None
    }

    /// The binding the impl that answers `self_ty: trait_def<args>` gave `name`,
    /// as that impl's own parameters resolve for this instantiation:
    /// `impl<T> Add2<Wrap<T>> for Wrap<T> { type Output = Wrap<T> }` answers
    /// `Wrap<i64>` for `Wrap<i64>: Add2<Wrap<i64>>`, and
    /// `impl Add2<i64> for N { type Output = i64 }` answers `i64`. `None` means no
    /// impl row answers the instantiation.
    ///
    /// The binding is *substituted* by what matching the row bound its parameters
    /// to, exactly as [`Resolution::assoc_bindings`] substitutes it: comparing a
    /// substituted wanted type against an unsubstituted binding fails on every impl
    /// whose binding names its own parameter — every blanket and wrapper impl, which
    /// is the shape operator traits are written for.
    pub fn assoc_binding_for(&mut self, store: &mut Store, self_ty: Ty, trait_def: DefId, args: &[Ty], name: &str) -> Option<Ty> {
        // The primitive operator impls bind their own type and no row spells them,
        // so the answer is the same one `assoc_bindings_at` reads. Walking only
        // the crate's impls here refused `<u32 as Add>::Output` — as `nothing binds
        // Output for this instantiation` — as soon as any user `impl Add` existed
        // anywhere in the crate, which is a program rustc accepts.
        if let Some(output) = self.primitive_operator_output(self_ty, trait_def, name) {
            return Some(output);
        }
        // The row that answers is the one whose subject *and* arguments match, so
        // a row that matches the trait but not the instantiation is passed over
        // rather than ending the search.
        let mut found: Option<(Vec<Option<Ty>>, Ty)> = None;
        for header in &self.impls {
            if header.trait_def != Some(trait_def) {
                continue;
            }
            let Some((_, binding)) = header.assoc().iter().find(|(declared, _)| declared == name) else { continue };
            let mut binds: Vec<Option<Ty>> = vec![None; header.params().len()];
            if !self.match_template(&store.pointees, header.self_ty, self_ty, &mut binds) {
                continue;
            }
            if !self.trait_args_match(store, &header.trait_args(), args, &mut binds, &[]) {
                continue;
            }
            found = Some((binds, *binding));
            break;
        }
        let Some((binds, binding)) = found else {
            return self.projection_decl_binding(store, self_ty, trait_def, name);
        };
        let filled: Vec<Ty> = binds.iter().map(|slot| slot.unwrap_or(Ty::Unit)).collect();
        Some(self.subst_ty(store, binding, &filled).unwrap_or(binding))
    }

    /// The binding a *declaration* gives the associated type of a projection, when
    /// no impl row in this crate binds it.
    ///
    /// `IntoIterator`'s impls are the `for` lowering's rather than rows, so
    /// `<Vec<u8> as IntoIterator>::IntoIter` has no row to be found here — the
    /// declaration is the only sentence that says what it binds, and it is also
    /// what keeps a wrong binding refused: `type IntoIter: Iterator<Item =
    /// Self::Item>` binds `Item` to `Self::Item`, so a bound asking `Item = u8` of
    /// a `Vec<i64>`'s iterator is a mismatch (`E0271`) rather than a question
    /// nothing answers. The declaration is written in its own parameter scope, with
    /// `Self` at index 0, so the projection's carrier stands for it.
    fn projection_decl_binding(&mut self, store: &mut Store, self_ty: Ty, trait_def: DefId, name: &str) -> Option<Ty> {
        let row = match self_ty {
            Ty::Assoc(id) => self.projection_row(id)?,
            Ty::AssocRef { assoc, .. } => self.projection_row(assoc)?,
            _ => return None,
        };
        let carrier = row.self_ty;
        let (_, bounds) = self.assoc_decl_bounds.iter().find(|((def, id), _)| *def == row.trait_def && *id == row.name)?;
        let written = bounds
            .iter()
            .filter(|bound| bound.def == trait_def)
            .find_map(|bound| bound.bindings.iter().find(|(bound_name, _)| bound_name == name).map(|(_, ty)| *ty))?;
        let value = self.subst_ty(store, written, &[carrier])?;
        // A declaration names its own associated types (`Item = Self::Item`), so the
        // substituted value is a projection of the same carrier: answer it through
        // the same walks that answer the carrier's own binding, and leave it as the
        // declaration wrote it when nothing here can.
        let Ty::Assoc(inner) = value else { return Some(value) };
        let Some(inner_row) = self.projection_row(inner) else { return Some(value) };
        if inner_row.trait_def != row.trait_def || inner_row.self_ty != carrier {
            return Some(value);
        }
        let inner_name = store.get_str(inner_row.name).unwrap_or_default().to_owned();
        if inner_name == name {
            return Some(value);
        }
        if let Some(answer) = self.assoc_unique(store, carrier, inner_row.trait_def, &inner_name) {
            return Some(answer);
        }
        Some(value)
    }

    /// The one type a projection over this self type selects. `None` means no impl
    /// answers — a projection a caller cannot name a type for — and two different
    /// answers is the caller's ambiguity, not this function's.
    pub fn assoc_unique(&mut self, store: &mut Store, self_ty: Ty, trait_def: DefId, name: &str) -> Option<Ty> {
        let mut found = self.assoc_bindings(store, self_ty, Some(trait_def), name);
        match found.len() {
            1 => found.pop(),
            _ => None,
        }
    }

    /// Resolve one projection as far as this crate can: with a concrete self type
    /// it is the binding its `impl` gave, and with an open one it stays a
    /// projection over the substituted self type.
    fn normalise_assoc(&mut self, store: &mut Store, row: ProjRow, self_ty: Ty) -> Option<Ty> {
        let name = store.get_str(row.name).unwrap_or_default().to_owned();
        // A row written with the trait's arguments selects its impl by them: the
        // written `<S as Tr<u8>>::Out` is not a question about every `Tr` impl
        // `S` has.
        let applied: Option<Vec<Ty>> = match row.trait_app {
            Some(Ty::App(app)) => self.apps.get(app as usize).map(|(_, args)| args.to_vec()),
            _ => None,
        };
        if let Some(args) = applied {
            if let Some(ty) = self.assoc_binding_for(store, self_ty, row.trait_def, &args, &name) {
                return Some(ty);
            }
        }
        match self.assoc_unique(store, self_ty, row.trait_def, &name) {
            Some(ty) => Some(ty),
            None => Some(self.projection(store, self_ty, row.trait_def, &name)),
        }
    }

    /// Whether naming `declared` as a bound implies `wanted`: the same trait, or one
    /// whose supertraits include it. `T: Sub` carries `Super`'s promises, which is
    /// how a bound reaches a supertrait's associated type.
    pub fn implies(&self, declared: DefId, wanted: DefId) -> bool {
        if declared == wanted {
            return true;
        }
        let mut stack = vec![declared];
        let mut seen: Vec<DefId> = Vec::new();
        while let Some(def) = stack.pop() {
            if seen.contains(&def) || seen.len() > 32 {
                continue;
            }
            seen.push(def);
            let Some(decl) = self.trait_of(def) else { continue };
            if decl.supertraits.iter().any(|bound| bound.def == wanted) {
                return true;
            }
            stack.extend(decl.supertraits.iter().map(|bound| bound.def));
        }
        false
    }

    /// Whether `ty` implements `trait_def`, through some impl in this crate. The
    /// query is *matched* against each impl's self type, not compared by head: an
    /// impl for `Wrap<i64>` does not answer for `Wrap<bool>`. An impl's own
    /// parameter bounds are obligations too — `impl<T: Show> Show for Wrap<T>`
    /// applies to `Wrap<X>` only where `X: Show` — and they are followed down the
    /// argument the parameter took.
    pub fn implements(&self, store: &Store, ty: Ty, trait_def: DefId) -> bool {
        self.implements_from(store, ty, trait_def, &[])
    }

    /// The same question with the parameter bounds of the impl that is asking in
    /// hand: a generic impl answers an obligation on a parameter-shaped subject by
    /// carrying it back to the bounds its caller already wrote. `impl<T: Sealed>
    /// Sealed for Wrap<T>` answers `Wrap<T>: Sealed` for `impl<T: Sealed> Enc for
    /// Wrap<T>`, because `T: Sealed` is on both sides — and only then.
    pub fn implements_from(&self, store: &Store, ty: Ty, trait_def: DefId, own: &[GenericParam]) -> bool {
        self.implements_args(store, ty, trait_def, &[], own, &[])
    }

    /// `ty: trait_def<args>` — the same question with the arguments the bound
    /// wrote. `Carrier<u8>` is not `Carrier<i64>`, so an impl header that named
    /// other arguments does not answer it. `subst` is the argument list of the item
    /// that wrote the bound, applying to the bound's own `Ty::Param`s.
    pub fn implements_args(&self, store: &Store, ty: Ty, trait_def: DefId, args: &[Ty], own: &[GenericParam], subst: &[Ty]) -> bool {
        // An obligation can re-ask itself: `impl<T: Copy + Show> Show for T`
        // answers `u8: Show` by asking its own parameter for `u8: Show`, and
        // nothing in the question ever becomes smaller. rustc reports that as
        // E0275 (overflow evaluating the requirement) rather than recursing, and
        // so does this: past the depth limit the answer is "not proved" and the
        // flag says why, which is what lets the call site print rustc's code
        // instead of the process aborting on the stack.
        let depth = ENTER.with(|cell| {
            let depth = cell.get();
            cell.set(depth + 1);
            depth
        });
        if depth >= OBLIGATION_DEPTH_LIMIT {
            OVERFLOWED.with(|flag| flag.set(true));
            ENTER.with(|cell| cell.set(depth));
            return false;
        }
        let answer = self.implements_args_inner(store, ty, trait_def, args, own, subst);
        ENTER.with(|cell| cell.set(depth));
        answer
    }

    fn implements_args_inner(&self, store: &Store, ty: Ty, trait_def: DefId, args: &[Ty], own: &[GenericParam], subst: &[Ty]) -> bool {
        // A reference is a type of its own, and the question is asked of it first:
        // `where &'a Bag: IntoIterator` is answered by `impl IntoIterator for
        // &'a Bag`, and the erasure below reads the same obligation as one about
        // the pointee — an approximation that made every implementation written for
        // a reference invisible to a bound.
        if matches!(ty, Ty::Ref { .. }) && self.impls_answer(store, ty, trait_def, args, own, subst) {
            return true;
        }
        let ty = ty_matched(self, ty);
        // A bare marker bound on a scalar, which is a builtin impl rustc ships and
        // this build has no row for: `&str: Copy`, `u8: Send`, `char: Sized`.
        // `bound_holds_in` answers this for the bounds a *parameter* writes; an
        // opaque return type reached this function instead, so `impl Display + Copy`
        // over two `&'static str` branches failed on `&str: Copy` inside an `impl`
        // method while passing at the top of a file.
        if args.is_empty()
            && self.scalar(ty)
            && self.trait_of(trait_def).is_some_and(|decl| {
                decl.builtin
                    && matches!(decl.name.as_str(), "Copy" | "Clone" | "Sized" | "Send" | "Sync" | "Unpin")
                    && marker_on_text(decl.name.as_str(), ty)
            })
        {
            return true;
        }
        // The comparison traits for the primitives, in rustc's own shape: every
        // scalar is `PartialEq`/`PartialOrd`, and the two that promise a *total*
        // order are the integers, `bool`, `char` and `&str` — a float is not `Ord`
        // and not `Eq`, which is why the two groups are asked separately. No impl
        // row spells either, the way none spells `u8: Copy`.
        if args.is_empty() && self.scalar(ty) {
            if let Some(decl) = self.trait_of(trait_def).filter(|decl| decl.builtin) {
                let total = !matches!(self.head(ty), Ty::Float(_));
                if matches!(decl.name.as_str(), "PartialEq" | "PartialOrd")
                    || (total && matches!(decl.name.as_str(), "Eq" | "Ord" | "Hash"))
                {
                    return true;
                }
            }
        }
        // `IntoIterator` for the shapes its `for` lowering walks needs no `impl`
        // block, and this is the same list `builtin_iter_item` yields items for —
        // plus the floor's ranges, which are one type apiece rather than a shape
        // the lowering recognises. The answer is a *yes*, never a no: a type the
        // crate writes `impl IntoIterator for &Bag` for is a reference no builtin
        // shape names, and it is answered by the impl rows at the bottom like any
        // other trait. Refusing here closed the bound to every implementation a
        // reference carries.
        if self.traits.iter().any(|decl| decl.def == trait_def && decl.name == "IntoIterator")
            && (self.builtin_iter_item(ty).is_some() || matches!(ty, Ty::Vec { .. } | Ty::Array { .. }) || self.range_iter_item(ty).is_some())
        {
            return true;
        }
        // `Iterator` likewise: the vector a chain collects into is this
        // build's materialised iterator, so it implements the trait its
        // consumers (`next`, the adapters) are answered from. It is the one of
        // the two a crate *also* implements itself, so the builtin answer is
        // only the first: a type with its own `impl Iterator` is asked of the
        // impls below rather than refused because it is not a vector.
        if self.traits.iter().any(|decl| decl.def == trait_def && decl.name == "Iterator")
            && (self.builtin_iter_item(ty).is_some() || matches!(ty, Ty::Vec { .. }))
        {
            return true;
        }
        // `Display` and `Debug` for the primitives and the two text shapes:
        // rustc implements both, this build prints both (`{}` is `printf` and
        // `{:?}` the leaf set beside it), and no impl row spells them — the
        // floor's `impl Display for char` is the only one of them written out.
        // An opaque `impl Display + Copy` over two `&'static str` branches is
        // what `anstyle::Style::render_reset` returns, and without this list
        // that return type failed its own bound.
        if (self.builtins.display == Some(trait_def) || self.builtins.debug == Some(trait_def)) && builtin_format(ty) {
            return true;
        }
        // `Cow<str>: Display`: the checker's `CowView` answers a format
        // argument holding one, and no declared body can write that view,
        // so the impl is answered here beside the iterator shapes — an
        // opaque `impl Display` whose concrete type is a `Cow<str>` (the
        // shape `to_string_lossy` hands back) settles against it.
        if self.traits.iter().any(|decl| decl.def == trait_def && decl.name == "Display") {
            if let Some(cow) = self.builtins.cow {
                if let Some((template, args)) = self.decompose(ty) {
                    if template == cow && args.len() == 1 && args[0].is_text() {
                        return true;
                    }
                }
            }
        }
        // The operator traits for the primitive types: `u32: BitOr<Output = u32>`
        // is true because rustc implements it, and this build has no row to write
        // it. Answered here rather than as impl rows because the families differ
        // per trait; a struct still answers through the impl the crate wrote.
        if let Some(decl) = self.trait_of(trait_def).filter(|decl| decl.builtin && is_operator_trait(&decl.name)) {
            let stem = decl.name.strip_suffix("Assign").unwrap_or(&decl.name).to_owned();
            let settled = |asked: Ty| match asked {
                Ty::Param(index) => subst.get(index as usize).copied().unwrap_or(asked),
                other => other,
            };
            if primitive_operator(&stem, ty) {
                // `Rhs`: a shift's count is any integer, and every other operator
                // takes its own type. An argument nothing has settled yet says
                // nothing decidable, which is the rule the conversion arms follow.
                let rhs_ok = match args.first() {
                    None => true,
                    Some(arg) => match settled(*arg) {
                        Ty::Param(_) => true,
                        arg if matches!(stem.as_str(), "Shl" | "Shr") => matches!(arg, Ty::Int(_)),
                        arg => arg == ty,
                    },
                };
                if rhs_ok {
                    return true;
                }
            }
        }
        // The conversion traits' blanket impls, which no crate writes and the
        // floor does not spell: `Into` is `From` read backwards, `From` is
        // reflexive, and `AsRef` is reflexive plus the views this build's own
        // types already spell (`String`/`&str` as `str`, `Vec<u8>`/`String` as
        // bytes). Answering them here is what lets a bound the source wrote
        // (`T: Into<U>`, `T: AsRef<str>`) be checked — and dispatched — at the
        // instantiation that settles `T` and `U`.
        if let Some(decl) = self.trait_of(trait_def).filter(|decl| decl.builtin) {
            let settled = |asked: Ty| match asked {
                Ty::Param(index) => subst.get(index as usize).copied().unwrap_or(asked),
                other => other,
            };
            // An argument nothing has settled yet says nothing decidable —
            // the rule `trait_args_match` already follows for a header's own
            // arguments. `conv::<U, T>(x)` asks `T: Into<U>` before `U` is
            // known, and the expected type settles it afterwards. Scoped to
            // the conversion arms: an open subject of any other prelude trait
            // (`Wrapper<T>: Copy` at its template) is a real question the
            // headers below answer, and answering it here by fiat copied a
            // `Wrapper<String>` that rustc moves.
            match decl.name.as_str() {
                "Into" if args.len() == 1 => {
                    if !self.closed_under(ty, subst) || !self.closed_under(settled(args[0]), subst) {
                        return true;
                    }
                    if let Some(from_def) = self.builtin_trait_def("From") {
                        return self.implements_args(store, settled(args[0]), from_def, &[ty], own, subst);
                    }
                }
                "From" if args.len() == 1 && settled(args[0]) == ty => return true,
                // `u8: From<u8>` is reflexive above; the rest of rustc's `From`
                // matrix for the primitives is the *lossless* conversions, which no
                // crate writes and the floor does not spell either: `zmij`'s
                // `trait UInt: Copy + From<u8> + From<bool> + …` asks for two of
                // them before its impl can be checked. The rule is rustc's own —
                // an integer converts when every value of the source fits in the
                // destination — rather than a table of pairs, because a hand-written
                // matrix that answers four types and not the fifth is a bound that
                // type-checks in a test and not in a crate.
                "From" if args.len() == 1 && numeric_from(settled(args[0]), ty) => return true,
                // `impl From<&str> for String`, which rustc ships and no crate
                // writes: it is what makes `&str: Into<String>` hold, and a call
                // that asks the conversion at a settled `String` is where it is
                // needed.
                "From" if args.len() == 1 && matches!(ty, Ty::String) && matches!(settled(args[0]), Ty::Str) => {
                    return true;
                }
                "AsRef" if args.len() == 1 => {
                    if !self.closed_under(ty, subst) || !self.closed_under(settled(args[0]), subst) {
                        return true;
                    }
                    let target = settled(args[0]);
                    if target == ty {
                        return true;
                    }
                    let byte_slice = matches!(target, Ty::Slice { elem, .. } if matches!(elem, ElemTy::Int(IntTy::U8)));
                    let as_bytes = byte_slice
                        && (matches!(ty, Ty::String) || matches!(ty, Ty::Vec { elem } if matches!(elem, ElemTy::Int(IntTy::U8))));
                    let as_str = matches!(target, Ty::Str) && matches!(ty, Ty::String | Ty::Str);
                    if as_bytes || as_str {
                        return true;
                    }
                }
                _ => {}
            }
        }
        self.impls_answer(store, ty, trait_def, args, own, subst)
    }

    /// The impl rows of this crate against one question: does a header whose self
    /// type is `ty` bind every parameter to something that keeps the header's own
    /// bounds? The bottom of [`implements_args_inner`], split out because a
    /// reference subject is asked this question as written before the pointee's
    /// answer is tried.
    fn impls_answer(&self, store: &Store, ty: Ty, trait_def: DefId, args: &[Ty], own: &[GenericParam], subst: &[Ty]) -> bool {
        self.implementers_of(ty, trait_def).any(|header| {
            let mut binds: Vec<Option<Ty>> = vec![None; header.params().len()];
            // The answering impl is generic over the subject: unifying its header
            // with the open subject is the direction that records what its own
            // parameters stand for, so both directions are tried.
            if !self.match_template_in(&store.pointees, header.self_ty, ty, &mut binds, subst)
                && !self.match_template(&store.pointees, ty, header.self_ty, &mut binds)
            {
                return false;
            }
            if !self.trait_args_match(store, &header.trait_args(), args, &mut binds, subst) {
                return false;
            }
            // A parameter the self type does not settle is still settled by a
            // *binding* of another one: `where I: Iterator<Item = T>` names `T`
            // only through `I`, so the row cannot be judged until `T` is read.
            if !self.solve_assoc_slots(header.params(), own, &mut binds) {
                return false;
            }
            header.params().iter().enumerate().all(|(index, param)| {
                let Some(arg) = binds.get(index).copied().flatten() else { return param.bounds.is_empty() };
                // An argument that is the asking impl's own parameter is answered by
                // its header, through the supertrait chain.
                if let Ty::Param(open) = arg {
                    if own.get(open as usize).is_some_and(|mine| {
                        param.bounds.iter().all(|bound| mine.bounds.iter().any(|declared| self.implies(*declared, *bound)))
                    }) {
                        return true;
                    }
                }
                self.param_answers(store, param, arg, &binds)
            })
        })
    }

    /// Whether one impl's parameter bounds hold for the type the header's match
    /// bound it to — including the arguments each bound wrote, read through the
    /// same binding.
    ///
    /// The bound is asked [`Resolution::bound_holds_in_with`], because the match
    /// that bound the parameter is the one that had the store in hand: a box's
    /// pointee is a row in the tuple and container tables, so `Box<[u8]>:
    /// PartialEq` is `[u8]`'s answer from its element rather than a missing impl.
    fn param_answers(&self, store: &Store, param: &GenericParam, arg: Ty, binds: &[Option<Ty>]) -> bool {
        let subst: Vec<Ty> = binds.iter().map(|slot| (*slot).unwrap_or(Ty::Unit)).collect();
        self.param_bounds(param)
            .into_iter()
            .all(|(bound, bound_args)| self.bound_holds_in_with(store, arg, bound, bound_args, &subst))
    }

    /// Fill the slots an impl row's own bindings determine, and refute the row when
    /// one of them disagrees with the type it was already bound to.
    ///
    /// `where I: Iterator<Item = T>` is the shape serde_core's `SeqDeserializer`
    /// impls are written in: `T` appears nowhere in `SeqDeserializer<I, E>`, so
    /// the self type settles `I` and `E` and leaves `T` empty, and the row was then
    /// read as refuted at the next parameter's empty bounds. `T` is not unknown —
    /// it is `I`'s `Item`, and the argument `I` was matched with says which:
    ///
    /// - the asking impl's own parameter (`impl<'de, I, T, E> IntoDeserializer
    ///   for SeqDeserializer<I, E>` asks it of itself), whose pin is the same
    ///   binding read from the other side;
    /// - a shape this build iterates (`builtin_iter_item`), or a projection over
    ///   one whose declaring trait binds its own `Item` to `Self::Item` — the
    ///   declaration `IntoIterator` carries, which is the only answer there is for
    ///   a carrier whose impls are the `for` lowering's rather than rows.
    ///
    /// A slot nothing here can name stays empty and its bounds are read as they
    /// were. `false` is a row whose binding names a different type than the one the
    /// parameter was already bound to — `S<Proj, u8>` where `Proj` yields `i64` —
    /// which is rustc's E0271 and must not become a pass.
    fn solve_assoc_slots(&self, params: &[GenericParam], own: &[GenericParam], binds: &mut [Option<Ty>]) -> bool {
        for index in 0..params.len() {
            let Some(arg) = binds.get(index).copied().flatten() else { continue };
            for pin in &params[index].assoc {
                let Ty::Param(slot) = pin.ty else { continue };
                let slot = slot as usize;
                if slot == index || slot >= binds.len() {
                    continue;
                }
                let Some(answer) = self.assoc_slot_answer(arg, pin.trait_def, &pin.name, own) else { continue };
                match binds[slot] {
                    None => binds[slot] = Some(answer),
                    Some(held) if held == answer => {}
                    Some(_) => return false,
                }
            }
        }
        true
    }

    /// What one argument binds for a name a row's bound pins, read without the
    /// store: the asker's own pin when the argument is its parameter, and the item
    /// this build iterates when the argument is a container or a projection whose
    /// declaration says its binding is the carrier's own.
    fn assoc_slot_answer(&self, arg: Ty, trait_def: DefId, name: &str, own: &[GenericParam]) -> Option<Ty> {
        if let Ty::Param(index) = arg {
            let mine = own.get(index as usize)?;
            return mine
                .assoc
                .iter()
                .find(|pin| pin.trait_def == trait_def && pin.name == name)
                .map(|pin| pin.ty);
        }
        let carrier = match arg {
            Ty::Assoc(id) => match self.projection_row(id) {
                Some(row) if self.binds_the_iterated_item(row.trait_def, row.name, trait_def, name) => row.self_ty,
                _ => return None,
            },
            // A bare container is answered only for the pin this build's *own*
            // iterator rule describes: `I: Iterator<Item = T>` and its
            // `IntoIterator` spelling. `I: Widget<Item = T>` is a question about a
            // crate trait, and the item of a `Vec` says nothing about it.
            other if self.pin_is_the_iterated_item(trait_def, name) => other,
            _ => return None,
        };
        self.builtin_iter_item(carrier).or_else(|| self.range_iter_item(carrier))
    }

    /// Whether a pin is `Item` of the floor's `Iterator` or `IntoIterator` — the two
    /// traits [`Resolution::builtin_iter_item`] is the answer for.
    fn pin_is_the_iterated_item(&self, trait_def: DefId, name: &str) -> bool {
        name == "Item"
            && self
                .trait_of(trait_def)
                .is_some_and(|decl| matches!(decl.name.as_str(), "Iterator" | "IntoIterator"))
    }

    /// Whether `trait_def` is the floor's `IntoIterator` and its declaration of
    /// `declared` puts the bound `bound` on it, binding `name` to that trait's own
    /// `Item` — `type IntoIter: Iterator<Item = Self::Item>`, which is the one
    /// declaration here whose pinned value *is* the item a `for` loop binds, and so
    /// the one [`Resolution::builtin_iter_item`] can answer without the store.
    ///
    /// A user trait can bind the same shape over an associated type of its own
    /// (`type B: Iterator<Item = Self::A>`), where the item is `<C as Tr>::A` — not
    /// the carrier's item — so only `IntoIterator` passes this gate.
    fn binds_the_iterated_item(&self, trait_def: DefId, declared: StrId, bound: DefId, name: &str) -> bool {
        let is_into_iterator = self.trait_of(trait_def).is_some_and(|decl| decl.name == "IntoIterator");
        if !is_into_iterator {
            return false;
        }
        let Some((_, bounds)) = self.assoc_decl_bounds.iter().find(|((def, id), _)| *def == trait_def && *id == declared) else {
            return false;
        };
        bounds.iter().filter(|row| row.def == bound).any(|row| {
            row.bindings.iter().any(|(bound_name, ty)| {
                bound_name == name
                    && match ty {
                        Ty::Assoc(id) => self.projection_row(*id).is_some_and(|inner| inner.self_ty == Ty::Param(0) && inner.trait_def == trait_def),
                        _ => false,
                    }
            })
        })
    }

    /// Whether the arguments one impl header wrote describe the arguments a bound
    /// asks for. An argument the header wrote with its own parameter is a slot to
    /// bind; a concrete one has to be the same argument, once the bound's own
    /// parameters are read through `subst`.
    fn trait_args_match(&self, store: &Store, header: &[Ty], wanted: &[Ty], binds: &mut [Option<Ty>], subst: &[Ty]) -> bool {
        if header.len() != wanted.len() {
            return false;
        }
        for (wrote, asked) in header.iter().zip(wanted.iter()) {
            let open = matches!(*wrote, Ty::Param(_) | Ty::ParamRef { .. });
            // A subject argument the call has not settled says nothing decidable,
            // which is the rule everywhere else here: an open type is accepted.
            if !open && !self.closed_under(*asked, subst) {
                continue;
            }
            if !self.match_template_in(&store.pointees, *wrote, *asked, binds, subst) {
                return false;
            }
        }
        true
    }

    /// Whether `ty` is a settled type once `subst` is applied to its parameters.
    fn closed_under(&self, ty: Ty, subst: &[Ty]) -> bool {
        match ty {
            Ty::Param(index) => subst.get(index as usize).copied().is_some_and(|arg| self.closed_under(arg, &[])),
            Ty::ParamRef { index, .. } => subst.get(index as usize).copied().is_some_and(|arg| self.closed_under(arg, &[])),
            Ty::GenVar(_) | Ty::GenRef { .. } | Ty::Assoc(_) | Ty::AssocRef { .. } => false,
            Ty::Adt(_) | Ty::App(_) | Ty::AppRef { .. } => match self.shape_of(ty) {
                Some((_, args)) => args.iter().all(|arg| self.closed_under(*arg, subst)),
                None => self.is_closed(ty),
            },
            _ => self.is_closed(ty),
        }
    }

    /// Whether a trait declares a type parameter besides `Self`. A bound on one
    /// written without arguments is rustc's `E0107`, never the bare trait.
    pub fn trait_takes_args(&self, def: DefId) -> bool {
        trait_param_count(self, def) > 0
    }

    /// The bounds a parameter writes, each with the type arguments it wrote:
    /// `C: Carrier<K> + Clone` is `[(Carrier, [K]), (Clone, [])]`. A trait named
    /// twice at two argument lists is two entries, which is what makes
    /// `T: Carrier<u8> + Carrier<i64>` two obligations rather than one.
    pub fn param_bounds<'a>(&'a self, param: &'a GenericParam) -> Vec<(DefId, &'a [Ty])> {
        Self::bounds_written(&param.bounds, &param.applied)
    }

    /// The `(trait, arguments)` pairs a written bound set names: each trait once
    /// per argument list it was written at, and with no argument list for a bare
    /// name. A parameter's bounds and a `where` subject's are the same shape, and
    /// are read the same way.
    pub fn bounds_written<'a>(bounds: &'a [DefId], applied: &'a [(DefId, Vec<Ty>)]) -> Vec<(DefId, &'a [Ty])> {
        let mut out: Vec<(DefId, &'a [Ty])> = Vec::new();
        for def in bounds {
            let mut wrote = applied.iter().filter(|entry| entry.0 == *def).peekable();
            if wrote.peek().is_none() {
                out.push((*def, &[][..]));
                continue;
            }
            for (applied, args) in wrote {
                out.push((*applied, args.as_slice()));
            }
        }
        out
    }

    /// Whether a trait's declaration puts `wanted`, at `wanted_args`, on the
    /// associated type `name`: the sentence that promises `Self::Error: Error` in
    /// `trait SeqAccess<'de> { type Error: Error; }`.
    ///
    /// The *arguments* the declaration wrote have to match the question: a
    /// declaration that says `type Out: Carrier<u8>` is a promise about one
    /// instantiation, and answering it from the bare def would accept
    /// `Carrier<i64>`. The *bindings* it wrote are the other kind of clause — they
    /// constrain what the binding itself binds, not who satisfies the trait, and
    /// rustc's `type IntoIter: Iterator<Item = Self::Item>` is exactly that
    /// shape: the row is a promise that every `IntoIter` is an `Iterator`, with a
    /// note about which `Iterator` its `Item` is. A query asking `Iterator` with
    /// no binding of its own is answered by that row, so the bindings must not
    /// disqualify it — skipping them refused `<Vec<T> as
    /// IntoIterator>::IntoIter: Iterator`, a program rustc compiles.
    pub fn assoc_decl_bound_holds(&self, trait_def: DefId, name: StrId, wanted: DefId, wanted_args: &[Ty]) -> bool {
        let Some((_, bounds)) = self.assoc_decl_bounds.iter().find(|((def, id), _)| *def == trait_def && *id == name) else {
            return false;
        };
        bounds.iter().any(|row| {
            row.args.as_ref().is_none_or(|args| args.len() == row.written && row.written == wanted_args.len())
                && row.args.as_ref().is_none_or(|args| args.iter().zip(wanted_args).all(|(wrote, asked)| wrote == asked))
                && self.implies(row.def, wanted)
        })
    }

    /// Whether a type satisfies one bound, at the arguments that bound wrote, with
    /// the bound's own parameters read through `subst`.
    pub fn bound_holds_in(&self, store: &Store, arg: Ty, bound: DefId, bound_args: &[Ty], subst: &[Ty]) -> bool {
        self.bound_answer(store, arg, bound, bound_args, subst) == BoundAnswer::Holds
    }

    /// [`Resolution::bound_holds_in`] with the tuple table in reach, the same way
    /// [`Resolution::is_copy_with`] reaches it for `Copy`.
    ///
    /// A tuple's or a container's comparison traits are its members' own: rustc's
    /// builtin impls are elementwise, so `(A, B): Ord` holds exactly when `A: Ord`
    /// and `B: Ord`, and `Option<A>`, `Vec<A>`, `[A; N]` and `[A]` answer the same
    /// way (§`Vec<T>: Ord` is what `BTreeMap<Vec<T>, _>` needs). The recursion
    /// answers a nested tuple and a container of a container by the same walk. No
    /// other trait is elementwise, so everything else is the plain question.
    ///
    /// The elements of a `Ty::Tuple` live only in the store's interned table, which
    /// is why the ground [`Resolution::bound_holds_in`] cannot see them: a caller
    /// that holds the store asks this one.
    pub fn bound_holds_in_with(&self, store: &Store, arg: Ty, bound: DefId, bound_args: &[Ty], subst: &[Ty]) -> bool {
        let matched = ty_matched(self, arg);
        let elementwise = self
            .trait_of(bound)
            .filter(|decl| decl.builtin)
            .is_some_and(|decl| matches!(decl.name.as_str(), "PartialEq" | "PartialOrd" | "Eq" | "Ord"));
        // A tuple and a container both answer their comparison traits from their
        // members: rustc's builtin impls are elementwise for a tuple, a `Vec`, an
        // array, a slice and an `Option`, so one recursion over the members answers
        // every one of them and a container of a container answers by the same walk.
        // The member list is the only thing the ground predicate cannot see, which
        // is what this variant exists for.
        if elementwise {
            let members: Option<Vec<Ty>> = match matched {
                Ty::Tuple(index) => store.tuple_of(index).map(|elements| elements.to_vec()),
                Ty::Option { elem } | Ty::Vec { elem } => Some(vec![elem.ty(store)]),
                Ty::Array { elem, .. } | Ty::Slice { elem, .. } => Some(vec![elem.ty(store)]),
                _ => None,
            };
            if let Some(members) = members {
                return members
                    .iter()
                    .all(|member| self.bound_holds_in_with(store, *member, bound, bound_args, subst));
            }
        }
        self.bound_holds_in(store, arg, bound, bound_args, subst)
    }

    /// The same question, with a third answer: a bound that re-asks itself runs
    /// out of depth rather than being refuted, which is rustc's E0275 and not its
    /// E0277. A caller with diagnostics in hand names the difference; every other
    /// caller reads [`Resolution::bound_holds_in`], where only a proof holds.
    pub fn bound_answer(&self, store: &Store, arg: Ty, bound: DefId, bound_args: &[Ty], subst: &[Ty]) -> BoundAnswer {
        // Only the outermost question owns the flag: a nested one — an impl's own
        // bound asking the next question — would otherwise clear the record on its
        // way out and the cycle would read as a plain failure at the top.
        let outermost = ENTER.with(|cell| cell.get()) == 0;
        if outermost {
            OVERFLOWED.with(|flag| flag.set(false));
        }
        let holds = self.bound_holds_args(store, arg, bound, bound_args, subst);
        if holds {
            BoundAnswer::Holds
        } else if outermost && OVERFLOWED.with(|flag| flag.replace(false)) {
            BoundAnswer::Overflow
        } else {
            BoundAnswer::No
        }
    }

    fn bound_holds_args(&self, store: &Store, arg: Ty, bound: DefId, bound_args: &[Ty], subst: &[Ty]) -> bool {
        // The bound's own arguments are written in the item's parameter space: one
        // that is not a settled type here says nothing decidable, and judging it
        // would refuse `T: Into<U>` for a `U` the instantiation has not named yet.
        if bound_args.iter().any(|written| !self.closed_under(*written, subst)) {
            return true;
        }
        // `Send` and `Sync` are auto traits: rustc implements both for every type
        // whose fields are likewise, and an `unsafe impl` exists to *withdraw* that
        // implicit promise rather than add one. This build has one thread of control,
        // so the promise every value makes is trivially kept and no type here can
        // break it — the floor's own note on `core::marker` says the same. They are
        // declared there rather than synthesised beside `Copy`, so the marker
        // shortcut below cannot name them, and without this arm a crate's bound
        // (`clap_builder`'s `dyn Any + Send + Sync`, `syn`'s `impl<T: Copy> Send for
        // ThreadBound<T>`, `memchr`'s `assert_send_sync::<T>`) was an obligation
        // nothing satisfied — and coherence then read `Plain: Send` as false, so an
        // `impl<T: Send> Tag for T` beside an `impl Tag for Plain` missed rustc's
        // E0119.
        if bound_args.is_empty() && self.trait_of(bound).is_some_and(|decl| decl.auto) {
            return true;
        }
        // The marker shortcut is for the *markers* by name, as `implements_args`
        // spells it: `Neg` and the operator traits are builtin rows too, and a
        // scalar does not satisfy one of those just by being a scalar — rustc's
        // `u8: Neg` is E0277, which `primitive_operator` answers below.
        let marker = self.trait_of(bound).is_some_and(|decl| {
            decl.builtin
                && matches!(decl.name.as_str(), "Copy" | "Clone" | "Sized" | "Send" | "Sync" | "Unpin")
                && marker_on_text(&decl.name, arg)
        });
        // The scalar shortcut answers a bare marker bound only: an applied
        // one (`T: Into<U>`, `T: AsRef<str>`) is a real question about the
        // argued types, and `implements_args` answers it below.
        if marker && self.scalar(arg) && bound_args.is_empty() {
            return true;
        }
        // The floor's own formatting/hash traits are declared traits, not
        // synthesised rows, so the marker shortcut misses them — but a scalar
        // satisfies them by construction (`i64: Debug`, `bool: Hash`), and the
        // `{:?}`/`hash` leaves that print and mix a scalar are the same answer
        // spelled without an impl row. A float has no `Hash` in rustc either.
        if bound_args.is_empty() && self.scalar(arg) {
            if let Some(decl) = self.trait_of(bound) {
                if matches!(decl.name.as_str(), "Debug" | "Display") {
                    return true;
                }
                if decl.name == "Hash" && !matches!(self.head(arg), Ty::Float(_)) {
                    return true;
                }
            }
        }
        // A slice satisfies `Debug` through the same leaf that prints rustc's
        // `[a, b]`, which is `impl<T: Debug> Debug for [T]` spelled without an impl
        // row. `Display` has no such leaf — `[u8]: Display` is rustc's E0277 — so
        // only `Debug` is answered here; the leaf names an element it cannot print.
        if bound_args.is_empty() && matches!(self.head(arg), Ty::Slice { .. }) {
            if let Some(decl) = self.trait_of(bound) {
                if decl.name == "Debug" {
                    return true;
                }
            }
        }
        // A projection over a parameter is answered by the declaration of the trait
        // it projects from, when that declaration constrains the name: `Self::Error:
        // Error` inside `trait SeqAccess<'de>`, and `A::Error: Error` for an `A`
        // bound by it. The same rule `obligation_holds` reads, reached from the
        // instantiation side — where a signature naming `Result<T, Self::Error>`, or
        // an impl binding `type Variant = A::Variant`, asks it.
        if assoc_bound_declared(store, self, arg, bound, bound_args) {
            return true;
        }
        self.implements_args(store, arg, bound, bound_args, &[], subst)
    }

    /// One bound as a diagnostic writes it: `Carrier<u8>`, or `Carrier<K>` when the
    /// argument is a parameter of the item the bound was written on.
    pub fn bound_name(&self, def: DefId, args: &[Ty], names: &[GenericParam]) -> String {
        let mut text = self.trait_name_of(def);
        if !args.is_empty() {
            let listed: Vec<String> = args
                .iter()
                .map(|arg| match arg {
                    Ty::Param(index) => names
                        .get(*index as usize)
                        .map(|param| param.name.clone())
                        .unwrap_or_else(|| self.ty_name(*arg)),
                    other => self.ty_name(*other),
                })
                .collect();
            text.push('<');
            text.push_str(&listed.join(", "));
            text.push('>');
        }
        text
    }

    /// The text a failed `subject: Trait<args>` obligation prints, when the trait's
    /// declaration wrote a `#[diagnostic::on_unimplemented(…)]`: its `message`,
    /// `label` and `note`s with `{Self}` and each declared parameter replaced by
    /// what this instantiation gave them.
    ///
    /// `args` are the arguments the bound wrote, in the parameter space `subst`
    /// maps to the instantiation's own types, and `subject` is how the failing type
    /// already reads in a diagnostic. `None` when the declaration wrote no payload,
    /// or when a placeholder names an argument this instantiation cannot spell —
    /// rustc's grammar has no placeholder it leaves in the text, and a caller with
    /// no text falls back to its own generic sentence.
    pub fn unimplemented_text(&self, trait_def: DefId, subject: &str, args: &[Ty], subst: &[Ty]) -> Option<busty_syntax::OnUnimplemented> {
        let declared = self.params(trait_def);
        let payload = self.trait_of(trait_def)?.on_unimplemented.clone()?;
        payload.applied(|name| {
            if name == "Self" {
                return Some(subject.to_owned());
            }
            // `Self` holds position 0 of a trait's parameter list, so the n-th
            // written argument is the name at position n+1 — the same offset
            // `bound_name` reads.
            let index = declared.iter().position(|param| param.name == name)?;
            let arg = *args.get(index.checked_sub(1)?)?;
            let settled = match arg {
                Ty::Param(open) => *subst.get(open as usize)?,
                other => other,
            };
            self.is_closed(settled).then(|| self.ty_name(settled))
        })
    }

    /// The methods a `dyn Trait` value has, in vtable order: the trait's own, in
    /// declaration order, then each supertrait's — depth first, in the order the
    /// declaration wrote the bounds. Each entry is `(declaring trait, method
    /// index in that trait)`, because a vtable entry is *that* trait's impl
    /// method: `impl Display for T` and `impl Error for T` are two impls and a
    /// `dyn Error` needs both.
    ///
    /// The order is the whole contract between this function, the checker's slot
    /// numbers and the backend's emitted table, so it is deterministic: no hash
    /// maps, no deduplication by name, and a supertrait reached twice is skipped
    /// rather than repeated.
    pub fn vtable_methods(&self, def: DefId) -> Vec<(DefId, u32)> {
        let mut out = Vec::new();
        let mut seen = Vec::new();
        self.walk_vtable_methods(def, &mut out, &mut seen);
        out
    }

    fn walk_vtable_methods(&self, def: DefId, out: &mut Vec<(DefId, u32)>, seen: &mut Vec<DefId>) {
        if seen.contains(&def) {
            return;
        }
        seen.push(def);
        let Some(declared) = self.trait_of(def) else { return };
        for index in 0..declared.methods.len() as u32 {
            // A method the declaration restricted with `where Self: Sized` is not
            // one a trait object carries: it holds for every type an impl can be
            // written for and for none that `dyn` stands for, so it takes no slot.
            // The trait stays object-safe on its other methods, which is what
            // makes the restriction useful rather than fatal.
            if declared.methods[index as usize].sized_self {
                continue;
            }
            out.push((def, index));
        }
        for supertrait in declared.supertraits.clone() {
            self.walk_vtable_methods(supertrait.def, out, seen);
        }
    }

    /// One method a trait declares, by the trait and its position in that
    /// trait's declaration.
    pub fn trait_method(&self, def: DefId, index: u32) -> Option<&TraitMethod> {
        self.trait_of(def)?.methods.get(index as usize)
    }

    /// The slot of one trait's method in `dyn Trait`'s table: the question
    /// `format!` asks, where two traits in one table may both declare a method
    /// named `fmt` and only the wanted trait's is the one to call.
    pub fn vtable_slot_of(&self, def: DefId, declaring: DefId, name: &str) -> Option<(u32, u32)> {
        self.vtable_methods(def).into_iter().enumerate().find_map(|(slot, (trait_def, index))| {
            if trait_def != declaring {
                return None;
            }
            let method = self.trait_method(trait_def, index)?;
            (method.name == name).then_some((slot as u32, index))
        })
    }

    /// The slot a method name occupies in `dyn Trait`'s vtable, and which trait's
    /// impl answers for it: the first match in vtable order, which is the object's
    /// own trait before any supertrait's.
    pub fn vtable_slot(&self, def: DefId, name: &str) -> Option<(u32, DefId, u32)> {
        self.vtable_methods(def).into_iter().enumerate().find_map(|(slot, (trait_def, index))| {
            let method = self.trait_method(trait_def, index)?;
            (method.name == name).then_some((slot as u32, trait_def, index))
        })
    }

    /// The method `name` that `trait_def` or one of its supertraits declares,
    /// whether or not a trait object carries it: the question a `dyn` call asks
    /// when the vtable has no slot for the name, so the refusal can say *why*
    /// rather than report a method that exists as missing.
    pub fn trait_method_named(&self, def: DefId, name: &str) -> Option<&TraitMethod> {
        let declared = self.trait_of(def)?;
        if let Some(method) = declared.methods.iter().find(|method| method.name == name) {
            return Some(method);
        }
        declared
            .supertraits
            .iter()
            .find_map(|supertrait| self.trait_method_named(supertrait.def, name))
    }

    /// Why `dyn Trait` cannot be a trait object here, or `None` when it can.
    ///
    /// Every rule here is rustc's own E0038 rule set, narrowed to what this build's
    /// tables can carry, and stated so a refusal names which one it hit:
    ///
    /// - every method has a receiver — an associated function has nothing to
    ///   dispatch on, which is rustc's reason too;
    /// - no method names `Self` outside its receiver, since a returned or accepted
    ///   `Self` is a value of unknown size at a call through a table;
    /// - the trait declares no associated constant, because a table of functions
    ///   has nowhere to put a value;
    /// - every supertrait is itself object-safe, since its methods sit in the same
    ///   table.
    ///
    /// A by-value `self` receiver is *not* a violation: rustc admits it, and the
    /// object is the same shape. What this build cannot do is *call* one — the
    /// value's size is unknown at the call — so that is refused there, where the
    /// call is written, and the entry it would have used stays in the table.
    /// Why a trait cannot become an object, with the code rustc reports for it.
    /// Object safety is E0038; a `Self` inside an applied type is the type
    /// parameter's implicit `Sized` bound failing, which rustc reports as E0277.
    pub fn object_safety_violation(&self, store: &Store, def: DefId) -> Option<(Code, String)> {
        let mut seen = Vec::new();
        self.object_safety_walk(store, def, &mut seen)
    }

    fn object_safety_walk(&self, store: &Store, def: DefId, seen: &mut Vec<DefId>) -> Option<(Code, String)> {
        if seen.contains(&def) {
            return None;
        }
        seen.push(def);
        let Some(declared) = self.trait_of(def) else {
            return Some((Code::OBJECT_UNSAFE, "a trait this crate does not declare".to_owned()));
        };
        for method in &declared.methods {
            // A method the declaration restricted with `where Self: Sized` is not
            // one a trait object carries, so nothing about it makes the trait
            // unsafe to put behind `dyn` — a returned `Self` included, which is
            // the shape `fn make(&self) -> Self where Self: Sized` writes.
            if method.sized_self {
                continue;
            }
            if method.receiver.is_none() {
                return Some((
                    Code::OBJECT_UNSAFE,
                    format!("associated function `{}` has no receiver to dispatch on", method.name),
                ));
            }
            let named = self
                .self_naming(store, method.ret)
                .or_else(|| method.params.iter().find_map(|param| self.self_naming(store, *param)));
            if let Some(code) = named {
                return Some(match code {
                    Code::SIZED_REQUIRED => (
                        code,
                        format!(
                            "method `{}` names `Self` inside an applied type, and the size for values of type `Self` cannot be known at compilation time",
                            method.name
                        ),
                    ),
                    _ => (
                        code,
                        format!(
                            "method `{}` names `Self` outside its receiver, which is a value of unknown size at a call through a trait object",
                            method.name
                        ),
                    ),
                });
            }
        }
        if let Some(declared_const) = declared.consts.first() {
            return Some((
                Code::OBJECT_UNSAFE,
                format!(
                    "it declares the associated constant `{}`, and a table of methods has no slot for a value",
                    declared_const.name
                ),
            ));
        }
        for supertrait in declared.supertraits.clone() {
            if let Some(reason) = self.object_safety_walk(store, supertrait.def, seen) {
                return Some(reason);
            }
        }
        None
    }

    /// The code for the first `Self` a signature names, when it names one: E0277
    /// inside an applied type, where the failing bound is the parameter's
    /// implicit `Sized`, and E0038 for a `Self` in its own right.
    pub fn self_naming(&self, store: &Store, ty: Ty) -> Option<Code> {
        match ty {
            Ty::Param(0) | Ty::ParamRef { index: 0, .. } => Some(Code::OBJECT_UNSAFE),
            Ty::Box(id) => store.pointee_of(id).and_then(|pointee| self.self_naming(store, pointee)),
            // An application spells the shape `Pair<Self>`, by value or behind a
            // reference: the argument is the `Self`, and what rustc refuses is
            // `Pair`'s implicit `Sized` bound on it — E0277, not E0038.
            Ty::App(id) | Ty::AppRef { app: id, .. } => {
                let (_, args) = self.apps.get(id as usize)?;
                args.iter().any(|arg| self.self_naming(store, *arg).is_some()).then_some(Code::SIZED_REQUIRED)
            }
            // An address of a type a source cannot spell directly (a `&T` whose
            // `T` is not an ADT def) is read through its pointee row.
            Ty::Ptr(id) => store.pointee_of(id).and_then(|pointee| self.self_naming(store, pointee)),
            // A declared type's arguments are its instantiation's, which is what
            // `shape` reads back: `Pair<Self>` is an ADT def whose argument is
            // `Self`, by value or behind the reference this arm matched.
            Ty::Adt(_) | Ty::Ref { .. } => {
                // The applied form of a reference is the one its pointee names.
                let applied = match ty {
                    Ty::Ref { def, .. } => Ty::Adt(def),
                    other => other,
                };
                match self.shape(applied) {
                    Some((_, args)) if !args.is_empty() => args
                        .iter()
                        .any(|arg| self.self_naming(store, *arg).is_some())
                        .then_some(Code::SIZED_REQUIRED),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// Match a template type against a concrete one, recording what each of the
    /// template's parameters stands for.
    fn match_template(&self, pointees: &[Ty], template: Ty, actual: Ty, binds: &mut [Option<Ty>]) -> bool {
        self.match_template_in(pointees, template, actual, binds, &[])
    }

    /// The same match, with the *actual* side's parameters read through `subst`.
    /// A bound written on one item (`C: Carrier<K>`) is asked at a call to
    /// another, and its `Ty::Param(0)` there means whatever that call gave the
    /// first parameter of the item that wrote it.
    fn match_template_in(&self, pointees: &[Ty], template: Ty, actual: Ty, binds: &mut [Option<Ty>], subst: &[Ty]) -> bool {
        let actual = match actual {
            Ty::Param(index) => subst.get(index as usize).copied().unwrap_or(actual),
            Ty::ParamRef { index, mutable } => match subst.get(index as usize).copied() {
                Some(Ty::Adt(def)) => Ty::Ref { def, mutable },
                Some(Ty::App(app)) => Ty::AppRef { app, mutable },
                Some(Ty::Param(inner)) => Ty::ParamRef { index: inner, mutable },
                Some(_) | None => actual,
            },
            other => other,
        };
        match template {
            Ty::Param(index) => match binds.get(index as usize).copied().flatten() {
                Some(bound) => bound == actual,
                None => match binds.get_mut(index as usize) {
                    Some(slot) => {
                        *slot = Some(actual);
                        true
                    }
                    None => false,
                },
            },
            Ty::ParamRef { index, mutable } => match actual {
                Ty::Ref { def, mutable: mutability } if mutability == mutable => match binds.get_mut(index as usize) {
                    Some(slot @ None) => {
                        *slot = Some(Ty::Adt(def));
                        true
                    }
                    Some(Some(bound)) => *bound == Ty::Adt(def),
                    None => false,
                },
                _ => false,
            },
            Ty::Adt(def) => match (self.shape(Ty::Adt(def)), self.shape(actual)) {
                (Some((ours, our_args)), Some((theirs, their_args))) => {
                    ours == theirs
                        && our_args.len() == their_args.len()
                        && our_args.iter().zip(their_args.iter()).all(|(left, right)| self.match_template_in(pointees, *left, *right, binds, subst))
                }
                _ => false,
            },
            Ty::Ref { def, mutable } => match actual {
                Ty::Ref { def: theirs, mutable: mutability } if mutability == mutable => {
                    self.match_template_in(pointees, Ty::Adt(def), Ty::Adt(theirs), binds, subst)
                }
                _ => false,
            },
            // `[T; 9]` against `[M; 9]`: the length is written on both sides and
            // has to be the same one (`[T; 9]` and `[T; 8]` are two headers), and
            // the element binds the impl's parameter exactly as an ADT's argument
            // does. A settled element is the same element: `impl Show for [M; 9]`
            // reaches `[M; 9]` and not `[N; 9]`.
            Ty::Vec { elem } => match actual {
                Ty::Vec { elem: theirs } => self.match_template_elem(elem, theirs, binds),
                _ => false,
            },
            // `impl<T> Mk for Option<T>` against an `Option<M>` receiver: the
            // payload binds the impl's parameter exactly as a vector's element
            // does. The payload is an `ElemTy`, so a written `Option<i64>` meets
            // only itself and an open one binds whatever the receiver holds.
            Ty::Option { elem } => match actual {
                Ty::Option { elem: theirs } => self.match_template_elem(elem, theirs, binds),
                _ => false,
            },
            Ty::Array { elem, len } => match actual {
                Ty::Array { elem: theirs, len: their_len } if their_len == len => {
                    self.match_template_elem(elem, theirs, binds)
                }
                _ => false,
            },
            // `impl<T> Serialize for [T]` against a receiver of `&[M]`: the
            // element binds the impl's parameter exactly as a vector's does, the
            // same call and not a slice-shaped special case. The mutability has to
            // agree, because `&[T]` and `&mut [T]` are two impls rustc keeps apart.
            Ty::Slice { elem, mutable } => match actual {
                Ty::Slice { elem: theirs, mutable: their_mutable } if their_mutable == mutable => {
                    self.match_template_elem(elem, theirs, binds)
                }
                _ => false,
            },
            // `impl<T: Debug> Debug for Box<T>` against `Box<str>`: the pointee
            // binds the impl's parameter exactly as a vector's element does, which
            // is what makes a bound on a boxed type answerable from the one blanket
            // impl rustc writes in `alloc` rather than from a row per trait and
            // per pointee shape. The pointee is read through
            // [`Self::box_pointee`]: `Box<str>`, `Box<[T]>` and `Box<dyn Trait>`
            // carry it inline, and `Ty::Box`/`Ty::BoxUnsized` name it by a row in
            // the store's pointee table — the one read this matcher cannot make for
            // itself, which is why a caller that has no store passes `pointees: &[]`
            // and gets the two-round comparison this arm had before.
            other if box_shaped(other) => match (box_pointee(pointees, other), box_pointee(pointees, actual)) {
                (Some(mine), Some(theirs)) => self.match_template_in(pointees, mine, theirs, binds, subst),
                _ => other == actual,
            },
            other => other == actual,
        }
    }

    /// The element half of [`Self::match_template_in`] for a container whose
    /// element is an [`ElemTy`] rather than a type — an array, a vector, an
    /// option: a parameter binds the subject's element, and a written element
    /// meets only itself.
    fn match_template_elem(&self, template: ElemTy, actual: ElemTy, binds: &mut [Option<Ty>]) -> bool {
        let ElemTy::Param(index) = template else {
            return template == actual;
        };
        let Some(actual) = actual.inline_ty() else { return false };
        match binds.get(index as usize).copied().flatten() {
            Some(bound) => bound == actual,
            None => match binds.get_mut(index as usize) {
                Some(slot) => {
                    *slot = Some(actual);
                    true
                }
                None => false,
            },
        }
    }

    /// Whether two impl self types can describe the same type: a parameter on
    /// either side matches anything, which is what makes `Wrap<T>` and `Wrap<i64>`
    /// an overlap while `Wrap<i64>` and `Wrap<bool>` are not.
    pub fn overlaps(&self, store: &Store, one: Ty, other: Ty) -> bool {
        self.overlaps_with(store, one, &[], other, &[])
    }

    /// The trait arguments an `impl` header wrote that this build could not name,
    /// rendered in the order written: `None` when every argument was read.
    pub fn written_open_args(&self, def: DefId) -> Option<&[String]> {
        self.open_impl_args.iter().find(|(impl_def, _)| *impl_def == def).map(|(_, args)| args.as_slice())
    }

    /// Whether two impls of one trait can name the same type arguments. A
    /// parameter on either side is whatever its own bounds admit; two closed
    /// arguments meet only when they are the same type.
    pub fn trait_args_meet(
        &self,
        store: &Store,
        one: &[Ty],
        one_params: &[GenericParam],
        other: &[Ty],
        other_params: &[GenericParam],
    ) -> bool {
        one.len() == other.len()
            && one.iter().zip(other.iter()).all(|(left, right)| match (left, right) {
                (Ty::Param(index), Ty::Param(_)) => one_params.get(*index as usize).is_some(),
                (Ty::Param(index), closed) => match one_params.get(*index as usize) {
                    Some(param) => self.param_covers(store, param, *closed),
                    None => true,
                },
                (closed, Ty::Param(index)) => match other_params.get(*index as usize) {
                    Some(param) => self.param_covers(store, param, *closed),
                    None => true,
                },
                (left, right) => left == right,
            })
    }

    /// Whether two impl headers can describe the same type. Either direction is
    /// enough — `Wrap<T>` overlaps `Wrap<i64>` because the parameter matches — but
    /// only where the reading header's own bounds can hold for the arguments the
    /// match gave it: `impl<T: Show> Show for Wrap<T>` overlaps `Wrap<A>` when
    /// `A: Show`, and does not overlap `Wrap<i64>` at all, since no `i64: Show`
    /// exists in this crate and one cannot appear: that is rustc's coherence, and
    /// it is why `impl<T: Show> Show for Wrap<T>` beside
    /// `impl Show for Wrap<i64>` is accepted by both compilers while the same pair
    /// with a `Show`-implementing `A` is E0119 in both.
    pub fn overlaps_with(
        &self,
        store: &Store,
        one: Ty,
        one_params: &[GenericParam],
        other: Ty,
        other_params: &[GenericParam],
    ) -> bool {
        self.overlaps_direction(store, one, one_params, other) || self.overlaps_direction(store, other, other_params, one)
    }

    /// Whether a blanket impl for one parameter reaches `other`: two parameters
    /// always share a subject, a closed type only when it is what the bound asks.
    fn param_covers(&self, store: &Store, mine: &GenericParam, other: Ty) -> bool {
        if matches!(other, Ty::Param(_)) {
            return true;
        }
        if !mine.markers.is_empty() && !self.markers_hold(store, &mine.markers, other) {
            return false;
        }
        let arg = self.representative_arg(other);
        if !self.is_closed(arg) {
            return true;
        }
        self.param_bounds(mine)
            .into_iter()
            .all(|(bound, bound_args)| self.bound_holds_in(store, arg, bound, bound_args, &[]))
    }

    fn overlaps_direction(&self, store: &Store, template: Ty, params: &[GenericParam], other: Ty) -> bool {
        // A template that is the parameter itself covers whatever its bounds admit:
        // `impl<T: Copy> Show for T` reaches every `Copy` type and no other, which is
        // a question about the other impl's type, not about a match against it.
        if let Ty::Param(index) = template {
            let Some(mine) = params.get(index as usize) else { return false };
            return self.param_covers(store, mine, other);
        }
        // The other way round the bounded side is the one that decides; leaving it
        // here would refuse a pair only the blanket impl can tell apart.
        if matches!(other, Ty::Param(_)) {
            return false;
        }
        let Some((def, _)) = self.shape(template) else {
            // A primitive has no arguments to bind: two impls for it overlap when
            // they are the same type. A container with an open element is the
            // exception — `[T; 2]`, `Vec<T>`, `Option<T>` — because the element
            // binds its parameter the way an ADT's argument does, so the pair is
            // judged by the same match the call site uses and then by the
            // parameter's bounds.
            if !matches!(template, Ty::Array { elem, .. } | Ty::Vec { elem } | Ty::Option { elem } if elem.is_open()) {
                return template == other;
            }
            let mut binds: Vec<Option<Ty>> = vec![None; params.len()];
            if !self.match_template(&store.pointees, template, other, &mut binds) {
                return false;
            }
            let args: Vec<Ty> = binds.iter().map(|slot| slot.unwrap_or(Ty::Unit)).collect();
            return self.bounds_hold(store, params, &args);
        };
        let mut binds: Vec<Option<Ty>> = vec![None; self.params(def).len().max(params.len())];
        if !self.match_template(&store.pointees, template, other, &mut binds) {
            return false;
        }
        let args: Vec<Ty> = binds.iter().map(|slot| slot.unwrap_or(Ty::Unit)).collect();
        self.bounds_hold(store, params, &args)
    }

    /// The bounds an instantiation breaks: `(argument, trait)` for every parameter
    /// of `template` whose argument is a concrete type that does not satisfy one of
    /// its bounds. A template instantiated with parameters of its own (a signature
    /// inside another template) has nothing to check yet, and says so by checking
    /// nothing.
    pub fn broken_bounds(&self, store: &Store, template: DefId, args: &[Ty]) -> Vec<(Ty, DefId, Vec<Ty>)> {
        let mut broken = Vec::new();
        for (param, arg) in self.params(template).iter().zip(args.iter()) {
            if !self.is_closed(*arg) {
                continue;
            }
            for (bound, bound_args) in self.param_bounds(param) {
                // A higher-ranked bound is broken by an impl that holds for one
                // lifetime even where the erased obligation itself is answered:
                // `for<'a> Tr<'a>` and `impl Tr<'static> for X` are one row here,
                // and asking only the erased question would accept the promise
                // the source did not make.
                let rank_broken = param.higher_ranked.contains(&bound) && !self.higher_ranked_holds(*arg, bound);
                if rank_broken || !self.bound_holds_in_with(store, *arg, bound, bound_args, args) {
                    broken.push((*arg, bound, bound_args.to_vec()));
                }
            }
        }
        broken
    }

    /// The associated-type bindings an instantiation breaks. `I: IntoIterator<Item =
    /// Comparator>` asks the instantiation's `Item` to be `Comparator`, and the impl
    /// the instantiation names is the one that answers; `None` in the found slot
    /// means nothing here binds the name at all, which a refusal says outright
    /// instead of calling it a mismatch.
    pub fn broken_assoc_bounds(
        &mut self,
        store: &mut Store,
        params: &[GenericParam],
        args: &[Ty],
    ) -> Vec<(Ty, DefId, String, Ty, Option<Ty>)> {
        let mut broken = Vec::new();
        for (param, arg) in params.iter().zip(args.iter()) {
            self.broken_assoc_of(store, *arg, &param.assoc, args, &mut broken);
            // A clause whose *subject* is a projection pins the name the same way:
            // `where I::Item: Pair<Key = u8>` asks the binding of the type the
            // instantiation's `Item` is, so it is judged here rather than in a
            // second function. The subject settles under the same arguments the
            // parameter's own `Item = …` does.
            for predicate in &param.subject {
                if predicate.assoc.is_empty() {
                    continue;
                }
                let Some(subject) = self.subst_ty(store, predicate.ty, args) else { continue };
                self.broken_assoc_of(store, subject, &predicate.assoc, args, &mut broken);
            }
        }
        broken
    }

    /// One carrier's bindings, judged against the type that answers them: the
    /// instantiation's argument for a parameter's own clause, the substituted
    /// subject for a `where I::Item: …` one.
    fn broken_assoc_of(
        &mut self,
        store: &mut Store,
        carrier: Ty,
        bindings: &[AssocBound],
        args: &[Ty],
        broken: &mut Vec<(Ty, DefId, String, Ty, Option<Ty>)>,
    ) {
        // A type that is still a parameter or a variable has no answer yet;
        // everything else — a `Vec<T>` included, which `is_closed` does not read —
        // is judged, because a builtin container's item is known.
        let open = matches!(
            self.representative_arg(carrier),
            Ty::Param(_) | Ty::GenVar(_) | Ty::Assoc(_) | Ty::IntVar(_) | Ty::FloatVar(_)
        );
        if bindings.is_empty() || open {
            return;
        }
        for binding in bindings {
            // The carrier is asked as written first: `where &'a Bag:
            // IntoIterator<Item = u32>` is a question about the reference, and the
            // impl written for it is the one that binds the item. The erased
            // carrier below is the older reading of the same bound.
            let found = self
                .assoc_unique(store, carrier, binding.trait_def, &binding.name)
                .or_else(|| self.assoc_unique(store, self.representative_arg(carrier), binding.trait_def, &binding.name));
            // The binding's type is written in the template's own parameter space
            // (`Item = T`): judged under the instantiation's arguments, not as
            // spelled.
            let want = self.subst_shape(store, binding.ty, args);
            let same = found.is_some_and(|found| self.representative_arg(found) == self.representative_arg(want));
            // One break, one diagnostic: the same instantiation is reached from the
            // call and from the type it names.
            let key = (carrier, binding.trait_def, binding.name.clone());
            if !same && self.reported_assoc.as_ref() != Some(&key) {
                broken.push((carrier, binding.trait_def, binding.name.clone(), want, found));
            }
        }
    }

    /// The `where` predicates whose subject names none of the item's parameters,
    /// judged: `where i64: Show` is settled by the declaration, so rustc refuses a
    /// failing one whether or not anything calls the item. This runs after
    /// registration because both halves of the question need it — the impls that
    /// answer `i64: Show`, and the binding that turns `<W as Items>::Item` into the
    /// `u8` its `impl` wrote. Answers whether every carried predicate holds.
    pub fn check_closed_subjects(&mut self, store: &mut Store, diags: &mut Diags) -> bool {
        let mut ok = true;
        for predicate in std::mem::take(&mut self.closed_subjects) {
            // A projection settles here or not at all: if nothing binds it, the
            // clause is about a type this build cannot name, which is refused by
            // name rather than judged as an open type.
            let ty = match predicate.ty {
                Ty::Assoc(_) | Ty::AssocRef { .. } => self.subst_ty(store, predicate.ty, &[]).unwrap_or(predicate.ty),
                other => other,
            };
            if !subject_settled(self, ty) {
                refusal(diags, predicate.span, &format!("a `where` clause on `{}`, whose type this build cannot settle", self.ty_name(ty)));
                ok = false;
                continue;
            }
            for (bound, bound_args) in Self::bounds_written(&predicate.bounds, &predicate.applied) {
                if self.bound_holds_in(store, ty, bound, bound_args, &[]) {
                    continue;
                }
                let wanted = self.bound_name(bound, bound_args, &[]);
                diags.error(
                    Code::TRAIT_NOT_IMPLEMENTED,
                    predicate.span,
                    format!("the trait bound `{}: {wanted}` is not satisfied", self.ty_name(ty)),
                );
                ok = false;
            }
            // `where <W as Items>::Item: Pair<Key = u8>`: a subject with no
            // parameter is settled here, so the binding its clause pins is settled
            // here too. Answered by the impl that binds the name, and rustc's
            // `E0271` when the two disagree — the same question the open subject
            // asks at each call, judged at the one place this subject exists.
            for binding in &predicate.assoc {
                let found = self.assoc_unique(store, ty, binding.trait_def, &binding.name);
                let Some(found) = found else { continue };
                if self.representative_arg(found) == self.representative_arg(binding.ty) {
                    continue;
                }
                diags.error(
                    Code::ASSOC_TYPE_MISMATCH,
                    predicate.span,
                    format!(
                        "the trait bound `{}: {}` is not satisfied: the associated type `{}` is `{}`, not `{}`",
                        self.ty_name(ty),
                        self.trait_name(store, binding.trait_def),
                        binding.name,
                        self.ty_name(found),
                        self.ty_name(binding.ty)
                    ),
                );
                ok = false;
            }
        }
        ok
    }

    /// The `where` predicates an instantiation breaks whose subject is a type
    /// built from a parameter: `where &'a T: IntoIterator` asks the reference the
    /// instantiation names to be an iterator, and `where I::Item: Pair` asks its
    /// item. Each is judged under the argument list the same way a bound on the
    /// parameter is, and a subject that is still open — an argument that is itself
    /// a parameter — says nothing decidable yet and is left alone.
    pub fn broken_subject_bounds(
        &mut self,
        store: &mut Store,
        params: &[GenericParam],
        args: &[Ty],
    ) -> Vec<(Ty, DefId, Vec<Ty>)> {
        let mut broken = Vec::new();
        for param in params {
            for predicate in &param.subject {
                let Some(subject) = self.subst_ty(store, predicate.ty, args) else { continue };
                if !subject_settled(self, subject) {
                    continue;
                }
                for (bound, bound_args) in Self::bounds_written(&predicate.bounds, &predicate.applied) {
                    if !self.bound_holds_in(store, subject, bound, bound_args, args) {
                        broken.push((subject, bound, bound_args.to_vec()));
                    }
                }
            }
        }
        broken
    }

    /// The template a name's def is, for a method table lookup.
    pub fn template_of(&self, def: DefId) -> DefId {
        self.instance(def).map(|row| row.template).unwrap_or(def)
    }

    /// Substitute one type under an instantiation: a parameter becomes its
    /// argument, and an instantiated type's arguments are substituted and the
    /// type re-instantiated, which is what turns `Pair<T>` into `Pair<i32>`.
    pub fn subst_ty(&mut self, store: &mut Store, ty: Ty, args: &[Ty]) -> Option<Ty> {
        // As in `subst_shape`: a projection is normalised first, because its self
        // type may be concrete with nothing left to substitute.
        match ty {
            Ty::Assoc(id) => {
                let row = self.projection_row(id)?;
                let self_ty = self.subst_shape(store, row.self_ty, args);
                return self.normalise_assoc(store, row, self_ty);
            }
            Ty::AssocRef { assoc, mutable } => {
                let row = self.projection_row(assoc)?;
                let self_ty = self.subst_shape(store, row.self_ty, args);
                return match self.normalise_assoc(store, row, self_ty)? {
                    Ty::Adt(def) => Some(Ty::Ref { def, mutable }),
                    Ty::App(app) => Some(Ty::AppRef { app, mutable }),
                    Ty::Assoc(id) => Some(Ty::AssocRef { assoc: id, mutable }),
                    Ty::Param(index) => Some(Ty::ParamRef { index, mutable }),
                    // `type Buffer = i64` with a `&mut T::Buffer` parameter: the
                    // reference is to the number the binding named, which is what
                    // `&u8` is everywhere else.
                    other => match ElemTy::of(store, other) {
                        Some(elem) if !elem.is_open() && !elem.owns_a_block() => Some(Ty::PrimRef { elem, mutable }),
                        // A binding that is not a reference's pointee makes this
                        // instantiation impossible rather than silently wrong.
                        _ => None,
                    },
                };
            }
            // A settled opaque stands for its concrete type under every
            // substitution; an unsettled one stays opaque (its owner is
            // non-generic, so no argument could change it either way).
            Ty::Opaque(id) => {
                let settled = self.opaques.get(id as usize).and_then(|info| info.settled);
                return match settled {
                    Some(ty) => self.subst_ty(store, ty, args),
                    None => Some(Ty::Opaque(id)),
                };
            }
            _ => {}
        }
        if args.is_empty() {
            return Some(ty);
        }
        match ty {
            Ty::Param(index) => args.get(index as usize).copied(),
            // A const parameter's value is the argument at its slot, and an array
            // whose length is still a parameter becomes a concrete array once the
            // value arrives: this is the one place a length becomes a number.
            Ty::ConstParam(index) => args.get(index as usize).copied(),
            Ty::ArrayParam { elem, param } => match args.get(param as usize).copied() {
                Some(Ty::Const(len)) => Some(Ty::Array { elem, len }),
                Some(Ty::ConstParam(index)) => Some(Ty::ArrayParam { elem, param: index }),
                _ => Some(ty),
            },
            Ty::Adt(def) => {
                let row = self.instance(def).cloned();
                match row {
                    Some(row) => {
                        let mapped = self.subst_all(store, &row.args, args)?;
                        self.instantiate(store, row.template, &mapped).map(Ty::Adt)
                    }
                    None => Some(ty),
                }
            }
            Ty::Ref { def, mutable } => match self.instance(def).cloned() {
                Some(row) => {
                    let mapped = self.subst_all(store, &row.args, args)?;
                    self.instantiate(store, row.template, &mapped).map(|def| Ty::Ref { def, mutable })
                }
                None => Some(ty),
            },
            // An open application substitutes its arguments and re-interns: a
            // generic method's return type is `Option<__ptr<T>>` in the template, and
            // the row that survives instantiation is `Option<__ptr<Config>>`.
            Ty::App(id) => {
                let (def, open) = self.apps.get(id as usize)?.clone();
                let open: Vec<Ty> = open.to_vec();
                let mapped = self.subst_all(store, &open, args)?;
                Some(self.app(def, mapped))
            }
            Ty::AppRef { app, mutable } => {
                let (def, open) = self.apps.get(app as usize)?.clone();
                let open: Vec<Ty> = open.to_vec();
                let mapped = self.subst_all(store, &open, args)?;
                match self.app(def, mapped) {
                    Ty::App(id) => Some(Ty::AppRef { app: id, mutable }),
                    Ty::Adt(def) => Some(Ty::Ref { def, mutable }),
                    other => Some(other),
                }
            }
            // An address is of its pointee: `__ptr<T>` under an instantiation is the
            // address of the argument, which is what turns `Arc<T>`'s one word into
            // a word pointing at a `Point`.
            Ty::Ptr(pointee) | Ty::Box(pointee) => {
                let target = *store.pointees.get(pointee as usize)?;
                let mapped = self.subst_ty(store, target, args)?;
                Some(match ty {
                    Ty::Ptr(_) => Ty::Ptr(store.intern_pointee(mapped)),
                    _ => Ty::Box(store.intern_pointee(mapped)),
                })
            }
            // A reference to an array whose element is a parameter: `fn f<T>(a:
            // &[T; 3])` points at an array the length and the element are the whole
            // of, and without the substitution the callee's body read its own
            // template's `T` in a program the call had settled — so a bound on the
            // element (`T: Show`, and `a[0].show()`) had no receiver to reach.
            //
            // A reference to a *container* is deliberately not substituted here.
            // Its element stays open in the body, which is what keeps a read that
            // moves an element out of it (`v[0]` where `v: &Vec<T>`) rustc's
            // `E0507` instead of a copy this build would emit for an element it
            // cannot know is `Copy` — the refusal `index_move_out_of_open_element`
            // pins.
            Ty::RefTo { pointee, mutable } => match store.pointee_of(pointee) {
                // A reference to an array whose element is a parameter, and one to a
                // box: both point at a value the row *is* — an array's element is
                // inline, a box's pointee is the type the box holds — so the row
                // substitutes and the body sees the argument the call named. A box
                // is how `impl<T: Trait> Trait for Box<T>` is written
                // (`(**self).method()` with `self: &Box<T>`), and left open the
                // call reports no method for `{type parameter}` at an instantiation
                // that settled it.
                //
                // A reference to a *container* is deliberately not substituted
                // here. Its element stays open in the body, which is what keeps a
                // read that moves an element out of it (`v[0]` where `v: &Vec<T>`)
                // rustc's `E0507` instead of a copy this build would emit for an
                // element it cannot know is `Copy` — the refusal
                // `index_move_out_of_open_element` pins.
                Some(row @ (Ty::Array { elem: ElemTy::Param(_), .. } | Ty::Box(_) | Ty::Param(_) | Ty::Option { elem: ElemTy::Param(_) })) => {
                    let mapped = self.subst_ty(store, row, args)?;
                    Some(Ty::RefTo { pointee: store.intern_pointee(mapped), mutable })
                }
                _ => Some(ty),
            },
            // A reference to a parameter is the reference its argument names — and
            // an argument this build has no reference to (a slice, a `str`) is not
            // a reference at all, which is what makes the instantiation impossible
            // rather than silently wrong.
            //
            // A number and a `bool` *are* referenceable here, as [`Ty::PrimRef`]:
            // `mem::swap(&mut x, &mut y)` instantiates at `u64` and the call is a
            // load and a store of that scalar, so dropping this case made every
            // `&mut T` generic item unusable for the type a program is most likely
            // to pass it.
            // `&U` at `U = String` or `U = Vec<u8>`: the reference is the `RefTo`
            // row a written `&String` resolves to, which is what `register_impl`
            // already builds for a `&self` receiver on a builtin. It used to answer
            // `None` — the instantiation failed and the caller reported a definition
            // that "is not a function or a type this build instantiates" about a
            // call the program wrote correctly.
            Ty::ParamRef { index, mutable } => {
                let arg = args.get(index as usize).copied()?;
                referenced(store, arg, mutable)
            },
            // `fn(T) -> T` under an instantiation is a different signature, so it
            // is substituted inside and interned as its own row. A closure and a
            // function item are concrete: an instantiation never renames one.
            Ty::FnPtr(id) => {
                let sig = store.fn_ptrs.get(id as usize)?.clone();
                let mut mapped = FnSig { unsafety: sig.unsafety, params: Vec::with_capacity(sig.params.len()), ret: Ty::Unit };
                for param in &sig.params {
                    mapped.params.push(self.subst_ty(store, *param, args)?);
                }
                mapped.ret = self.subst_ty(store, sig.ret, args)?;
                Some(Ty::FnPtr(store.intern_fn_ptr(mapped)))
            }
            // An option substitutes its payload: `Option<Self::Item>` under
            // an instantiation is the option of the binding, and a binding
            // that is a reference makes it the `OptRef` shape (`&OsStr` has
            // no element type). A vector's, a slice's and an array's elements are
            // substituted by the arms below.
            Ty::Option { elem } => {
                // An option of a trait object is its own substitution: the
                // `ElemTy::Dyn` row carries the object's `AutoTraits`, and
                // `elem.ty(store)` cannot return them, so re-deriving the element
                // from the type alone dropped them and the substitution answered
                // `None`. That made the instantiation of `Error::source` — the one
                // method in the surface returning `Option<&dyn Error>` —
                // impossible, and every `Box<dyn Error>` coercion in its crate
                // report a definition "that is not a function or a type this build
                // instantiates".
                if matches!(elem, ElemTy::Dyn { .. }) {
                    return Some(ty);
                }
                let inner = self.subst_ty(store, elem.ty(store), args)?;
                match inner {
                    Ty::Ref { def, mutable } => Some(Ty::OptRef { elem: ElemTy::Adt(def), mutable, raw: false }),
                    Ty::PrimRef { elem, mutable } => Some(Ty::OptRef { elem, mutable, raw: false }),
                    Ty::RawPtr { elem, mutable } => Some(Ty::OptRef { elem, mutable, raw: true }),
                    Ty::Assoc(id) => Some(Ty::Option { elem: ElemTy::Assoc(id) }),
                    other => ElemTy::of(store, other).map(|elem| Ty::Option { elem }),
                }
            }
            // A container whose element is a parameter: `fn take<T>(v: Vec<T>)`,
            // `fn first<T>(s: &[T])` and `fn span<T>(a: [T; 3])` all name one, so
            // the element substitutes like any other parameter position and the
            // container is rebuilt at the argument's element. Without this a call
            // to any of them was `E0308` against a type the program never wrote —
            // `expected `Vec<{type parameter}>, found `Vec<u8>`` — which is a wall
            // wearing a type error's code.
            Ty::Vec { elem: ElemTy::Param(index) } => {
                let arg = self.subst_ty(store, Ty::Param(index), args)?;
                ElemTy::of(store, arg).map(|elem| Ty::Vec { elem })
            }
            Ty::Vec { elem: ElemTy::Assoc(index) } => {
                let arg = self.subst_ty(store, Ty::Assoc(index), args)?;
                ElemTy::of(store, arg).map(|elem| Ty::Vec { elem })
            }
            Ty::Slice { elem: ElemTy::Param(index), mutable } => {
                let arg = self.subst_ty(store, Ty::Param(index), args)?;
                ElemTy::of(store, arg).map(|elem| Ty::Slice { elem, mutable })
            }
            Ty::Slice { elem: ElemTy::Assoc(index), mutable } => {
                let arg = self.subst_ty(store, Ty::Assoc(index), args)?;
                ElemTy::of(store, arg).map(|elem| Ty::Slice { elem, mutable })
            }
            Ty::Array { elem: ElemTy::Param(index), len } => {
                let arg = self.subst_ty(store, Ty::Param(index), args)?;
                ElemTy::of(store, arg).map(|elem| Ty::Array { elem, len })
            }
            Ty::Array { elem: ElemTy::Assoc(index), len } => {
                let arg = self.subst_ty(store, Ty::Assoc(index), args)?;
                ElemTy::of(store, arg).map(|elem| Ty::Array { elem, len })
            }
            // `Option<__ptr<T>>` is an `OptRef` whose pointee is the parameter:
            // instantiating the item substitutes the argument into the pointee
            // the same way, so a settled option-of-address names a settled type.
            Ty::OptRef { elem: ElemTy::Param(index), mutable, raw } => match self.subst_ty(store, Ty::Param(index), args)? {
                Ty::Adt(def) => Some(Ty::OptRef { elem: ElemTy::Adt(def), mutable, raw }),
                Ty::Assoc(id) => Some(Ty::OptRef { elem: ElemTy::Assoc(id), mutable, raw }),
                Ty::Param(index) => Some(Ty::OptRef { elem: ElemTy::Param(index), mutable, raw }),
                other => ElemTy::of(store, other).map(|elem| Ty::OptRef { elem, mutable, raw }),
            },
            // A reference to an element that is a tuple or an instance carries the
            // parameter its element names, exactly as the shape walk does it:
            // `&(T, u8)` at `T = i64` is `&(i64, u8)`. Without this, an
            // *instantiation's* parameter type kept the template's `T`, so a
            // clone's field read through the reference answered the wrong tuple.
            Ty::PrimRef { elem, mutable } => Some(Ty::PrimRef { elem: self.subst_elem(store, elem, args), mutable }),
            // A tuple substitutes element by element and re-interns, so
            // `fn first<T>(p: (T, u8)) -> T` is one signature per `T`.
            // A container whose payload is an `ElemTy`, the same four shapes the
            // call-shape walk now substitutes: a *declared* `Vec<T>` left `T` in
            // place, so `fn vec_len<T>(xs: Vec<T>)` instantiated at `Vec<i64>` held
            // the callee's own parameter in its body and reached codegen open.
            Ty::Vec { elem } => Some(Ty::Vec { elem: self.subst_elem(store, elem, args) }),
            Ty::Array { elem, len } => Some(Ty::Array { elem: self.subst_elem(store, elem, args), len }),
            Ty::Slice { elem, mutable } => Some(Ty::Slice { elem: self.subst_elem(store, elem, args), mutable }),
            // `Box<[T]>` over a parameter: the block's address beside its length,
            // at the element the instantiation names.
            Ty::BoxSlice { elem } => Some(Ty::BoxSlice { elem: self.subst_elem(store, elem, args) }),
            Ty::RawPtr { elem, mutable } => Some(Ty::RawPtr { elem: self.subst_elem(store, elem, args), mutable }),
            Ty::Tuple(index) => {
                let elements = store.tuple_of(index)?.to_vec();
                let mapped = self.subst_all(store, &elements, args)?;
                Some(Ty::Tuple(store.intern_tuple(&mapped)))
            }
            other => Some(other),
        }
    }

    fn subst_all(&mut self, store: &mut Store, types: &[Ty], args: &[Ty]) -> Option<Vec<Ty>> {
        let mut out = Vec::with_capacity(types.len());
        for ty in types {
            out.push(self.subst_ty(store, *ty, args)?);
        }
        Some(out)
    }

    /// Whether a parameter can be the source of the reference a function returns.
    ///
    /// A `&T` parameter supplies a `&T` return and a `&mut T` parameter supplies
    /// either, because a `&mut` reborrows as a shared one; never the other way,
    /// since handing out a `&mut` through a shared reference is what rustc's E0596
    /// refuses. The returned pointee has to be reachable from the parameter's: the
    /// same type parameter, the same named type, or — `fn get<T>(s: &mut S<T>) ->
    /// &mut T` — a parameter the borrowed pointee's arguments name. This build
    /// checks no lifetimes, so this is the whole of the proof registration can
    /// make; where the borrow actually comes from is the body's check.
    pub fn borrow_source(&self, store: &Store, param: Ty, ret: Ty) -> bool {
        match (param, ret) {
            (Ty::ParamRef { index: from, mutable: from_mut }, Ty::ParamRef { index: to, mutable: to_mut }) => {
                from == to && (from_mut || !to_mut)
            }
            (Ty::Ref { def: from, mutable: from_mut }, Ty::Ref { def: to, mutable: to_mut }) => {
                from == to && (from_mut || !to_mut)
            }
            (Ty::AppRef { app, mutable: from_mut }, Ty::ParamRef { index, mutable: to_mut }) => {
                (from_mut || !to_mut) && self.app_mentions(store, app, index)
            }
            (Ty::Ref { def, mutable: from_mut }, Ty::ParamRef { index, mutable: to_mut }) => {
                (from_mut || !to_mut)
                    && self.instance(def).is_some_and(|row| {
                        row.args.iter().any(|arg| mentions_param(store, self, *arg, index, 0))
                    })
            }
            // A slice is a reference with a length: a `&[T]` parameter supplies a
            // `&[T]` return of the same element, and a `&mut [T]` either, but a
            // `&[T]` never supplies a `&mut [T]` (`fn first(b: &[u8]) -> &mut [u8]`
            // is rustc's E0596).
            (Ty::Slice { elem: from, mutable: from_mut }, Ty::Slice { elem: to, mutable: to_mut }) => {
                from == to && (from_mut || !to_mut)
            }
            // A container's shared borrow supplies a slice of its own element:
            // `impl Borrow<[u8]> for Vec<u8>`'s `fn borrow(&self) -> &[u8]` views
            // the vector's buffer, which is what `&self[..]` in that body reads,
            // and it is the same source rule read one container out. The element
            // is the container's own, and the view is shared unless the receiver
            // is a `&mut` — rustc's `&mut self` may hand out either.
            (Ty::RefTo { pointee, mutable: from_mut }, Ty::Slice { elem: to, mutable: to_mut }) => {
                (from_mut || !to_mut)
                    && match store.pointee_of(pointee) {
                        Some(Ty::Vec { elem }) => elem == to,
                        // A boxed slice behind a reference supplies a slice of its
                        // own element, the same way a vector does: `fn view(b: &Box<[u8]>)
                        // -> &[u8]` and the `as_slice(&self)` an owning variant writes
                        // both read the block the box owns.
                        Some(Ty::BoxSlice { elem }) => elem == to,
                        _ => false,
                    }
            }
            _ => false,
        }
    }

    /// Whether an open application's arguments name a type parameter.
    fn app_mentions(&self, store: &Store, app: u32, index: u32) -> bool {
        self.apps
            .get(app as usize)
            .is_some_and(|(_, args)| args.iter().any(|arg| mentions_param(store, self, *arg, index, 0)))
    }

    /// Expand a use of the type alias `def` applied to `written` arguments. The
    /// trailing positions the use left out take the parameters' declared defaults
    /// — `type Result<T, E = Error> = core::result::Result<T, E>;` written as
    /// `Result<T>` means `Result<T, Error>` — and the completed list is
    /// substituted into the template the declaration built.
    ///
    /// A position with no default has to be written: too many arguments or too
    /// few is rustc's E0107. A default the declaration wrote but this build
    /// could not read into a type is refused by name too, rather than filled with
    /// a type nobody wrote.
    pub fn alias_ty(
        &mut self,
        store: &mut Store,
        def: DefId,
        written: &[Ty],
        name: &str,
        span: Span,
        diags: &mut Diags,
    ) -> Option<Ty> {
        let params = self.params(def).to_vec();
        let arity = params.len();
        // The positions a use must write are the ones before the first default:
        // the declaration refused a default that is not trailing, so every
        // position from here on declares one.
        let required = params.iter().position(|param| param.default.is_some()).unwrap_or(arity);
        if written.len() > arity || written.len() < required {
            let expected = if required == arity { arity.to_string() } else { format!("at least {required}") };
            diags.error(
                Code::GENERIC_ARGS,
                span,
                format!(
                    "wrong number of type arguments for type alias `{name}`: expected {expected}, found {}",
                    written.len()
                ),
            );
            return None;
        }
        let mut filled = written.to_vec();
        for slot in written.len()..arity {
            let Some(default) = params[slot].default else {
                diags.error(
                    Code::GENERIC_ARGS,
                    span,
                    format!(
                        "the default for the type alias parameter `{}` of `{name}` names no type this build can fill",
                        params[slot].name
                    ),
                );
                return None;
            };
            filled.push(self.subst_shape(store, default, &filled));
        }
        let row = *self.aliases.get(def)?;
        self.subst_ty(store, row.rhs, &filled)
    }

    /// Instantiate a template with concrete (or, for a template used inside
    /// another template, parameter-typed) arguments: one clone def, its signature
    /// or its fields substituted, and — for a function — a body waiting for the
    /// item pass.
    pub fn instantiate(&mut self, store: &mut Store, template: DefId, args: &[Ty]) -> Option<DefId> {
        // A def with no parameters is its own instantiation: instantiating it
        // again would clone a body for a tuple it does not have.
        if args.is_empty() || self.params(template).is_empty() {
            return Some(template);
        }
        if let Some(candidates) = self.clones.get(&template) {
            if let Some(&clone) = candidates.get(args) {
                return Some(clone);
            }
        }
        // A chain of instantiations has to end: `fn f<T>(x: T) { f(Wrap { v: x }) }`
        // asks for a new instantiation at every level, and there is no level that
        // is not asking for another. A template appearing again in its own chain is
        // that shape; a chain of distinct templates is not, however long.
        let repeats = self.chain.iter().filter(|seen| **seen == template).count();
        if repeats >= INSTANTIATION_REPEAT_LIMIT {
            self.recursion_limit = true;
            self.recursing = Some(template);
            return None;
        }
        if self.chain.len() >= INSTANTIATION_DEPTH_LIMIT {
            self.recursion_limit = true;
            return None;
        }
        // A type that contains itself with no indirection has no size. The layout
        // pass catches it for a declaration whose field names its own template; a
        // *generic* one names an instantiation of it, so the cycle is caught here,
        // where the instantiation is what is being built.
        if self.building.contains(&template) {
            self.infinite = Some(template);
            return None;
        }
        self.building.push(template);
        let mut chain = self.chain.clone();
        chain.push(template);
        let built = self.instantiate_uncached(store, template, args, chain);
        self.building.pop();
        let clone = built?;
        self.instances.push(InstRow { def: clone, template, args: args.to_vec().into_boxed_slice() });
        self.clones.entry(template).or_default().insert(args.to_vec().into_boxed_slice(), clone);
        // An instantiation of an intrinsic is the same primitive under a new def:
        // `Command::args` over an `IntoIterator` is checked once per element shape,
        // and the MIR builder has to find the instance in the table or it lowers the
        // call to the prelude's stub body — which is a `loop {}`.
        if let Some(code) = store.intrinsic_code(template) {
            store.intrinsics.push((clone, code));
        }
        Some(clone)
    }

    fn instantiate_uncached(&mut self, store: &mut Store, template: DefId, args: &[Ty], chain: Vec<DefId>) -> Option<DefId> {
        let row = store.defs.get(template as usize)?.clone();
        let clone = match row.kind {
            def_kind::FN | def_kind::METHOD => {
                let sig = self.sig(template)?.clone();
                let mut params = Vec::with_capacity(sig.params.len());
                for param in &sig.params {
                    params.push(self.subst_ty(store, *param, args)?);
                }
                let ret = self.subst_ty(store, sig.ret, args)?;
                let def = store.add_def(DefRow { sig: row.sig & !busty_store::def_sig::GENERICS, ..row });
                self.sigs.push(def, FnSig { unsafety: sig.unsafety, params, ret });
                // The instantiation's parameters are its template's, with the
                // bounds and bindings stripped: one row for the template, and the
                // clone def pointed at it, rather than a copy per instantiation.
                if !self.instance_params.contains_key(&template) {
                    let stripped: Vec<GenericParam> = self
                        .params(template)
                        .iter()
                        .map(|param| GenericParam { bounds: Vec::new(), markers: Vec::new(), assoc: Vec::new(), subject: Vec::new(), ..param.clone() })
                        .collect();
                    self.instance_params.insert(template, stripped);
                }
                self.instantiated_from.insert(def, template);
                self.pending.push(InstanceJob { def, template, args: args.to_vec(), chain });
                def
            }
            def_kind::STRUCT | def_kind::UNION | def_kind::ENUM => {
                let adt = self.adt(template)?.clone();
                let mut variants = Vec::with_capacity(adt.variants.len());
                for variant in &adt.variants {
                    let mut fields = Vec::with_capacity(variant.fields.len());
                    for field in &variant.fields {
                        let Some(ty) = self.subst_ty(store, field.ty, args) else {
                            let which = field.name.clone().unwrap_or_else(|| "0".to_owned());
                            self.unlaid_field = Some((template, which));
                            return None;
                        };
                        fields.push(FieldDef { ty, ..field.clone() });
                    }
                    variants.push(VariantDef { fields, ..variant.clone() });
                }
                // Every argument is settled here, so a field that still names a
                // projection is one nothing binds: laying it out would give it a
                // size of zero, which is a guess rather than a layout. The
                // template stays declared and the instantiation is refused where
                // it was asked for.
                let settled_args = args.iter().all(|arg| self.is_closed(*arg));
                let stuck = settled_args && variants.iter().any(|variant| variant.fields.iter().any(|field| names_projection(store, self, field.ty)));
                // A field or a signature that names a closed instantiation is
                // resolved in the declaration pass, before the impls that bind the
                // projection are read: the instantiation is built now and its
                // fields are substituted again once the bindings exist. A layout
                // would be a guess until then, so none is pushed for it.
                if stuck && self.impls_read {
                    self.stuck_projection = Some(template);
                    return None;
                }
                let def = store.add_def(DefRow { sig: 0, ..row });
                let adt = AdtDef { variants, ..adt };
                if stuck {
                    self.pending_layouts.push((def, template, args.to_vec()));
                } else {
                    self.layouts.push(def, layout_from_adt(&adt));
                }
                self.adts.push(def, adt);
                def
            }
            _ => return None,
        };
        Some(clone)
    }
}

/// One `dyn Trait + …` bound list, as the source wrote it. The refusal that names
/// the type quotes this rather than the object trait alone, so a reader compares
/// the whole type they wrote against the message.
fn dyn_spelling(path: &[String], bounds: &[DynBound]) -> String {
    let mut text = format!("dyn {}", path.join("::"));
    for bound in bounds {
        text.push_str(" + ");
        text.push_str(&bound.spelling());
    }
    text
}

/// The trait a `dyn Trait + …` names, with the bounds written beside it checked.
///
/// A lifetime bound (`+ 'a`, `+ 'static`) says how long the object lives, which
/// this build erases everywhere; an auto-trait bound (`+ Send`, `+ Sync`) asks for
/// nothing a vtable can answer, and every type this build names holds all three
/// (`AutoTraits`). So neither changes the object's shape: it is one trait's table
/// either way, and the markers are carried in the type's identity because rustc
/// tells those types apart. A second *trait* in that position asks the object to
/// carry that trait's methods too, which is a second vtable this build does not
/// build — refused by name, and naming the whole type, rather than dispatched
/// through the first trait's table alone.
fn dyn_object(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    path: &[String],
    bounds: &[DynBound],
    what: &str,
    span: Span,
    diags: &mut Diags,
) -> Option<(DefId, busty_store::AutoTraits)> {
    let mut markers = busty_store::AutoTraits::default();
    for bound in bounds {
        let DynBound::Trait(segments) = bound else { continue };
        match busty_store::AutoTraits::named(&segments.join("::")) {
            Some(named) => markers = markers.union(named),
            None => {
                diags.error(
                    Code::NON_AUTO_TRAIT_BOUND,
                    span,
                    format!(
                        "{what} is the type `{}`: only an auto trait (`Send`, `Sync`, `Unpin`) can stand beside the object's own, and this build's trait object carries one trait's vtable",
                        dyn_spelling(path, bounds)
                    ),
                );
                return None;
            }
        }
    }
    object_trait(store, res, module, path, what, span, diags).map(|def| (def, markers))
}

/// The object type a declaration's right-hand side names, when it writes `dyn
/// Trait` itself — `type Target = dyn StdError + Send + Sync;`. `Ok(None)` means
/// the source is not an object and the caller resolves it normally; `Err(())` is a
/// refusal already reported.
///
/// Three positions may name an unsized object with no value behind it: a free
/// alias's right-hand side, a trait's associated-type binding, and
/// `Deref::Target`. They all ask here, so the exception is written once — the
/// shape the `str` target already has, where `type Target = str;` is the one place
/// `str` names a type without a `&` in front of it.
fn object_type(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    src: &busty_syntax::TySrc,
    what: &str,
    span: Span,
    diags: &mut Diags,
) -> Result<Option<Ty>, ()> {
    let busty_syntax::TySrc::Dyn { path, bounds } = src else { return Ok(None) };
    match dyn_object(store, res, module, path, bounds, what, span, diags) {
        Some((def, markers)) => Ok(Some(Ty::DynPointee { def, markers })),
        None => Err(()),
    }
}

/// The trait a `dyn Trait` names, checked in the one place every spelling of a
/// trait object passes through: it must be a trait this build declares, and it
/// must be one a vtable can be built for.
#[allow(clippy::too_many_arguments)]
fn object_trait(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    segments: &[String],
    what: &str,
    span: Span,
    diags: &mut Diags,
) -> Option<DefId> {
    let def = match res.item_path(store, module, segments, false, Namespace::Type, span) {
        Ok(def) => def,
        Err(error) => {
            diags.error(error.code, span, format!("{}: {what}", error.message));
            return None;
        }
    };
    if res.trait_of(def).is_none() {
        diags.error(
            Code::TYPE_MISMATCH,
            span,
            format!("expected trait, found the type `{}`: {what}", segments.join("::")),
        );
        return None;
    }
    // `dyn Carrier`: a trait object's vtable is the trait's own methods at the
    // *declaration's* parameters, and this build has no row per instantiation, so
    // an object of a generic trait would carry the wrong method set. `dyn
    // Carrier<K>` is already refused when its argument list is read, and the bare
    // name is the same mistake from the other side: rustc's `E0107`.
    if res.trait_takes_args(def) {
        diags.error(
            Code::GENERIC_ARGS,
            span,
            format!("missing generics for trait `{}`, and a `dyn` object of a trait that takes type parameters is not built here", segments.join("::")),
        );
        return None;
    }
    if let Some((code, reason)) = res.object_safety_violation(store, def) {
        diags.error(
            code,
            span,
            format!("the trait `{}` cannot be made into an object: {reason}", segments.join("::")),
        );
        return None;
    }
    Some(def)
}

/// The type a box-shaped value points at, for a template that writes `Box<T>` and
/// a subject that is one of the five box shapes.
///
/// `Box<str>`, `Box<[T]>` and `Box<dyn Trait>` carry their pointee inline, so the
/// answer needs nothing but the type: the bare `str` (which is never a value and
/// has no other spelling, so the bound it answers — `str: Debug` — is read from the
/// text shapes rather than from a row), the slice view this build spells a `&[T]`
/// as, and the object type. `Box<T>` and `Box<unsized T>` name their pointee by a
/// row in the store's table, which is why `pointees` is an argument: a caller with
/// no store passes an empty slice and gets `None`, and the matcher then falls back
/// to comparing the two rows, which is what it did before this arm existed rather
/// than a wrong answer.
fn box_pointee(pointees: &[Ty], ty: Ty) -> Option<Ty> {
    match ty {
        Ty::Box(row) | Ty::BoxUnsized(row) => pointees.get(row as usize).copied(),
        Ty::BoxSlice { elem } => Some(Ty::Slice { elem, mutable: false }),
        Ty::BoxStr => Some(Ty::StrPointee),
        Ty::Dyn { def, markers, owned: true, .. } => Some(Ty::DynPointee { def, markers }),
        _ => None,
    }
}

/// The type a match should compare heads of: a reference is its pointee's type
/// for the purpose of `implements`, since `&self` is how a trait method is called.
fn ty_matched(res: &Resolution, ty: Ty) -> Ty {
    match ty {
        Ty::Ref { def, .. } => Ty::Adt(def),
        // A borrowed object matches the impl registered for the object, the same
        // way `&Pair` above matches an impl for `Pair`: `impl Display for dyn
        // Expected` is what a `&dyn Expected` value is formatted through. A
        // `Box<dyn Trait>` is left as itself, so that impl does not answer it.
        Ty::Dyn { def, owned: false, markers, .. } => Ty::DynPointee { def, markers },
        other => {
            let _ = res;
            other
        }
    }
}

impl Footprint for Resolution {
    fn resident_bytes(&self) -> u64 {
        busty_span::vec_capacity_bytes(&self.modules.modules)
            + self
                .modules
                .modules
                .iter()
                .map(|module| {
                    module.name.len() as u64
                        + busty_span::vec_capacity_bytes(&module.values)
                        + busty_span::vec_capacity_bytes(&module.types)
                        + busty_span::vec_capacity_bytes(&module.children)
                        + busty_span::vec_capacity_bytes(&module.imports)
                })
                .sum::<u64>()
            + busty_span::vec_capacity_bytes(&self.places)
            + busty_span::vec_capacity_bytes(&self.unspliced)
            + self.sigs.capacity_bytes()
            + self.sigs.iter().map(|(_, sig)| busty_span::vec_capacity_bytes(&sig.params)).sum::<u64>()
            + self.adts.capacity_bytes()
            + self
                .adts
                .iter()
                .map(|(_, adt)| {
                    busty_span::vec_capacity_bytes(&adt.variants)
                        + adt
                            .variants
                            .iter()
                            .map(|variant| {
                                busty_span::vec_capacity_bytes(&variant.fields) + variant.name.len() as u64
                            })
                            .sum::<u64>()
                })
                .sum::<u64>()
            + self.layouts.capacity_bytes()
            + self
                .layouts
                .iter()
                .map(|(_, layout)| {
                    busty_span::vec_capacity_bytes(&layout.variants)
                        + layout
                            .variants
                            .iter()
                            .map(|variant| busty_span::vec_capacity_bytes(&variant.fields))
                            .sum::<u64>()
                })
                .sum::<u64>()
            + self.methods.capacity_bytes()
            + self.methods.iter().map(|method| method.name.len() as u64).sum::<u64>()
            + busty_span::vec_capacity_bytes(&self.traits)
            + busty_span::vec_capacity_bytes(&self.impls)
            + self
                .impls_by_trait
                .values()
                .map(|positions| busty_span::vec_capacity_bytes(positions) + 16)
                .sum::<u64>()
            + self.impls_by_trait.capacity() as u64 * (std::mem::size_of::<(DefId, Vec<u32>)>() as u64 + 1)
            + self.impls_by_head.capacity() as u64 * (std::mem::size_of::<((DefId, Ty), Vec<u32>)>() as u64 + 1)
            + self
                .impls_by_head
                .values()
                .map(|positions| busty_span::vec_capacity_bytes(positions) + 16)
                .sum::<u64>()
            + self
                .blanket_impls
                .values()
                .map(|positions| busty_span::vec_capacity_bytes(positions) + 16)
                .sum::<u64>()
            + busty_span::vec_capacity_bytes(&self.inherent_impls)
            + busty_span::vec_capacity_bytes(&self.open_impl_args)
            + self
                .open_impl_args
                .iter()
                .map(|(_, args)| args.iter().map(|arg| arg.len() as u64).sum::<u64>())
                .sum::<u64>()
            + busty_span::vec_capacity_bytes(&self.consts)
            + busty_span::vec_capacity_bytes(&self.statics)
            + self.generics.capacity_bytes()
            + self.instances.capacity_bytes()
            + self.instantiated_from.capacity() as u64
                * (std::mem::size_of::<(DefId, DefId)>() as u64 + 1)
            + self.instance_params.capacity() as u64
                * (std::mem::size_of::<(DefId, Vec<GenericParam>)>() as u64 + 1)
            + self
                .instance_params
                .values()
                .map(|params| busty_span::vec_capacity_bytes(params) + 16)
                .sum::<u64>()
            + busty_span::vec_capacity_bytes(&self.pending)
    }
}

/// The `Option` a written payload type names: the tag-and-payload shape
/// `Some`/`None` build, or the tag-beside-address [`Ty::OptRef`] when the
/// payload is an address — `&T`, `*const T`, and the `__ptr<T>` the prelude
/// spells an address with — carrying which of those spellings it was.
/// `None` when the payload is a shape an option cannot hold.
///
/// A bare type parameter is a payload an option *does* hold, in a template:
/// `fn give<T>(x: T) -> Option<T>` is serde's generated `Some(value)` shape, and
/// [`ElemTy::Param`] is the element that stands for the argument. The slot is as
/// wide as the argument at the call — [`busty_store::size_of`] sizes it from the
/// element, so a template reads one word and an instantiation reads its own
/// width — and [`Resolution::subst_ty`] replaces the element before any body
/// reaches MIR, which is the same rule `Vec<T>` already follows.
pub fn option_payload(store: &mut Store, inner: Ty) -> Option<Ty> {
    match inner {
        Ty::Ref { def, mutable } => Some(Ty::OptRef { elem: ElemTy::Adt(def), mutable, raw: false }),
        Ty::PrimRef { elem, mutable } => Some(Ty::OptRef { elem, mutable, raw: false }),
        // `Option<&mut T>` where `T` is still a signature's parameter: a reference
        // is one word whatever it points at, so the payload is an address over the
        // parameter — the element row `Option<&__ptr<T>>` already carries, and
        // instantiation substitutes it. `Rc::get_mut` returns exactly this shape
        // from a template, so a signature is where it is written.
        Ty::ParamRef { index, mutable } => Some(Ty::OptRef { elem: ElemTy::Param(index), mutable, raw: false }),
        // `Option<__ptr<T>>`: the payload is an address, which is the one-word
        // shape `Ty::OptRef` is. The pointee's own type is what the reference
        // names, so a template keeps its parameter there and instantiation
        // substitutes it.
        Ty::Ptr(pointee) => match *store.pointees.get(pointee as usize)? {
            Ty::Adt(def) => Some(Ty::OptRef { elem: ElemTy::Adt(def), mutable: false, raw: false }),
            Ty::Param(index) => Some(Ty::OptRef { elem: ElemTy::Param(index), mutable: false, raw: false }),
            other => ElemTy::of(store, other).map(|elem| Ty::OptRef { elem, mutable: false, raw: false }),
        },
        // `Option<*const T>` / `Option<*mut T>`: a raw pointer is one word, the
        // shape `Ty::OptRef` already is, and every pointee this build lays out is
        // an element (`ElemTy::of`). The tag reads the same either way, so the row
        // is shared; `raw` is what keeps `*const u8` a raw pointer and not the
        // `&u8` beside it, which matters the moment a body reads the payload back
        // and calls a method on it — `memchr`'s `Finder::find` is
        // `Some(found.distance(hstart))` on a `*const u8`, and `distance` is a
        // method of a trait implemented for the pointer, not for the reference.
        Ty::RawPtr { elem, mutable } => Some(Ty::OptRef { elem, mutable, raw: true }),
        // `Option<&String>`, `Option<&Vec<T>>`: a reference to a builtin
        // container is `Ty::RefTo` — one word over a named pointee — and its
        // payload is that pointee read as an element. It is the shape
        // `Option::as_ref` answers and the one serde_derive writes as a return
        // type; an `Option<&Option<T>>` has no element row and is refused with
        // the rest.
        Ty::RefTo { pointee, mutable } => match *store.pointees.get(pointee as usize)? {
            Ty::Option { .. } => None,
            other => ElemTy::of(store, other).map(|elem| Ty::OptRef { elem, mutable, raw: false }),
        },
        // `Option<&dyn Trait>`, `Option<Box<dyn Trait + Send + Sync>>`: the payload
        // is the object's own two words beside the tag, so it is `Ty::Option` and
        // never the one-word `OptRef` a `Box`-shaped payload is. This is the shape
        // an error chain's `next` field holds.
        Ty::Dyn { def, mutable, owned, markers } => Some(Ty::Option { elem: ElemTy::Dyn { def, mutable, owned, markers } }),
        other => ElemTy::of(store, other).map(|elem| Ty::Option { elem }),
    }
}

/// Whether a shape reads a projection — `Self::Output`, `Self::Item`.
///
/// A projection is answered by the binding an instantiation supplies, and this
/// build answers it without regard to the trait's own arguments: `impl Add2<u8>`
/// and `impl Add2<i64>` both bind `Output`, and substituting `Self::Output` with
/// either one resolves to whichever row was read first. Comparing an impl against
/// that answer would refuse the impl that bound the other type, so a piece that
/// reads a projection is not compared at all.
fn mentions_projection(store: &Store, ty: Ty) -> bool {
    let elem = |elem: ElemTy| match elem {
        ElemTy::Assoc(_) => true,
        ElemTy::Adt(def) => mentions_projection(store, Ty::Adt(def)),
        ElemTy::Tuple(id) => store
            .tuples
            .get(id as usize)
            .is_some_and(|parts| parts.iter().any(|part| mentions_projection(store, *part))),
        // A nested option's row holds the option itself, whose own recursion
        // walks its payload.
        ElemTy::Option(id) => store.pointees.get(id as usize).is_some_and(|inner| mentions_projection(store, *inner)),
        _ => false,
    };
    match ty {
        Ty::Assoc(_) | Ty::AssocRef { .. } => true,
        Ty::Option { elem: inner } | Ty::Vec { elem: inner } => elem(inner),
        Ty::Slice { elem: inner, .. } | Ty::Array { elem: inner, .. } | Ty::OptRef { elem: inner, .. } => elem(inner),
        Ty::Tuple(id) => store
            .tuples
            .get(id as usize)
            .is_some_and(|parts| parts.iter().any(|part| mentions_projection(store, *part))),
        Ty::Ref { def, .. } => mentions_projection(store, Ty::Adt(def)),
        _ => false,
    }
}

/// Whether a shape names only types the trait's side and the impl's side spell the
/// same way: no parameter, no projection, no still-open application.
///
/// `Iterator::next`'s return is `Option<Self::Item>` on the trait and
/// `Option<u8>` in the impl, and the two are the same type only once the block's
/// `type Item` resolves — which this comparison does not do, so the piece is
/// skipped rather than refused on a spelling difference.
fn comparable_shape(store: &Store, res: &Resolution, ty: Ty) -> bool {
    let elem = |elem: ElemTy| match elem {
        ElemTy::Bool | ElemTy::Char | ElemTy::Int(_) | ElemTy::Float(_) | ElemTy::Str | ElemTy::String | ElemTy::Bytes => true,
        // `()` is one type however it is written, so two sides naming it are the
        // same shape.
        ElemTy::Unit => true,
        ElemTy::Adt(def) => comparable_shape(store, res, Ty::Adt(def)),
        ElemTy::Ref { def, mutable } => comparable_shape(store, res, Ty::Ref { def, mutable }),
        ElemTy::Tuple(id) => store
            .tuples
            .get(id as usize)
            .is_some_and(|parts| parts.iter().all(|part| comparable_shape(store, res, *part))),
        // `Option<Self::Item>` in a trait signature: the binding the impl supplies
        // is what makes it `Option<u8>`, and that selection is not done here.
        ElemTy::Assoc(_) | ElemTy::Param(_) | ElemTy::GenVar(_) | ElemTy::IntVar(_) | ElemTy::FloatVar(_) => false,
        // A container as an element: its row holds the inner element, which this
        // comparison does not read — the same rule the projection arm takes.
        ElemTy::Vec(_) => false,
        // A reference names its pointee in the row, and is comparable exactly when
        // that is — `&Self::Item` against `&u8` is the same question as
        // `Self::Item` against `u8`.
        ElemTy::RefTo(id) => store
            .pointees
            .get(id as usize)
            .is_some_and(|inner| comparable_shape(store, res, *inner)),
        // A nested option is comparable exactly when what it holds is: the row
        // names the inner option, whose payload is compared by the same walk.
        ElemTy::Option(id) => store
            .pointees
            .get(id as usize)
            .is_some_and(|inner| comparable_shape(store, res, *inner)),
        // A trait object names an object trait and nothing the two sides could
        // compare: every object of `dyn Tr` is that shape, so it compares as
        // itself.
        ElemTy::Dyn { .. } => true,
        // A function pointer is concrete whatever its signature, like a scalar:
        // both sides named the same address type or the impls differ.
        ElemTy::FnPtr(_) => true,
        // A raw pointer's row is the type itself, so the two sides compare as
        // spellings of one address type.
        ElemTy::RawPtr { pointee, .. } => store
            .pointees
            .get(pointee as usize)
            .is_some_and(|inner| comparable_shape(store, res, *inner)),
    };
    match ty {
        Ty::Param(_) | Ty::ParamRef { .. } | Ty::GenVar(_) | Ty::GenRef { .. } => false,
        Ty::App(_) | Ty::AppRef { .. } | Ty::Assoc(_) | Ty::AssocRef { .. } => false,
        Ty::Ref { def, .. } => res.shape(Ty::Adt(def)).map(|(_, args)| args.iter().all(|arg| comparable_shape(store, res, *arg))).unwrap_or(true),
        Ty::Option { elem: inner } | Ty::Vec { elem: inner } => elem(inner),
        Ty::Slice { elem: inner, .. } | Ty::Array { elem: inner, .. } | Ty::OptRef { elem: inner, .. } => elem(inner),
        Ty::Tuple(id) => store.tuples.get(id as usize).is_some_and(|parts| parts.iter().all(|part| comparable_shape(store, res, *part))),
        _ => res.is_closed(ty),
    }
}

/// The receiver a method asks for, in words, for a diagnostic that names what the
/// impl should have written: `self`, `&self` or `&mut self`.
fn receiver_word(kind: ReceiverKind) -> &'static str {
    match kind {
        ReceiverKind::Value => "self",
        ReceiverKind::Ref => "&self",
        ReceiverKind::MutRef => "&mut self",
    }
}

/// The macros expansion implements. A path that is not here is refused with
/// `BUSTY002` by name, never silently treated as an unresolved name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BuiltinMacro {
    Println,
}

pub fn builtin_macro(path: &[String]) -> Option<BuiltinMacro> {
    match path {
        [name] if name == "println" => Some(BuiltinMacro::Println),
        _ => None,
    }
}

fn noun_of(res: &Resolution, store: &Store, def: DefId) -> &'static str {
    match store.defs.get(def as usize).map(|row| row.kind) {
        Some(def_kind::FN) => "function",
        Some(def_kind::STRUCT) => "struct",
        Some(def_kind::UNION) => "union",
        Some(def_kind::ENUM) => "enum",
        Some(def_kind::METHOD) => "method",
        Some(def_kind::ALIAS) => "type alias",
        // A `const` and a `static` share one def kind, and rustc's `E0603` names
        // the one that was written.
        Some(def_kind::CONST) if res.statics.contains(&def) => "static",
        Some(def_kind::CONST) => "constant",
        _ => "item",
    }
}

fn count_items(items: &[ItemTree]) -> usize {
    items
        .iter()
        .map(|item| match &item.data {
            ItemData::Mod(tree) => 1 + tree.items.as_deref().map(count_items).unwrap_or(0),
            _ => 1,
        })
        .sum()
}

fn count_methods(items: &[ItemTree]) -> usize {
    items
        .iter()
        .map(|item| match &item.data {
            ItemData::Impl(tree) => tree.methods.len(),
            // A trait method the declaration gave a body is a def of its own, the
            // same way an impl's method is: one body, checked per instantiation.
            ItemData::Trait(tree) => tree.methods.iter().filter(|method| method.has_default).count(),
            ItemData::Mod(tree) => tree.items.as_deref().map(count_methods).unwrap_or(0),
            _ => 0,
        })
        .sum()
}

/// Which def lowering wrote for each item, keyed by the span the item begins at.
///
/// Lowering and registration used to be walked together by a position counter,
/// which is only sound while both walks visit items in one order. Keying by span
/// removes that requirement, so a file can be lowered as it is loaded and its
/// trees released before the next file is parsed.
///
/// A key is not unique on its own: two derives on one item generate two impls
/// that carry that item's span, so a key holds a list and each entry is claimed
/// once, in the order lowering wrote them.
struct DefIndex {
    by_span: std::collections::HashMap<(busty_span::FileId, busty_span::BytePos), Vec<(Option<DefId>, u8)>>,
}

impl DefIndex {
    fn of(store: &Store) -> Self {
        let mut by_span: std::collections::HashMap<_, Vec<(Option<DefId>, u8)>> =
            std::collections::HashMap::with_capacity(store.defs.len());
        for (index, row) in store.defs.iter().enumerate() {
            by_span.entry((row.file, row.span_lo)).or_default().push((Some(index as DefId), row.kind));
        }
        Self { by_span }
    }

    /// The next unclaimed def of `kind` starting at `span`, in the order lowering
    /// wrote them.
    fn take(&mut self, span: busty_span::Span, kind: u8) -> Option<DefId> {
        let entries = self.by_span.get_mut(&(span.file, span.lo))?;
        let slot = entries.iter_mut().find(|(def, row_kind)| def.is_some() && *row_kind == kind)?;
        slot.0.take()
    }
}

/// The items a function body declared, and the item whose body declared each: the
/// scope rustc gives a block's items. An item is paired by its own span, and a
/// derive's impl — which no body wrote, but which is written *inside* the span of
/// the item it derived for — is paired by containment.
#[derive(Default)]
struct Hoisted {
    items: Vec<(Span, DefId)>,
    starts: HashMap<(FileId, u32), DefId>,
    /// The block an expansion declared the item in, by the item's span: rustc's
    /// block scope, which the item's owner cannot carry. A macro's expansion is
    /// a block at the invocation, and two invocations in one body are two
    /// blocks — a name one declared is not a name the other can see.
    blocks: HashMap<(FileId, u32), (FileId, u32)>,
}

impl Hoisted {
    /// The block an expansion declared this item in, if one did.
    fn block_of(&self, span: Span) -> Option<(FileId, u32)> {
        self.blocks.get(&(span.file, span.lo)).copied()
    }

    fn owner_of(&self, span: Span, inside: bool) -> Option<DefId> {
        if self.items.is_empty() {
            return None;
        }
        if let Some(owner) = self.starts.get(&(span.file, span.lo)) {
            return Some(*owner);
        }
        if !inside {
            return None;
        }
        // The innermost declaration whose span holds this one: the impl a derive
        // wrote sits inside the span of the item it was written for, and no body
        // spelled it. Only an `impl` is paired this way — a module's own items are
        // inside their module's span and belong to the module, not the body.
        self.items
            .iter()
            .filter(|(outer, _)| outer.file == span.file && outer.lo <= span.lo && span.hi() <= outer.hi())
            .min_by_key(|(outer, _)| outer.width)
            .map(|(_, owner)| *owner)
    }
}

/// Expand a use of a type alias: check the argument count against the alias's
/// parameters — an omitted trailing argument takes the parameter's default — and
/// substitute the resulting list into the template its declaration built. A wrong
/// count is rustc's `E0107`; an alias whose right-hand side never settled has
/// already been refused where it was written, so a use of it is a silent `None`
/// rather than a second diagnostic.
fn expand_alias(
    store: &mut Store,
    res: &mut Resolution,
    def: DefId,
    args: &[Ty],
    name: &str,
    span: Span,
    diags: &mut Diags,
) -> Option<Ty> {
    res.alias_ty(store, def, args, name, span, diags)
}

/// Record that `def` is a C-ABI declaration: the symbol it calls is the name the
/// source wrote, and the calling convention is another object's, not this
/// compiler's. Both facts are [`Resolution::extern_symbols`] and
/// [`Resolution::c_abi`] for codegen, which is the same table a cross-crate call
/// reaches its symbol through.
///
/// The forms this build cannot pass across that line are refused here, by name,
/// rather than lowered into a call that reads the wrong registers: a calling
/// convention other than `C`, a variadic declaration, and a signature with a
/// value SysV passes in no single register (an aggregate, an `i128`, a `bool`,
/// a `char`, a `&str`).
fn declare_c_abi(res: &mut Resolution, def: DefId, f: &FnTree, sig: &FnSig, span: Span, diags: &mut Diags) -> bool {
    if let busty_syntax::Abi::Named(other) = &f.abi {
        diags.error(
            Code::UNSUPPORTED,
            span,
            format!("an `extern \"{other}\"` block is not implemented in this build; `extern \"C\"` is the one calling convention a symbol another object provides is called with here"),
        );
        return false;
    }
    if f.variadic {
        diags.error(
            Code::UNSUPPORTED,
            span,
            format!("a variadic `extern \"C\"` declaration (`fn {}(…)`) is not implemented in this build", f.name),
        );
        return false;
    }
    for (position, ty) in sig.params.iter().enumerate() {
        if !c_abi_register_value(*ty) {
            diags.error(
                Code::UNSUPPORTED,
                span,
                format!(
                    "parameter {} of the `extern \"C\"` declaration `{}` has type `{}`, which is not a value this build passes in a register: a C-ABI declaration takes numbers, floats and pointers",
                    position + 1,
                    f.name,
                    res.ty_name(*ty)
                ),
            );
            return false;
        }
    }
    if !matches!(sig.ret, Ty::Unit) && !c_abi_register_value(sig.ret) {
        diags.error(
            Code::UNSUPPORTED,
            span,
            format!(
                "the `extern \"C\"` declaration `{}` returns `{}`, which is not a value this build returns in a register: a C-ABI declaration returns nothing, a number, a float or a pointer",
                f.name,
                res.ty_name(sig.ret)
            ),
        );
        return false;
    }
    res.c_abi.push(def, ());
    res.extern_symbols.push((def, f.name.clone()));
    true
}

/// Whether one value crosses the C ABI in a single register here: an integer
/// narrower than 128 bits, a float, or an address. The predicate is the external
/// call path's own set — `native/lower.rs` refuses an aggregate, an `i128` and a
/// by-value struct at the call — so a declaration this answers `true` for is one
/// that path can emit, and the two cannot drift without a call failing in a
/// conformance case.
fn c_abi_register_value(ty: Ty) -> bool {
    match ty {
        Ty::Int(int) => int.bits() < 128,
        Ty::Float(_) | Ty::RawPtr { .. } | Ty::PrimRef { .. } | Ty::Ref { .. } | Ty::FnPtr(_) => true,
        _ => false,
    }
}

/// The def kind lowering writes for an item of this shape.
fn def_kind_of(item: &ItemTree) -> u8 {
    match &item.data {
        ItemData::Fn(_) => def_kind::FN,
        ItemData::Trait(_) => def_kind::TRAIT,
        ItemData::Impl(_) => def_kind::IMPL,
        ItemData::Struct(_) => def_kind::STRUCT,
        ItemData::Union(_) => def_kind::UNION,
        ItemData::Enum(_) => def_kind::ENUM,
        ItemData::Mod(_) => def_kind::MOD,
        ItemData::Const(_) => def_kind::CONST,
        ItemData::TypeAlias(_) => def_kind::ALIAS,
        _ => def_kind::OTHER,
    }
}

fn register_items<'a>(
    store: &mut Store,
    res: &mut Resolution,
    items: &'a [ItemTree],
    module: ModuleId,
    index: &mut DefIndex,
    pending: &mut Vec<(DefId, PendingItem<'a>, ModuleId)>,
    impls: &mut Vec<(DefId, &'a ImplTree, Span, bool)>,
    extern_crates: &mut Vec<(ModuleId, String, String)>,
    owners: &Hoisted,
    diags: &mut Diags,
) {
    for item in items {
        // The def this item produced is found by the key lowering wrote it with —
        // the item's own span — so this pass no longer depends on the two walks
        // visiting items in the same order.
        let Some(def) = index.take(item.span, def_kind_of(item)) else { continue };
        res.places.push((def, module));
        // An item a body declared: its names belong to that body, not the module
        // (see [`Name::owner`]).
        let owner = owners.owner_of(item.span, matches!(item.data, ItemData::Impl(_)));
        if let Some(owner) = owner {
            res.nested.insert(def, owner);
        }
        if let Some(block) = owners.block_of(item.span) {
            res.block_scoped.insert(def, block);
        }
        let Some(row) = store.defs.get(def as usize).cloned() else { continue };
        match (&item.data, row.kind) {
            (ItemData::Fn(f), def_kind::FN) => {
                // An attribute on the function is decided here, once: what remains is
                // either honoured or reported, so a body's check never refuses a
                // class of attributes again.
                if judge_attrs(&f.attrs, Shape::Fn, item.span, &f.name, res, diags) {
                register_name(store, res, module, def, &f.name, &f.visibility, Span::new(row.file, row.span_lo, 0), diags);
                // A body's `fn main` is that body's, not the program's: only an
                // item of the crate root is the entry point. A declaration is not
                // one: `extern "C" { fn main(); }` provides no entry point in rustc
                // either (E0601), and reading it as this crate's `main` would emit
                // a call to the C runtime's own.
                if f.name == "main" && !f.foreign && module == CRATE_ROOT && res.main.is_none() && owner.is_none() {
                    res.main = Some(def);
                    // rustc's E0580: `main` is not allowed to be generic, and this
                    // build could not emit one symbol for it anyway.
                    if !f.generics.params.is_empty() {
                        diags.error(
                            Code::MAIN_WRONG_TYPE,
                            item.span,
                            "`main` function is not allowed to have generic parameters",
                        );
                    }
                }
                // A `const fn`'s body is kept by def as well as by name: folding a
                // `static`'s initialiser calls one, and a call site has the def the
                // name resolved to — two constructors called `new` are two bodies
                // a name-keyed table has already dropped as ambiguous.
                if f.constness {
                    if let Some(body) = res.const_fns.at(f.name_span.file.0, f.name_span.lo).cloned() {
                        res.const_fn_bodies.insert(def, body);
                    }
                }
                // The signature itself is built after the type names exist, because
                // a parameter may name a struct declared below.
                pending.push((def, PendingItem::Fn(f), module));
                }
            }
            // A struct or an enum named here is a type a body can resolve against,
            // and a unit struct is also a value: `struct Unit;` builds its own
            // value, so both namespaces carry it. A second declaration of either
            // name is rustc's E0428 rather than a silent acceptance.
            (ItemData::Struct(s), def_kind::STRUCT) => {
                let shape = Shape::Struct { fields: s.fields.len() };
                if judge_attrs(&s.attrs, shape, item.span, &s.name, res, diags)
                    && structure_is_plain(&s.generics, item.span, diags)
                {
                    register_type_name(store, res, module, def, &s.name, &s.visibility, item.span, diags);
                    if s.style == FieldsStyle::Unit {
                        register_name(store, res, module, def, &s.name, &s.visibility, item.span, diags);
                        res.unit_structs.push(def);
                    }
                    pending.push((def, PendingItem::Struct(s), module));
                }
            }
            // A union is a type like a struct and nothing else: it has no value
            // of its own name (`union U { .. }` holds no `U` in the value
            // namespace), so its fields are what a body reads.
            (ItemData::Union(s), def_kind::UNION) => {
                let shape = Shape::Struct { fields: s.fields.len() };
                if judge_attrs(&s.attrs, shape, item.span, &s.name, res, diags)
                    && structure_is_plain(&s.generics, item.span, diags)
                {
                    register_type_name(store, res, module, def, &s.name, &s.visibility, item.span, diags);
                    pending.push((def, PendingItem::Union(s), module));
                }
            }
            (ItemData::Enum(e), def_kind::ENUM) => {
                // The derive list was expanded before this phase ran: a name the
                // compiler declares was written into an `impl` from the enum's own
                // variants, and a name it does not went to the proc-macro path and
                // was refused there if it could not be answered.
                if judge_attrs(&e.attrs, Shape::Enum, item.span, &e.name, res, diags)
                    && structure_is_plain(&e.generics, item.span, diags)
                {
                    register_type_name(store, res, module, def, &e.name, &e.visibility, item.span, diags);
                    res.enum_variants.push((def, e.variants.iter().map(|variant| variant.name.clone()).collect()));
                    pending.push((def, PendingItem::Enum(e), module));
                }
            }
            // A `trait` declares its own type parameters (`trait Carrier<K>`),
            // and every one of them is registered at pass 2 beside `Self`. The
            // declaration is walked even when it has parameters: what a parameter
            // constrains is decided there and in `register_trait`, not here.
            (ItemData::Trait(t), _) => {
                let params: Vec<String> = t.generics.params.iter().map(|p| p.name.clone()).collect();
                if !judge_attrs(&t.attrs, Shape::Trait { params: &params }, item.span, &t.name, res, diags) {
                } else if let Some(text) = &t.generics.unsupported {
                    refusal(diags, item.span, text);
                } else if t.generics.where_clause {
                    refusal(diags, item.span, "a `where` clause");
                } else if t.other_items > 0 {
                    refusal(diags, item.span, "a macro item inside a `trait`");
                } else {
                    // The declaration is walked before any generic parameter is
                    // resolved, because a bound names it: its items are filled in
                    // once every type it names exists. The associated type *names*
                    // go in now, because a struct field or an impl header written
                    // between this pass and the trait pass may already name one
                    // (`b: T::Buffer`); their bounds and the supertraits need
                    // traits that may be declared below, so those wait.
                    register_type_name(store, res, module, def, &t.name, &Vis::Public, item.span, diags);
                    let assoc_types = t
                        .assoc_types
                        .iter()
                        .map(|assoc| AssocTyDecl {
                            name: assoc.name.clone(),
                            bounds: Vec::new(),
                            static_bound: false,
                            span: assoc.name_span,
                        })
                        .collect();
                    res.traits.push(TraitDef {
                        def: def,
                        name: t.name.clone(),
                        methods: Vec::new(),
                        consts: Vec::new(),
                        assoc_types,
                        supertraits: Vec::new(),
                        prelude: false,
                        builtin: false,
                        auto: false,
                        on_unimplemented: on_unimplemented_of(&t.attrs),
                        foreign: None,
                        methods_read: false,
                    });
                    pending.push((def, PendingItem::Trait(t), module));
                }
            }
            // A module-level `const`/`static` is a name in the value namespace,
            // and its declared type is read once every type exists.
            // A `type` alias names another type in the type namespace, so a
            // `use` imports it and a path this crate writes reaches it. Its
            // parameters, if plain, are registered at pass 2 like a struct's; the
            // right-hand side is resolved there too (pass 4b), once every type it
            // may name exists.
            (ItemData::TypeAlias(a), def_kind::ALIAS) => {
                if alias_generics_plain(&a.generics, item.span, diags) {
                    register_type_name(store, res, module, def, &a.name, &a.visibility, item.span, diags);
                    pending.push((def, PendingItem::TypeAlias(a), module));
                }
            }
            (ItemData::Const(c), def_kind::CONST) => {
                // A constant's attributes are judged like any other item's: now
                // that a `const`/`static` is registered, an attribute that decides
                // how the program is built (`#[global_allocator]`) is named here
                // rather than dropped because the item's own shape lost the list.
                // An attribute that refuses the item means it does not exist.
                if judge_attrs(&c.attrs, Shape::Item, item.span, &c.name, res, diags) {
                    if c.mutable && !c.is_static {
                        refusal(diags, item.span, "a `mut const` (no such item: `mut` is a `static`'s)");
                    } else if c.value.is_none() {
                        diags.error(Code::NOT_BUILT, item.span, format!("the constant `{}` has no value", c.name));
                    } else {
                        register_name(store, res, module, def, &c.name, &c.visibility, item.span, diags);
                        if c.is_static {
                            res.statics.push(def);
                        }
                        pending.push((def, PendingItem::Const(c), module));
                    }
                }
            }
            (ItemData::Impl(tree), def_kind::IMPL) => {
                // The method rows that follow an impl's own row are declared in
                // the impl's module: a body's paths start from there, and so does
                // a private method's reach.
                for method in 1..=tree.methods.len() as DefId {
                    res.places.push((def + method, module));
                }
                impls.push((def, tree, item.span, written_by_a_builtin_derive(item.origin.as_deref())));
            }
            (ItemData::Mod(tree), _) => {
                let child = register_module(store, res, module, def, tree, item.span, diags);
                if let Some(nested) = &tree.items {
                    // A module registration refused has no scope to write into, so
                    // its items are skipped: their defs exist and are simply not
                    // paired through this walk.
                    if let Some(child) = child {
                        register_items(store, res, nested, child, index, pending, impls, extern_crates, owners, diags);
                    }
                    continue;
                }
            }
            (ItemData::ExternCrate { krate, bind }, _) => {
                // The crate's name is bound after the floor and the `--extern`
                // crates are registered, because the module it names (`alloc`) is a
                // spliced module that does not exist yet at this point in the walk.
                extern_crates.push((module, krate.clone(), bind.clone()));
            }
            (ItemData::Use(tree), _) => {
                for leaf in &tree.leaves {
                    res.modules.modules[module as usize]
                        .imports
                        .push(Import { vis: tree.visibility.clone(), leaf: leaf.clone() });
                }
                judge_attrs(&tree.attrs, Shape::Use, item.span, "use", res, diags);
            }
            _ => {
                // A `macro_rules!` definition is a name a *dependent* can reach
                // only when `#[macro_export]` put it at the crate root, and only by
                // name: nothing here expands another crate's macro. It is recorded
                // so this crate's metadata image can say "that name is a macro"
                // rather than leave a dependent with "no such item".
                if item.kind == busty_syntax::ItemKind::MacroDef {
                    if let ItemData::Macro(name) = &item.data {
                        let exported = item.attrs.has("macro_export");
                        res.macros.push((name.clone(), module, exported));
                    }
                }
                // An item of a shape this build does not register is refused
                // elsewhere by name; its *attributes* are judged here, so an
                // attribute that decides something (`#[global_allocator]` on a
                // `static`) is named rather than lost in the item's own refusal.
                if judge_attrs(&item.attrs, Shape::Item, item.span, "", res, diags) {
                    register_name(store, res, module, def, "", &Vis::Private, Span::DUMMY, diags);
                }
            }
        }
    }
}


fn kind_of(store: &Store, def: DefId) -> u8 {
    store.defs.get(def as usize).map(|row| row.kind).unwrap_or(def_kind::OTHER)
}

fn register_module(
    store: &mut Store,
    res: &mut Resolution,
    parent: ModuleId,
    def: DefId,
    tree: &ModTree,
    span: Span,
    diags: &mut Diags,
) -> Option<ModuleId> {
    if !judge_attrs(&tree.attrs, Shape::Mod, span, &tree.name, res, diags) {
        return None;
    }
    if !visibility_is_plain(res, &tree.visibility, parent, span, diags) {
        return None;
    }
    let name = tree.name.clone();
    if res.child(store, parent, &name).is_some() {
        diags.error(
            Code::DUPLICATE_DEFINITION,
            span,
            format!("the name `{name}` is defined multiple times in this crate"),
        );
        return None;
    }
    // A module lives in the type namespace, so a type of the same name collides
    // with it and a function does not: `mod x {} fn x() {}` is a legal crate and
    // rustc builds it.
    if res.binding(store, parent, &name, Namespace::Type).is_some() {
        diags.error(
            Code::DUPLICATE_DEFINITION,
            span,
            format!("the name `{name}` is defined multiple times in this crate"),
        );
        return None;
    }
    let id = res.modules.modules.len() as ModuleId;
    let name_id = store.intern_str(&name);
    res.modules.modules.push(Module {
        def: Some(def),
        parent: Some(parent),
        name: name.clone(),
        values: Vec::new(),
        types: Vec::new(),
        children: Vec::new(),
        imports: Vec::new(),
        globs: Vec::new(),
    });
    res.modules.modules[parent as usize].children.push(Child {
        name: name_id,
        module: id,
        vis: tree.visibility.clone(),
        imported: false,
    });
    Some(id)
}

/// Bind the name an `extern crate` item introduces.
///
/// A `--extern` dependency is already a module at the crate root and a spliced
/// `core`/`std` is too, so for those the item has nothing left to do. `alloc` is a
/// sysroot crate this build ships as [`__busty_alloc_crate`]: the item binds its
/// name to that module, and the module joins the floor roots so `alloc::…` starts
/// a path from any module, exactly as rustc's extern prelude does.
///
/// `proc_macro` is the same shape with one difference that is rustc's rule and not
/// a choice here: it is **not** in the extern prelude of a crate that is not itself
/// a proc-macro build, so `proc_macro::TokenStream` written without the item is
/// `E0433` under rustc and is refused here for the same reason. Only the item binds
/// the name, and the module stays out of the floor roots.
fn bind_extern_crates(
    store: &mut Store,
    res: &mut Resolution,
    crates: &[(ModuleId, String, String)],
    diags: &mut Diags,
) {
    for (module, krate, bind) in crates {
        if res.child(store, *module, bind).is_some() {
            continue;
        }
        let target = match krate.as_str() {
            "alloc" => res.child(store, CRATE_ROOT, "__busty_alloc_crate").map(|child| child.module),
            "proc_macro" => res.child(store, CRATE_ROOT, "__busty_proc_macro_crate").map(|child| child.module),
            _ => None,
        };
        let Some(target) = target else {
            diags.error(
                Code::RESOLVE_FAILED,
                Span::DUMMY,
                format!(
                    "can't find crate for `{krate}`: this build resolves its own crate and the sysroot crates it ships (`core`, `std`, `alloc`, `proc_macro`)"
                ),
            );
            continue;
        };
        mark_floor(res, target);
        res.floor_roots.push((bind.clone(), target));
        res.modules.modules[*module as usize].children.push(Child {
            name: store.intern_str(bind),
            module: target,
            vis: Vis::Public,
            imported: true,
        });
    }
}

/// Register every `--extern` crate as a module at the crate root, with the
/// public items its metadata image carries.
///
/// The image names each function by its path, its symbol and its signature; this
/// pass turns each into a def of this crate — a `DefRow`, a [`FnSig`] and a name
/// in the module tree — so every later phase treats a call to a dependency
/// exactly like a call to a function declared in another module of this crate.
/// The one fact that cannot be derived locally is the symbol, which lives in
/// [`Resolution::extern_symbols`] for codegen to read.
///
/// A type the image names but this pass cannot represent is a refusal with the
/// record quoted: compiling against half an image would resolve a call the
/// dependency's API does not have.
fn register_externs(store: &mut Store, res: &mut Resolution, externs: &Externs, diags: &mut Diags) {
    for (addressed_as, krate) in &externs.crates {
        // The name the dependent spells. `--extern other=libdep.rlib` renames the
        // crate, so the image's own name is not the name in scope.
        let extern_name = match addressed_as.is_empty() {
            true => krate.name.as_str(),
            false => addressed_as.as_str(),
        };
        if extern_name.is_empty() {
            diags.error(Code::UNSUPPORTED, Span::DUMMY, "a dependency's metadata names no crate");
            continue;
        }
        // A name the crate root already holds — a module of the same name, or the
        // shipped `std` — is a conflict the crate's own tree wins; rustc refuses
        // it, and resolving the dependency under the same name would silently
        // change what a path means.
        if res.child(store, CRATE_ROOT, extern_name).is_some()
            || res.imports_name(CRATE_ROOT, extern_name)
            || res.floor_root(extern_name).is_some()
        {
            diags.error(
                Code::UNSUPPORTED,
                Span::DUMMY,
                format!(
                    "the dependency `{extern_name}` is named like a module this crate already has, and this build cannot resolve two crates under one name"
                ),
            );
            continue;
        }
        let root = push_floor_module(res, CRATE_ROOT, extern_name);
        res.modules.modules[CRATE_ROOT as usize].children.push(Child {
            name: store.intern_str(extern_name),
            module: root,
            vis: Vis::Public,
            imported: false,
        });
        // The modules the dependency publishes, before the items inside them: a
        // `use dep::inner;` imports a module and not an item, so a module with
        // nothing the image carries at its top level would otherwise be a name
        // that does not exist however public it is.
        for module in &krate.modules {
            let Some(path) = path_segments(&module.path) else {
                diags.error(
                    Code::UNSUPPORTED,
                    Span::DUMMY,
                    format!("the metadata of `{}` names a module path with an empty segment: `{}`", krate.name, module.path),
                );
                continue;
            };
            ensure_extern_modules(store, res, root, &path);
        }
        // The ADTs first, as defs, because a function's signature may name one and
        // a field's type may name another. The rows are filled in after every def
        // exists, so the order the image lists them in does not matter.
        let mut adts: HashMap<String, DefId> = HashMap::new();
        // A signature or field in this image may name a type the **compiler ships**
        // — the floor's `Formatter`, `Result`, `TypeId` — spelled by the path a
        // program writes. Those resolve through this crate's own floor, so the type
        // table gets them before any row is read, which is what lets a
        // `MetaTy::Ref`/`MetaTy::Adt` to `core::fmt::Formatter` decode with no new
        // record kind. Every record that carries a type is walked: a `fn` record's
        // signature takes the same rule a carried trait method's does, and so does
        // an inherent method, a const or a public field — the writer spells them by
        // path, so the reader must resolve them by path.
        let mut written: Vec<&busty_meta::MetaTy> = Vec::new();
        for function in &krate.fns {
            written.extend(function.params.iter());
            written.push(&function.ret);
        }
        for method in &krate.methods {
            written.extend(method.params.iter());
            written.push(&method.ret);
        }
        for method in &krate.trait_methods {
            written.extend(method.params.iter());
            written.push(&method.ret);
        }
        for constant in &krate.consts {
            written.push(&constant.ty);
        }
        for structure in &krate.structs {
            for variant in &structure.variants {
                written.extend(variant.fields.iter().map(|field| &field.ty));
            }
        }
        for path in written.into_iter().flat_map(shipped_paths_in) {
            if adts.contains_key(&path) {
                continue;
            }
            let Some(segments) = path_segments(&path) else { continue };
            if let Ok(def) = res.item_path(store, CRATE_ROOT, &segments, false, Namespace::Type, Span::DUMMY) {
                adts.insert(path, def);
            }
        }
        for structure in &krate.structs {
            let Some((module_path, name)) = split_item_path(&structure.path) else {
                diags.error(
                    Code::UNSUPPORTED,
                    Span::DUMMY,
                    format!("the metadata of `{}` names an item path with no item: `{}`", krate.name, structure.path),
                );
                continue;
            };
            let module = ensure_extern_modules(store, res, root, &module_path);
            let name: &str = name;
            let kind = match structure.kind {
                busty_meta::MetaKind::Struct => def_kind::STRUCT,
                busty_meta::MetaKind::Enum => def_kind::ENUM,
            };
            let def = push_extern_def(store, name, kind);
            res.places.push((def, module));
            res.modules.modules[module as usize].types.push(Name {
                name: store.intern_str(name),
                def,
                vis: Vis::Public,
                imported: false,
                owner: None,
            });
            adts.insert(structure.path.clone(), def);
            // The type's own symbol, which the image carries for the same reason a
            // `fn` record carries one: a def id is this compilation's, so a
            // dependent that has to name the type's identity — `TypeId`'s fold —
            // cannot derive it. A type is never called, so nothing links it.
            if !structure.symbol.is_empty() {
                res.extern_symbols.push((def, structure.symbol.clone()));
            }
            res.adts.push(
                def,
                AdtDef {
                    name: name.to_owned(),
                    kind: match structure.kind {
                        busty_meta::MetaKind::Struct => AdtKind::Struct,
                        busty_meta::MetaKind::Enum => AdtKind::Enum,
                    },
                    variants: Vec::new(),
                    // A metadata image carries no attributes, so a struct written
                    // by this build keeps the layout its fields give it — which is
                    // the field's own when `#[repr(transparent)]` asked for it.
                    transparent: false,
                    // A metadata image carries no attributes: an alignment this
                    // build has to promise is one the dependent's own `align_of`
                    // would then read differently from the library's, so the
                    // image's structs keep their natural alignment.
                    align: 0,
                    // A `repr(C)` promise is not in the image either, so this
                    // struct takes rustc's default order — which is what the
                    // library this image came from produced for every struct that
                    // did not ask for `repr(C)`. A `repr(C)` struct that crosses a
                    // crate boundary is therefore laid out in rustc's order by its
                    // dependent, where the library laid it out in declaration
                    // order: a known gap, and the repair is a `repr(C)` bit in the
                    // image beside the symbol, not a guess here.
                    c_order: false,
                },
            );
        }
        // A private field whose type the image could not name arrives as its
        // layout; the defs those make are registered once these loops are done,
        // because registering one borrows the resolver this walk is reading.
        let mut opaques = Opaques::default();
        for structure in &krate.structs {
            let Some(def) = adts.get(&structure.path).copied() else { continue };
            let mut variants: Vec<VariantDef> = Vec::new();
            for variant in &structure.variants {
                let mut fields: Vec<FieldDef> = Vec::new();
                let mut failed = None;
                for field in &variant.fields {
                    match resolve_meta_ty(store, &field.ty, &adts, &mut opaques) {
                        Some(ty) => fields.push(FieldDef {
                            name: match structure.kind {
                                busty_meta::MetaKind::Struct if !variant.tuple => Some(field.name.clone()),
                                busty_meta::MetaKind::Struct => None,
                                busty_meta::MetaKind::Enum => match variant.tuple {
                                    true => None,
                                    false => Some(field.name.clone()),
                                },
                            },
                            ty,
                            span: Span::DUMMY,
                            vis: match field.public {
                                true => FieldVis::Public,
                                false => FieldVis::Private,
                            },
                        }),
                        None => {
                            failed = Some(field.name.clone());
                            break;
                        }
                    }
                }
                if let Some(field) = failed {
                    diags.error(
                        Code::UNSUPPORTED,
                        Span::DUMMY,
                        format!(
                            "the metadata of `{}` gives `{}` a field `{field}` whose type this build cannot represent",
                            krate.name, structure.path
                        ),
                    );
                    continue;
                }
                variants.push(VariantDef {
                    name: variant.name.clone(),
                    fields,
                    tuple: variant.tuple,
                    named: variant.named,
                    value: variants.len() as i128,
                });
            }
            let kind = match structure.kind {
                busty_meta::MetaKind::Struct => AdtKind::Struct,
                busty_meta::MetaKind::Enum => AdtKind::Enum,
            };
            let adt = AdtDef {
                name: store.get_str(store.defs[def as usize].name).unwrap_or_default().to_owned(),
                kind,
                variants,
                transparent: false,
                align: 0,
                c_order: false,
            };
            if kind == AdtKind::Struct && adt.variants.first().is_some_and(|variant| variant.fields.is_empty()) {
                res.unit_structs.push(def);
            }
            res.set_adt(def, adt);
        }
        for function in &krate.fns {
            let Some((module_path, name)) = split_item_path(&function.path) else {
                diags.error(
                    Code::UNSUPPORTED,
                    Span::DUMMY,
                    format!("the metadata of `{}` names a function path with no name: `{}`", krate.name, function.path),
                );
                continue;
            };
            let mut params = Vec::with_capacity(function.params.len());
            let mut failed = None;
            for param in &function.params {
                match resolve_meta_ty(store, param, &adts, &mut opaques) {
                    Some(ty) => params.push(ty),
                    None => {
                        failed = Some(param.encode());
                        break;
                    }
                }
            }
            let ret = resolve_meta_ty(store, &function.ret, &adts, &mut opaques);
            if failed.is_some() || ret.is_none() {
                diags.error(
                    Code::UNSUPPORTED,
                    Span::DUMMY,
                    format!(
                        "the metadata of `{}` gives `{}` a signature this build cannot represent: `{}`",
                        krate.name,
                        function.path,
                        failed.unwrap_or_else(|| function.ret.encode())
                    ),
                );
                continue;
            }
            let module = ensure_extern_modules(store, res, root, &module_path);
            let name: &str = name;
            let def = push_extern_def(store, name, def_kind::FN);
            res.places.push((def, module));
            res.modules.modules[module as usize].values.push(Name {
                name: store.intern_str(name),
                def,
                vis: Vis::Public,
                imported: false,
                owner: None,
            });
            res.sigs.push(def, FnSig { unsafety: false, params, ret: ret.unwrap() });
            res.extern_symbols.push((def, function.symbol.clone()));
        }
        // A carried type's inherent methods: the dependency's own `impl` rows,
        // attached here to the def the dependent made for that type so that
        // `dep::Buffer::new()` and `buffer.format_finite(f)` resolve the way this
        // crate's own methods do. Without them the leaf method lookup finds
        // nothing and the call is answered `E0599`, which claims a method that
        // exists does not — a statement about this build, not about the program.
        for method in &krate.methods {
            let Some(adt) = adts.get(&method.ty).copied() else {
                diags.error(
                    Code::UNSUPPORTED,
                    Span::DUMMY,
                    format!(
                        "the metadata of `{}` gives a method to `{}`, which its own struct records do not carry",
                        krate.name, method.ty
                    ),
                );
                continue;
            };
            let mut params = Vec::with_capacity(method.params.len());
            let mut failed = None;
            for param in &method.params {
                match resolve_meta_ty(store, param, &adts, &mut opaques) {
                    Some(ty) => params.push(ty),
                    None => {
                        failed = Some(param.encode());
                        break;
                    }
                }
            }
            let ret = resolve_meta_ty(store, &method.ret, &adts, &mut opaques);
            if failed.is_some() || ret.is_none() {
                diags.error(
                    Code::UNSUPPORTED,
                    Span::DUMMY,
                    format!(
                        "the metadata of `{}` gives `{}::{}` a signature this build cannot represent: `{}`",
                        krate.name,
                        method.ty,
                        method.name,
                        failed.unwrap_or_else(|| method.ret.encode())
                    ),
                );
                continue;
            }
            let Some(ret) = ret else { continue };
            let receiver = match method.receiver {
                busty_meta::MetaReceiver::Value => Some(ReceiverKind::Value),
                busty_meta::MetaReceiver::Ref => Some(ReceiverKind::Ref),
                busty_meta::MetaReceiver::MutRef => Some(ReceiverKind::MutRef),
                busty_meta::MetaReceiver::None => None,
            };
            let def = push_extern_def(store, &method.name, def_kind::FN);
            // A function *item*'s registered signature is never unsafe: the def
            // row carries that bit, which is the same rule the `fn` record above
            // is registered under.
            let sig = FnSig { unsafety: false, params, ret };
            let at = res.module_of(adt);
            res.sigs.push(def, sig.clone());
            res.extern_symbols.push((def, method.symbol.clone()));
            res.push_method(Method {
                self_ty: Ty::Adt(adt),
                impl_def: def,
                self_def: adt,
                vis: Vis::Public,
                at,
                params: None,
                trait_def: None,
                name: method.name.clone(),
                def,
                receiver,
                sig,
                provided: None,
            });
        }
        // A public constant: the value its initialiser folded to, carried as a
        // literal initialiser of its own so every read — a use, a qualified
        // path, a length — folds and materialises it exactly as a local
        // constant's literal would. Anything whose type this build cannot
        // represent is refused by name rather than dropped silently.
        for constant in &krate.consts {
            let Some((module_path, name)) = split_item_path(&constant.path) else {
                diags.error(
                    Code::UNSUPPORTED,
                    Span::DUMMY,
                    format!("the metadata of `{}` names a constant path with no name: `{}`", krate.name, constant.path),
                );
                continue;
            };
            let Some(ty) = resolve_meta_ty(store, &constant.ty, &adts, &mut opaques) else {
                diags.error(
                    Code::UNSUPPORTED,
                    Span::DUMMY,
                    format!(
                        "the metadata of `{}` gives `{}` a type this build cannot represent: `{}`",
                        krate.name,
                        constant.path,
                        constant.ty.encode()
                    ),
                );
                continue;
            };
            let value = match constant.value {
                busty_meta::MetaConstVal::Int(value) => busty_syntax::ExprTree {
                    span: Span::DUMMY,
                    kind: busty_syntax::ExprKind::Int {
                        value: busty_syntax::IntValue::from_i128(value),
                        suffix: match ty {
                            Ty::Int(int) => Some(int),
                            _ => None,
                        },
                    },
                },
                busty_meta::MetaConstVal::Bool(value) => busty_syntax::ExprTree {
                    span: Span::DUMMY,
                    kind: busty_syntax::ExprKind::Bool(value),
                },
                busty_meta::MetaConstVal::Unit => busty_syntax::ExprTree {
                    span: Span::DUMMY,
                    kind: busty_syntax::ExprKind::Unit,
                },
            };
            let module = ensure_extern_modules(store, res, root, &module_path);
            let name: &str = name;
            let def = push_extern_def(store, name, def_kind::CONST);
            res.places.push((def, module));
            res.modules.modules[module as usize].values.push(Name {
                name: store.intern_str(name),
                def,
                vis: Vis::Public,
                imported: false,
                owner: None,
            });
            res.values.push(ValueItem {
                def,
                module,
                name: name.to_owned(),
                ty,
                value,
                is_static: false,
                mutable: false,
                folded: None,
                fold_refusal: None,
                span: Span::DUMMY,
            });
        }
        // A public trait: a name in the type namespace a dependent can import and
        // write in a bound. Its methods are carried as names, so a call to one is
        // refused as the cross-crate call it is rather than as a method that does
        // not exist. The declaration's signatures are not carried, so an `impl` of
        // this trait is registered on the member names its own block writes.
        for trait_item in &krate.traits {
            let Some((module_path, name)) = split_item_path(&trait_item.path) else {
                diags.error(
                    Code::UNSUPPORTED,
                    Span::DUMMY,
                    format!("the metadata of `{}` names a trait path with no name: `{}`", krate.name, trait_item.path),
                );
                continue;
            };
            let module = ensure_extern_modules(store, res, root, &module_path);
            let name: &str = name;
            let def = push_extern_def(store, name, def_kind::TRAIT);
            res.places.push((def, module));
            res.modules.modules[module as usize].types.push(Name {
                name: store.intern_str(name),
                def,
                vis: Vis::Public,
                imported: false,
                owner: None,
            });
            res.traits.push(TraitDef {
                def,
                name: name.to_owned(),
                methods: Vec::new(),
                consts: Vec::new(),
                assoc_types: Vec::new(),
                supertraits: Vec::new(),
                prelude: false,
                builtin: false,
                auto: false,
                on_unimplemented: None,
                foreign: Some(krate.name.clone()),
                methods_read: true,
            });
            for method in &trait_item.methods {
                res.foreign_methods.push((def, method.clone(), krate.name.clone()));
            }
        }
        // A carried trait impl's methods: `impl ToKebabCase for str` in a
        // dependency is the body `"FooBar".to_kebab_case()` runs, and the image
        // carries no impls at all. Each row is bound as a method of the trait the
        // image already published, so the ordinary method lookup finds it — and
        // the trait-in-scope rule still applies, because the row's `trait_def` is
        // the dependency's trait and the caller has to import it, as rustc asks.
        // A carried type's associated constants: the dependency folded each one and
        // the record carries the value, because nothing links a constant. A
        // dependent reads it where it names it — `Eff::MAX`, `<u32 as Integer>::N`,
        // a length, a pattern — so the def is registered on the type (or on the
        // trait's impl of it) exactly where this crate's own `impl` would put it.
        for constant in &krate.assoc_consts {
            let Some(self_ty) = extern_self_ty(&constant.ty, &adts) else {
                diags.error(
                    Code::UNSUPPORTED,
                    Span::DUMMY,
                    format!(
                        "the metadata of `{}` gives a constant to `{}`, which its own records do not carry",
                        krate.name, constant.ty
                    ),
                );
                continue;
            };
            let trait_def = match &constant.trait_path {
                None => None,
                Some(path) => match extern_trait_def(store, res, root, path) {
                    Some((_, def)) => Some(def),
                    None => {
                        diags.error(
                            Code::UNSUPPORTED,
                            Span::DUMMY,
                            format!(
                                "the metadata of `{}` gives `{}::{}` a constant of the trait `{path}`, which its own trait records do not carry",
                                krate.name, constant.ty, constant.name
                            ),
                        );
                        continue;
                    }
                },
            };
            let Some(ty) = resolve_meta_ty(store, &constant.value_ty, &adts, &mut opaques) else {
                diags.error(
                    Code::UNSUPPORTED,
                    Span::DUMMY,
                    format!(
                        "the metadata of `{}` gives `{}::{}` a type this build cannot represent: `{}`",
                        krate.name,
                        constant.ty,
                        constant.name,
                        constant.value_ty.encode()
                    ),
                );
                continue;
            };
            let init = match constant.value {
                busty_meta::MetaConstVal::Int(value) => ConstInit::Scalar(ConstVal::Int(value)),
                busty_meta::MetaConstVal::Bool(value) => ConstInit::Scalar(ConstVal::Bool(value)),
                // The record has no unit and no float arm; one written by a newer
                // writer is a value this reader cannot stand behind.
                busty_meta::MetaConstVal::Unit => {
                    diags.error(
                        Code::UNSUPPORTED,
                        Span::DUMMY,
                        format!(
                            "the metadata of `{}` gives `{}::{}` a value this build has no spelling for",
                            krate.name, constant.ty, constant.name
                        ),
                    );
                    continue;
                }
            };
            res.consts.push(ConstDef {
                name: constant.name.clone(),
                self_ty,
                impl_params: Vec::new(),
                trait_def,
                public: true,
                ty,
                init,
                module: root,
                span: Span::DUMMY,
            });
        }
        for method in &krate.trait_methods {
            let Some(self_ty) = extern_self_ty(&method.self_ty, &adts) else {
                diags.error(
                    Code::UNSUPPORTED,
                    Span::DUMMY,
                    format!(
                        "the metadata of `{}` gives a method to `{}`, which its own records do not carry",
                        krate.name, method.self_ty
                    ),
                );
                continue;
            };
            let Some((trait_module, trait_def)) = extern_trait_def(store, res, root, &method.trait_path) else {
                diags.error(
                    Code::UNSUPPORTED,
                    Span::DUMMY,
                    format!(
                        "the metadata of `{}` gives `{}::{}` a method of the trait `{}`, which its own trait records do not carry",
                        krate.name, method.self_ty, method.name, method.trait_path
                    ),
                );
                continue;
            };
            let mut params = Vec::with_capacity(method.params.len());
            let mut failed = None;
            for param in &method.params {
                match resolve_meta_ty(store, param, &adts, &mut opaques) {
                    Some(ty) => params.push(ty),
                    None => {
                        failed = Some(param.encode());
                        break;
                    }
                }
            }
            let ret = resolve_meta_ty(store, &method.ret, &adts, &mut opaques);
            if failed.is_some() || ret.is_none() {
                diags.error(
                    Code::UNSUPPORTED,
                    Span::DUMMY,
                    format!(
                        "the metadata of `{}` gives `{}::{}` a signature this build cannot represent: `{}`",
                        krate.name,
                        method.self_ty,
                        method.name,
                        failed.unwrap_or_else(|| method.ret.encode())
                    ),
                );
                continue;
            }
            let Some(ret) = ret else { continue };
            let receiver = match method.receiver {
                busty_meta::MetaReceiver::Value => Some(ReceiverKind::Value),
                busty_meta::MetaReceiver::Ref => Some(ReceiverKind::Ref),
                busty_meta::MetaReceiver::MutRef => Some(ReceiverKind::MutRef),
                busty_meta::MetaReceiver::None => None,
            };
            // The receiver is the self type under the kind the record carries: the
            // writer leaves it out because `&u32` and `&String` are references this
            // image has no spelling for, and one of the two spellings would be a
            // guess.
            let mut params = params;
            if let Some(kind) = receiver {
                let receiver_ty = match (self_ty, kind) {
                    (ty, ReceiverKind::Value) => Some(ty),
                    (Ty::Adt(def), _) => Some(Ty::Ref { def, mutable: matches!(kind, ReceiverKind::MutRef) }),
                    (Ty::StrPointee, ReceiverKind::Ref) => Some(Ty::Str),
                    (Ty::StrPointee, _) => Some(Ty::StrMut),
                    (ty, _) => ElemTy::of(store, ty)
                        .filter(|elem| matches!(elem, ElemTy::Str | ElemTy::String) || elem.ty(store) == ty)
                        .map(|elem| Ty::PrimRef { elem, mutable: matches!(kind, ReceiverKind::MutRef) }),
                };
                let Some(receiver_ty) = receiver_ty else {
                    diags.error(
                        Code::UNSUPPORTED,
                        Span::DUMMY,
                        format!(
                            "the metadata of `{}` gives `{}::{}` a receiver this build cannot spell",
                            krate.name, method.self_ty, method.name
                        ),
                    );
                    continue;
                };
                params.insert(0, receiver_ty);
            }
            let def = push_extern_def(store, &method.name, def_kind::FN);
            let sig = FnSig { unsafety: false, params, ret };
            res.sigs.push(def, sig.clone());
            res.extern_symbols.push((def, method.symbol.clone()));
            res.push_method(Method {
                self_ty,
                impl_def: def,
                self_def: def,
                vis: Vis::Public,
                at: trait_module,
                params: None,
                trait_def: Some(trait_def),
                name: method.name.clone(),
                def,
                receiver,
                sig,
                provided: None,
            });
        }
        for (def, adt) in opaques.pending {
            res.set_adt(def, adt);
        }
        // The names the dependency re-exported under a second path. They are bound
        // after the items they name exist, in a fixpoint because one re-export may
        // name another's path.
        bind_extern_reexports(store, res, root, &krate.reexports);
        res.extern_images.push(ExternImage {
            krate: krate.name.clone(),
            root,
            withheld: krate.opaque.iter().map(|item| (item.path.clone(), item.shape)).collect(),
            macros: krate.macros.iter().map(|mac| (mac.name.clone(), !mac.body.is_empty())).collect(),
        });
    }
}

/// Bind one dependency's public re-exports: `pub use crate::ser::Serialize` in
/// `serde_core` is the path `serde` imports, and the image lists the item under
/// the module it was *written* in, so without this a re-exported name is one the
/// dependent cannot spell.
fn bind_extern_reexports(store: &mut Store, res: &mut Resolution, root: ModuleId, reexports: &[busty_meta::MetaReexport]) {
    // A fixpoint over the list: an image lists its re-exports in the order the
    // crate wrote them, and one may name another's path.
    for _ in 0..reexports.len() {
        let mut progress = false;
        for item in reexports {
            let Some((module_path, name)) = split_item_path(&item.path) else { continue };
            let target = ensure_extern_modules(store, res, root, &module_path);
            if res.child(store, target, name).is_some()
                || res.modules.modules[target as usize].types.iter().any(|entry| store.get_str(entry.name) == Some(name))
                || res.modules.modules[target as usize].values.iter().any(|entry| store.get_str(entry.name) == Some(name))
            {
                continue;
            }
            let Some((source_path, source_name)) = split_item_path(&item.target) else { continue };
            let source = ensure_extern_modules(store, res, root, &source_path);
            // A module, a type or a value: whichever the crate itself put there.
            if let Some(child) = res.child(store, source, source_name) {
                let (module, vis) = (child.module, child.vis.clone());
                res.modules.modules[target as usize].children.push(Child {
                    name: store.intern_str(name),
                    module,
                    vis,
                    imported: true,
                });
                progress = true;
                continue;
            }
            let type_def = res.lookup_type(store, source, source_name);
            let value_def = res.modules.modules[source as usize]
                .values
                .iter()
                .find(|entry| store.get_str(entry.name) == Some(source_name))
                .map(|entry| entry.def);
            match (type_def, value_def) {
                (None, None) => {}
                (type_def, value_def) => {
                    for def in type_def.into_iter().chain(value_def) {
                        let kind = store.defs[def as usize].kind;
                        let entry = Name {
                            name: store.intern_str(name),
                            def,
                            vis: Vis::Public,
                            imported: true,
                            owner: None,
                        };
                        if kind == def_kind::TRAIT {
                            res.modules.modules[target as usize].types.push(entry);
                        } else if kind == def_kind::FN || kind == def_kind::CONST {
                            res.modules.modules[target as usize].values.push(entry);
                        } else {
                            res.modules.modules[target as usize].types.push(entry);
                        }
                    }
                    progress = true;
                }
            }
        }
        if !progress {
            break;
        }
    }
}

/// A self-type token from an image as a type this compilation can hold: the bare
/// `str` an `impl … for str` names, a primitive's own name, `String`, `bool`,
/// `char`, or the path of a type the image's `struct` records carry.
///
/// `None` is a token the image wrote and this crate did not carry a record for,
/// which the caller reports: a row whose self type does not exist says so rather
/// than attaching itself to nothing.
fn extern_self_ty(token: &str, adts: &std::collections::HashMap<String, DefId>) -> Option<Ty> {
    match token {
        "str" => Some(Ty::StrPointee),
        "String" => Some(Ty::String),
        "bool" => Some(Ty::Bool),
        "char" => Some(Ty::Char),
        token => match IntTy::from_name(token).map(Ty::Int).or_else(|| FloatTy::from_name(token).map(Ty::Float)) {
            Some(ty) => Some(ty),
            None => adts.get(token).copied().map(Ty::Adt),
        },
    }
}

/// The trait an `impl … for …` in an image names, as the def this compilation
/// dispatches through, with the module its path lands in.
///
/// The path is the one the image wrote — `core::clone::Clone` for a shipped trait,
/// `kebab::ToKebabCase` for one the dependency declares and re-exports — and the
/// floor's own names are tried beside it because a trait this build *synthesises*
/// (`Clone`, `Add`) has no module of its own until something mentions it.
fn extern_trait_def(
    store: &mut Store,
    res: &mut Resolution,
    root: ModuleId,
    trait_path: &str,
) -> Option<(ModuleId, DefId)> {
    let (trait_module_path, trait_name) = split_item_path(trait_path)?;
    let trait_module = ensure_extern_modules(store, res, root, &trait_module_path);
    let found = res.modules.modules[trait_module as usize]
        .types
        .iter()
        .find(|entry| entry.name == store.intern_str(trait_name))
        .map(|entry| entry.def)
        .filter(|def| res.trait_of(*def).is_some());
    if let Some(def) = found {
        return Some((trait_module, def));
    }
    if builtin_trait(trait_name) {
        return Some((trait_module, ensure_builtin_trait(store, res, trait_name)));
    }
    if let Some(def) = operator_trait(store, res, trait_name) {
        return Some((trait_module, def));
    }
    let mut segments = trait_module_path.clone();
    segments.push(trait_name.to_owned());
    let def = res
        .item_path(store, CRATE_ROOT, &segments, false, Namespace::Type, Span::DUMMY)
        .ok()
        .filter(|def| res.trait_of(*def).is_some())?;
    Some((trait_module, def))
}

/// A path in an image split into the module segments before the item and the
/// item's own name. `a::b::f` is `(["a", "b"], "f")`; a bare `f` is `([], "f")`.
fn split_item_path(path: &str) -> Option<(Vec<String>, &str)> {
    if path.is_empty() {
        return None;
    }
    let segments: Vec<&str> = path.split("::").collect();
    let (name, modules) = segments.split_last()?;
    if name.is_empty() || modules.iter().any(|segment| segment.is_empty()) {
        return None;
    }
    Some((modules.iter().map(|segment| (*segment).to_owned()).collect(), name))
}

/// The segments of a module path from an image, or `None` when one is empty.
fn path_segments(path: &str) -> Option<Vec<String>> {
    if path.is_empty() {
        return None;
    }
    let segments: Vec<String> = path.split("::").map(str::to_owned).collect();
    match segments.iter().any(|segment| segment.is_empty()) {
        true => None,
        false => Some(segments),
    }
}

/// Walk (and create) the module chain `segments` under `root`.
fn ensure_extern_modules(
    store: &mut Store,
    res: &mut Resolution,
    root: ModuleId,
    segments: &[String],
) -> ModuleId {
    let mut module = root;
    for segment in segments {
        module = match res.child(store, module, segment) {
            Some(child) => child.module,
            None => {
                let child = push_floor_module(res, module, segment);
                res.modules.modules[module as usize].children.push(Child {
                    name: store.intern_str(segment),
                    module: child,
                    vis: Vis::Public,
                    imported: false,
                });
                child
            }
        };
    }
    module
}

fn push_extern_def(store: &mut Store, name: &str, kind: u8) -> DefId {
    let def = store.defs.len() as DefId;
    let name = store.intern_str(name);
    store.defs.push(DefRow { span_lo: 0, file: busty_span::FileId::DUMMY, name, kind, sig: 0, parent: 0 });
    def
}

/// One image type as a local type. `None` is a type this build cannot represent.
/// The paths a [`busty_meta::MetaTy`] may need resolved through the floor: a type by
/// value and the target of a reference. Every other spelling already resolves
/// through the published surface the image carries.
fn shipped_paths_in(ty: &busty_meta::MetaTy) -> Vec<String> {
    match ty {
        busty_meta::MetaTy::Adt(path) => vec![path.clone()],
        busty_meta::MetaTy::Ref { path, .. } => vec![path.clone()],
        _ => Vec::new(),
    }
}

fn resolve_meta_ty(
    store: &mut Store,
    ty: &busty_meta::MetaTy,
    adts: &HashMap<String, DefId>,
    opaques: &mut Opaques,
) -> Option<Ty> {
    use busty_meta::MetaTy;
    match ty {
        MetaTy::Unit => Some(Ty::Unit),
        MetaTy::Bool => Some(Ty::Bool),
        MetaTy::Char => Some(Ty::Char),
        MetaTy::Str => Some(Ty::Str),
        MetaTy::String => Some(Ty::String),
        MetaTy::Primitive(name) => match IntTy::from_name(name) {
            Some(int) => Some(Ty::Int(int)),
            None => FloatTy::from_name(name).map(Ty::Float),
        },
        MetaTy::Adt(path) => adts.get(path).copied().map(Ty::Adt),
        MetaTy::Ref { path, mutable } => adts.get(path).copied().map(|def| Ty::Ref { def, mutable: *mutable }),
        MetaTy::Slice { elem, mutable } => Some(Ty::Slice { elem: resolve_elem_ty(store, elem, adts, opaques)?, mutable: *mutable }),
        MetaTy::Array { elem, len } => Some(Ty::Array { elem: resolve_elem_ty(store, elem, adts, opaques)?, len: *len }),
        MetaTy::Vec { elem } => Some(Ty::Vec { elem: resolve_elem_ty(store, elem, adts, opaques)? }),
        MetaTy::Option { elem } => Some(Ty::Option { elem: resolve_elem_ty(store, elem, adts, opaques)? }),
        // A raw pointer is one type in this build's store (there is no const/mut
        // distinction in `Ty::Ptr`), so the mood is carried for the reader that
        // would need it and does not change the type it rebuilds.
        MetaTy::Ptr { pointee, mutable } => {
            Some(Ty::RawPtr { elem: resolve_elem_ty(store, pointee, adts, opaques)?, mutable: *mutable })
        }
        // A type the image could not name, carried as its layout: a private field's
        // shape. The def made here is a placeholder nobody writes — its name is not
        // a path, and it never appears in a signature — but it has the size and
        // alignment the writer measured, which is the whole of what a dependent
        // needs to lay the struct that holds it out.
        MetaTy::Opaque { size, align } => opaque_def(store, opaques, *size, *align).map(Ty::Adt),
    }
}

/// The placeholder a `MetaTy::Opaque` resolves to: a one-field struct whose field
/// is `[u8; size]`, laid out at `align`. Named for its shape, so two private
/// fields of one layout are one def.
///
/// It is registered by the caller, which holds the resolver: this is a def no
/// source writes, and a struct's row is only needed once the reader has stopped
/// borrowing the resolver mutably.
fn opaque_def(store: &mut Store, opaques: &mut Opaques, size: u64, align: u64) -> Option<DefId> {
    if let Some(def) = opaques.known.get(&(size, align)) {
        return Some(*def);
    }
    let name = format!("__busty_opaque_{size}_{align}");
    let def = push_extern_def(store, &name, def_kind::STRUCT);
    opaques.pending.push((
        def,
        AdtDef {
            name,
            kind: AdtKind::Struct,
            variants: vec![VariantDef {
                name: String::new(),
                value: 0,
                // A zero-sized layout is a struct with **no field at all**, not a
                // field of `[u8; 0]` or `()`: either one gives the placeholder a
                // byte in this build's layout, and a struct holding it then comes
                // out one byte (or one alignment step) too wide. A private
                // `PhantomData`-shaped ZST is the commonest private field a crate
                // hands out, so the representation has to be able to *say* zero.
                fields: match size {
                    0 => Vec::new(),
                    size => vec![FieldDef {
                        name: None,
                        ty: Ty::Array { elem: ElemTy::Int(IntTy::U8), len: size },
                        span: Span::DUMMY,
                        vis: FieldVis::Private,
                    }],
                },
                tuple: size != 0,
                named: false,
            }],
            transparent: false,
            align,
            c_order: false,
        },
    ));
    opaques.known.insert((size, align), def);
    Some(def)
}

/// The placeholders an image asked for, by layout, and the struct rows they still
/// owe the resolver.
#[derive(Default)]
struct Opaques {
    known: HashMap<(u64, u64), DefId>,
    pending: Vec<(DefId, AdtDef)>,
}

fn resolve_elem_ty(
    store: &mut Store,
    ty: &busty_meta::MetaTy,
    adts: &HashMap<String, DefId>,
    opaques: &mut Opaques,
) -> Option<ElemTy> {
    let ty = resolve_meta_ty(store, ty, adts, opaques)?;
    ElemTy::of(store, ty)
}

fn resolve_imports(store: &mut Store, res: &mut Resolution, diags: &mut Diags) {
    let written: Vec<(ModuleId, Vis, UseLeaf)> = res
        .modules
        .modules
        .iter()
        .enumerate()
        .flat_map(|(id, module)| {
            module.imports.iter().map(move |import| (id as ModuleId, import.vis.clone(), import.leaf.clone()))
        })
        .collect();
    let mut pending: Vec<(ModuleId, Vis, UseLeaf)> = Vec::with_capacity(written.len());
    let mut globs: Vec<(ModuleId, Vis, UseLeaf)> = Vec::new();
    for (module, vis, leaf) in written {
        if let Vis::In(path) = &vis {
            refusal(diags, leaf.span, &format!("`pub(in {path})` (this build has `pub`, `pub(crate)` and `pub(super)`)"));
            continue;
        }
        match leaf.glob {
            // A glob names a set, not a name: its source is resolved with the
            // explicit imports (it may be a module a `pub use` re-exported) and
            // the names it brings are written once every explicit binding exists.
            true => globs.push((module, vis, leaf)),
            false => pending.push((module, vis, leaf)),
        }
    }
    // A `use` may name a name another `use` binds — `pub use crate::shapes::Point;`
    // in one module and `use crate::shapes::Point;` in another, in either order — so
    // the pass runs to a fixpoint: a full round that binds nothing leaves only
    // imports that cannot resolve, and those are the errors. A glob takes part in
    // the same fixpoint from both ends: its source may be a re-export, and a module
    // it brings in may be the first segment of another `use`'s path.
    let mut ledger = GlobLedger::default();
    loop {
        // A trait the crate implements through a name it imports (`use core::ops::Deref;`,
        // `use core::str::FromStr;`) is not declared in the crate, so the import has to
        // find a row before it can bind a name. Materialise those rows first, and bind
        // each name in the module the path walks through — every round, because the
        // module a `std::…` spelling walks through is itself another import's answer:
        // `std::ops` is the floor's `pub use crate::core::ops;`, so `use std::ops::Deref;`
        // written alone had no module to bind into on the first round and was refused
        // as an item `core::ops` does not build.
        let mut progress = materialise_imported_traits(store, res, &pending);
        let mut deferred: Vec<(ModuleId, Vis, UseLeaf)> = Vec::new();
        for (module, vis, leaf) in std::mem::take(&mut pending) {
            match resolve_leaf(res, store, module, &vis, &leaf) {
                Ok((target, name)) => {
                    bind(store, res, module, &name, target, &vis, leaf.span, diags);
                    progress += 1;
                }
                Err(_) => deferred.push((module, vis, leaf)),
            }
        }
        pending = deferred;
        let mut deferred_globs: Vec<(ModuleId, Vis, UseLeaf)> = Vec::new();
        for (module, vis, leaf) in std::mem::take(&mut globs) {
            match resolve_glob_source(res, store, module, &leaf) {
                Ok(source) => {
                    res.modules.modules[module as usize].globs.push(Glob { source, vis, span: leaf.span });
                    progress += 1;
                }
                Err(_) => deferred_globs.push((module, vis, leaf)),
            }
        }
        globs = deferred_globs;
        if expand_globs(store, res, &mut ledger) {
            progress += 1;
        }
        if progress == 0 {
            break;
        }
    }
    for (module, vis, leaf) in pending {
        if let Err(error) = resolve_leaf(res, store, module, &vis, &leaf) {
            report_import_error(res, store, diags, module, &leaf, error);
        }
    }
    for (module, _vis, leaf) in globs {
        if let Err(error) = resolve_glob_source(res, store, module, &leaf) {
            report_import_error(res, store, diags, module, &leaf, error);
        }
    }
}

/// Print why one `use` could not resolve, in rustc's code and this build's words.
fn report_import_error(
    res: &Resolution,
    store: &Store,
    diags: &mut Diags,
    module: ModuleId,
    leaf: &UseLeaf,
    error: PathError,
) {
    // `std::…` names the module this build compiles into the crate, not a sysroot
    // crate, so a name it does not hold is a surface this build does not carry
    // rather than a mistake in the program: `use std::fmt;` is refused by name
    // here, where rustc finds `fmt` in the real standard library. A path that
    // starts at `::` is still rustc's E0432 — it names a crate, and there is none
    // to read.
    let ours = !leaf.leading_colon && leaf.segments.first().is_some_and(|first| first == "std");
    // Which of the two failures it is changes what a reader does next: when the
    // module exists, the name inside it is what this build does not carry
    // (`AtomicUszie`), and when it does not, the path is asking for a sysroot
    // module. Saying the first with the second's sentence sent a typo's reader to
    // a surface the program never asked for.
    let at = match leaf.segments.len() {
        0 | 1 => None,
        n => leaf_modules(res, store, module, &leaf.segments[..n - 1], leaf.leading_colon).ok(),
    };
    if ours && error.code == Code::UNRESOLVED_IMPORT {
        let what = match at {
            Some(_) => format!(
                "the compiler's own `std` holds no `{}` in `{}` (this build carries the atomics, `Arc`, `Mutex`, `OnceLock`, `Option` and `Result`, and reads no sysroot)",
                leaf.segments.last().cloned().unwrap_or_default(),
                leaf.segments[..leaf.segments.len() - 1].join("::")
            ),
            None => format!(
                "an import from the compiler's own `std` (`{}`: this build carries the atomics, `Arc`, `Mutex`, `OnceLock`, `Option` and `Result`, and reads no sysroot)",
                leaf.segments.join("::")
            ),
        };
        refusal(diags, leaf.span, &what);
        return;
    }
    diags.error(error.code, leaf.span, error.message);
}

/// What one glob has already brought into one module, and the names two of them
/// landed on with different targets.
///
/// The ledger outlives a round of [`expand_globs`] because expansion is a fixpoint:
/// a name a glob brought in last round is the same binding this round, and a second
/// glob landing on it with a different target is the ambiguity rather than a
/// duplicate binding.
#[derive(Default)]
struct GlobLedger {
    bound: Vec<((ModuleId, String, Namespace), GlobTarget)>,
    ambiguous: Vec<(ModuleId, String, Namespace)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GlobTarget {
    Module(ModuleId),
    Def(DefId),
    Variant(DefId, u32),
}

/// Resolve what a `use path::*` names: the module whose public names it brings
/// in, or the enum whose variants it brings in.
pub fn glob_source(res: &Resolution, store: &Store, from: ModuleId, leaf: &UseLeaf) -> Result<GlobSource, PathError> {
    resolve_glob_source(res, store, from, leaf)
}

fn resolve_glob_source(
    res: &Resolution,
    store: &Store,
    from: ModuleId,
    leaf: &UseLeaf,
) -> Result<GlobSource, PathError> {
    let segments = &leaf.segments;
    let Some((last, path)) = segments.split_last() else {
        return Err(PathError { code: Code::UNRESOLVED_IMPORT, message: "unresolved import".to_owned() });
    };
    if !path.is_empty() {
        if let Ok(module) = leaf_modules(res, store, from, path, leaf.leading_colon) {
            // A module of that name wins over a type of the same name, exactly as
            // `use a::b::c;` reads them.
            if res.child(store, module, last).is_none() {
                if let Some(def) = res.lookup_type(store, module, last) {
                    if !res.visible(&entry_vis(res, store, module, last, def), module, from) {
                        return Err(PathError { code: Code::PRIVATE_ITEM, message: format!("enum `{last}` is private") });
                    }
                    if res.enum_variants.iter().any(|(seen, _)| *seen == def) {
                        return Ok(GlobSource::Enum(def));
                    }
                    return Err(PathError {
                        code: Code::UNRESOLVED_IMPORT,
                        message: format!(
                            "unresolved import: `{}` names a struct or a trait, not a module or an enum",
                            segments.join("::")
                        ),
                    });
                }
                if res.lookup_value(store, module, last).is_some() {
                    return Err(PathError {
                        code: Code::UNRESOLVED_IMPORT,
                        message: format!("unresolved import: `{}` names a value, not a module", segments.join("::")),
                    });
                }
            }
        }
    }
    let module = leaf_modules(res, store, from, segments, leaf.leading_colon)?;
    Ok(GlobSource::Module(module))
}

/// How visible the name `name` in `module` is, read from the binding the path
/// reached.
fn entry_vis(res: &Resolution, store: &Store, module: ModuleId, name: &str, def: DefId) -> Vis {
    if let Some(entry) = res.binding(store, module, name, Namespace::Type) {
        if entry.def == def {
            return entry.vis.clone();
        }
    }
    if let Some(entry) = res.binding(store, module, name, Namespace::Value) {
        if entry.def == def {
            return entry.vis.clone();
        }
    }
    Vis::Private
}

/// Every name one glob brings in, filtered to what a reader in `from` can see.
///
/// Public because a `use` inside a function body brings the same names into a
/// block's scope, and the checker asks the same question without a module to
/// write them into.
pub fn glob_entries(res: &Resolution, store: &Store, source: GlobSource, from: ModuleId) -> Vec<GlobEntry> {
    let mut out: Vec<GlobEntry> = Vec::new();
    let mut merge = |name: &str, module: Option<ModuleId>, def: Option<DefId>, variant: Option<(DefId, u32)>, vis: &Vis| {
        match out.iter_mut().find(|entry| entry.name == name) {
            Some(entry) => {
                if let Some(module) = module {
                    entry.module = Some(module);
                }
                if let Some(def) = def {
                    if !entry.defs.contains(&def) {
                        entry.defs.push(def);
                    }
                }
                if variant.is_some() {
                    entry.variant = variant;
                }
                entry.vis = narrow_vis(&entry.vis, vis);
            }
            None => out.push(GlobEntry {
                name: name.to_owned(),
                module,
                defs: def.into_iter().collect(),
                variant,
                vis: vis.clone(),
            }),
        }
    };
    match source {
        GlobSource::Module(source) => {
            let scope = res.module(source);
            for child in &scope.children {
                if !res.visible(&child.vis, source, from) {
                    continue;
                }
                let Some(name) = store.get_str(child.name) else { continue };
                merge(name, Some(child.module), None, None, &child.vis);
            }
            for entry in &scope.types {
                if !res.visible(&entry.vis, source, from) {
                    continue;
                }
                let Some(name) = store.get_str(entry.name) else { continue };
                merge(name, None, Some(entry.def), None, &entry.vis);
            }
            for entry in &scope.values {
                if !res.visible(&entry.vis, source, from) {
                    continue;
                }
                let Some(name) = store.get_str(entry.name) else { continue };
                merge(name, None, Some(entry.def), None, &entry.vis);
            }
        }
        GlobSource::Enum(def) => {
            // The variants are read from the shape registration recorded: a glob
            // resolves before the ADT table is built.
            let Some((_, variants)) = res.enum_variants.iter().find(|(seen, _)| *seen == def) else { return out };
            let name = store.defs.get(def as usize).and_then(|row| store.get_str(row.name)).unwrap_or_default();
            let vis = entry_vis(res, store, res.module_of(def), name, def);
            for (index, variant) in variants.iter().enumerate() {
                merge(variant, None, None, Some((def, index as u32)), &vis);
            }
        }
    }
    out
}

/// The narrower of two visibilities: a re-export may not reach wider than the
/// item it names, nor wider than the `use` that re-exported it.
fn narrow_vis(one: &Vis, other: &Vis) -> Vis {
    let rank = |vis: &Vis| match vis {
        Vis::Public => 0,
        Vis::Crate => 1,
        Vis::Super => 2,
        Vis::In(_) | Vis::Private | Vis::SelfOnly => 3,
    };
    if rank(one) >= rank(other) {
        one.clone()
    } else {
        other.clone()
    }
}

/// The namespaces an item occupies, which is what a glob binds when it brings one
/// in: a `struct` is a type (and a unit struct a value too), a `fn` a value, an
/// `enum` and a `trait` a type.
fn namespaces_of(res: &Resolution, store: &Store, def: DefId) -> Vec<Namespace> {
    let mut out: Vec<Namespace> = Vec::new();
    match kind_of(store, def) {
        def_kind::STRUCT | def_kind::UNION | def_kind::ENUM | def_kind::TRAIT => out.push(Namespace::Type),
        def_kind::FN | def_kind::METHOD | def_kind::CONST => out.push(Namespace::Value),
        _ => {}
    }
    if res.traits.iter().any(|decl| decl.def == def) && !out.contains(&Namespace::Type) {
        out.push(Namespace::Type);
    }
    if res.unit_structs.contains(&def) && !out.contains(&Namespace::Value) {
        out.push(Namespace::Value);
    }
    out
}

/// Write every recorded glob's names into the modules that wrote them. Returns
/// whether any name was added, which is what makes the caller's fixpoint turn.
fn expand_globs(store: &mut Store, res: &mut Resolution, ledger: &mut GlobLedger) -> bool {
    let all: Vec<(ModuleId, Glob)> = res
        .modules
        .modules
        .iter()
        .enumerate()
        .flat_map(|(id, module)| module.globs.iter().cloned().map(move |glob| (id as ModuleId, glob)))
        .collect();
    let mut changed = false;
    for (module, glob) in all {
        let entries = glob_entries(res, store, glob.source, module);
        for entry in &entries {
            changed |= place_glob(store, res, ledger, module, entry, &glob);
        }
    }
    for key in &ledger.ambiguous {
        if !res.ambiguous.contains(key) {
            res.ambiguous.push(key.clone());
            changed = true;
        }
    }
    changed
}

/// Bind one name one glob brought in, if nothing already holds it. Returns whether
/// anything changed.
///
/// The order the names arrived in decides nothing: an explicit `use`, a `mod` or an
/// item declared in the module all win over any glob, and a second glob naming one
/// of the names with a different target is rustc's ambiguity rather than a
/// redeclaration.
fn place_glob(
    store: &mut Store,
    res: &mut Resolution,
    ledger: &mut GlobLedger,
    module: ModuleId,
    entry: &GlobEntry,
    glob: &Glob,
) -> bool {
    let mut changed = false;
    let vis = narrow_vis(&glob.vis, &entry.vis);
    let name = entry.name.as_str();
    if let Some(child) = entry.module {
        changed |= place_glob_name(store, res, ledger, module, name, Namespace::Type, GlobTarget::Module(child), &vis);
    }
    if let Some((def, index)) = entry.variant {
        changed |= place_glob_name(store, res, ledger, module, name, Namespace::Value, GlobTarget::Variant(def, index), &vis);
    }
    for def in &entry.defs {
        for ns in namespaces_of(res, store, *def) {
            changed |= place_glob_name(store, res, ledger, module, name, ns, GlobTarget::Def(*def), &vis);
        }
    }
    changed
}

fn place_glob_name(
    store: &mut Store,
    res: &mut Resolution,
    ledger: &mut GlobLedger,
    module: ModuleId,
    name: &str,
    ns: Namespace,
    target: GlobTarget,
    vis: &Vis,
) -> bool {
    let key = (module, name.to_owned(), ns);
    // A name an earlier glob bound is that glob's, not the module's: a second glob
    // landing on it with a different target is rustc's ambiguity.
    if let Some((_, seen)) = ledger.bound.iter().find(|(seen, _)| *seen == key) {
        let seen = *seen;
        if seen == target {
            return false;
        }
        // Already ambiguous: nothing changes, and saying it did would keep the
        // fixpoint turning forever.
        if ledger.ambiguous.contains(&key) {
            return false;
        }
        ledger.ambiguous.push(key);
        return true;
    }
    // A module lives in the type namespace, so a name of that namespace already
    // held by either a submodule or a type shadows the glob's.
    let held = match target {
        GlobTarget::Module(_) => res.child(store, module, name).is_some() || res.binding(store, module, name, ns).is_some(),
        _ if ns == Namespace::Type => res.child(store, module, name).is_some() || res.binding(store, module, name, ns).is_some(),
        _ => res.binding(store, module, name, ns).is_some(),
    };
    if held {
        return false;
    }
    ledger.bound.push((key, target));
    let name_id = store.intern_str(name);
    match target {
        GlobTarget::Module(child) => res.modules.modules[module as usize].children.push(Child {
            name: name_id,
            module: child,
            vis: vis.clone(),
            imported: true,
        }),
        GlobTarget::Def(def) => {
            let entry = Name { name: name_id, def, vis: vis.clone(), imported: true, owner: None };
            if ns == Namespace::Type {
                res.modules.modules[module as usize].types.push(entry);
            } else {
                res.modules.modules[module as usize].values.push(entry);
            }
        }
        GlobTarget::Variant(def, index) => res.glob_variants.push((module, name.to_owned(), def, index)),
    }
    true
}

/// Resolve one `use` leaf to the module and items it names.
///

/// Whether a name is one of the traits this build carries without a declaration
/// in the crate, and an import of it binds the trait the language provides.
///
/// `builtin_trait` is the marker set (`From`, `Clone`, `Display`, …); `FromIterator`
/// is added here because a crate reaches it by importing the trait and implementing
/// it. `FromStr` is declared in the floor's `core::str`, so it needs no row of its
/// own.
fn importable_builtin_trait(name: &str) -> bool {
    builtin_trait(name) || matches!(name, "FromIterator" | "IntoIterator")
}

/// The module a trait with no declaration of its own is reachable through, by its
/// full path as written in a `use`.
fn importable_trait_module(name: &str, qualifier: &str) -> bool {
    match name {
        "FromIterator" | "IntoIterator" => matches!(qualifier, "core::iter" | "std::iter"),
        _ => builtin_trait_module(qualifier),
    }
}

/// Materialise the rows for traits imported by name, and bind each name in the
/// module its path walks through.
///
/// A trait this build ships without a `trait` item (`From`, `Copy`, `Deref`,
/// `FromStr`, …) has no def until something mentions it. An `impl` materialises
/// one at registration; a `use` runs earlier, so it does here: a row, then a name
/// in the source module, so `resolve_leaf` finds a binding like any other import.
fn materialise_imported_traits(store: &mut Store, res: &mut Resolution, pending: &[(ModuleId, Vis, UseLeaf)]) -> usize {
    let mut bound = 0usize;
    for (from, _, leaf) in pending {
        let Some((last, path)) = leaf.segments.split_last() else { continue };
        if path.is_empty() {
            continue;
        }
        let qualifier = path.join("::");
        // The language's own ops traits keep their own spelling: `Deref` and
        // `DerefMut` are not in the prelude, and only `core::ops`/`std::ops`
        // names them.
        let full = leaf.segments.join("::");
        // A trait the crate or the prelude *declares* (`core::fmt::Display`,
        // `core::error::Error`) is a real item in its module and reaches a `use`
        // through that module's own names and `pub use`s — it must not be bound
        // here, or a re-export of it and this binding collide as E0252. Only a
        // trait with no declaration gets a row and a name.
        let def = if let Some(def) = prelude_trait(store, res, &full) {
            def
        } else if let Some(def) = aliased_ops_trait(store, res, *from, &leaf.segments) {
            // `use core::ops;` then `use ops::Deref;`: the trait is the one
            // `core::ops` carries, and the path's qualifier is the module alias.
            def
        } else if importable_builtin_trait(last)
            && importable_trait_module(last, &qualifier)
            // A trait of this name the crate or the floor *declares* is found in
            // its own module and must not be bound here. A row this build
            // synthesises is not a declaration: it is the row the import is for,
            // and asking `lookup_trait` instead answered on the round a `std::…`
            // spelling first walked — the row exists from the round before, the
            // name does not, and the import never bound.
            && !res.traits.iter().any(|declared| !declared.builtin && declared.name == *last)
        {
            ensure_builtin_trait(store, res, last)
        } else {
            continue;
        };
        let Ok(module) = leaf_modules(res, store, *from, path, leaf.leading_colon) else { continue };
        if res.binding(store, module, last, Namespace::Type).is_none() {
            let name = store.intern_str(last);
            res.modules.modules[module as usize].types.push(Name { name, def, vis: Vis::Public, imported: true, owner: None });
            bound += 1;
        }
    }
    bound
}

/// The row a builtin trait gets when a crate mentions it: its name, and the
/// methods an impl of it must provide, so an `impl FromStr for X {}` that forgets
/// `from_str` is rustc's E0046 rather than an empty trait.
fn ensure_builtin_trait(store: &mut Store, res: &mut Resolution, name: &str) -> DefId {
    if let Some(existing) = res.traits.iter().find(|declared| declared.name == name) {
        return existing.def;
    }
    let interned = store.intern_str(name);
    let def = store.add_def(DefRow {
        span_lo: 0,
        file: FileId::DUMMY,
        name: interned,
        kind: def_kind::OTHER,
        sig: 0,
        parent: 0,
    });
    let methods = builtin_trait_methods(store, res, name);
    // `TryFrom` and `TryInto` promise an `Error`: rustc declares it on both, an
    // `impl` of either owes the binding, and a crate that writes
    // `impl TryFrom<char> for MixedUnit { type Error = (); … }` — proc-macro2
    // does — was `E0437 type `Error` is not a member of trait `TryFrom``. Every
    // other builtin trait here declares none, which is what its impls already
    // assume.
    let assoc_types = match name {
        "TryFrom" | "TryInto" => vec![AssocTyDecl {
            name: "Error".to_owned(),
            bounds: Vec::new(),
            static_bound: false,
            span: Span::DUMMY,
        }],
        _ => Vec::new(),
    };
    // The comparison traits promise each other: `Eq` is `PartialEq` behind a
    // promise that the relation is total, `Ord` is `Eq` and `PartialOrd`, and
    // `PartialOrd` is `PartialEq`. rustc asks every `impl` of one for the traits
    // it stands above, and this build wrote the promise in its own tables and
    // never asked it — so `impl Eq for X {}` beside no `impl PartialEq for X`
    // compiled here where rustc is `E0277`. The obligation itself is the one
    // `impl` blocks already carry (a trait's supertraits are checked over the
    // whole crate, after every impl in it exists), so the four rows' promises are
    // the whole of the fix on this side: a derived `impl Eq` and a written one
    // are the same impl and meet the same check.
    let supertraits: Vec<SuperTrait> = {
        let mut above: Vec<&str> = Vec::new();
        match name {
            "Eq" => above.push("PartialEq"),
            "PartialOrd" => above.push("PartialEq"),
            "Ord" => above.extend(["Eq", "PartialOrd"]),
            _ => {}
        }
        above
            .into_iter()
            .map(|super_name| SuperTrait {
                def: ensure_builtin_trait(store, res, super_name),
                args: Some(Vec::new()),
                bindings: Vec::new(),
                written: 0,
            })
            .collect()
    };
    res.traits.push(TraitDef {
        def,
        name: name.to_owned(),
        methods,
        consts: Vec::new(),
        supertraits,
        assoc_types,
        prelude: false,
        builtin: true,
        auto: false,
        on_unimplemented: None,
        foreign: None,
        methods_read: true,
    });
    // The trait's own parameters, `Self` first — then the one type argument
    // `From`/`Into`/`AsRef`… carry, so an applied bound (`T: Into<U>`) counts
    // its arguments the way a declared trait's bound does.
    let param = |pname: &str| GenericParam {
        name: pname.to_owned(),
        bounds: Vec::new(),
        markers: Vec::new(),
        call: None,
        assoc: Vec::new(),
        applied: Vec::new(),
        higher_ranked: Vec::new(),
        subject: Vec::new(),
        is_const: false,
        const_ty: None,
        default: None,
        span: Span::DUMMY,
    };
    let mut params = vec![param("Self")];
    if matches!(name, "From" | "Into" | "TryFrom" | "TryInto" | "AsRef" | "AsMut") {
        params.push(param("U"));
    }
    res.push_params(def, params);
    def
}

/// The methods a synthesised prelude trait declares, with the signatures rustc
/// gives them: `Self` is the trait's first parameter and `U` (where the trait
/// carries one) its second, so `clone` returns `Self`, `eq` takes `&Self` and
/// `into` returns `U`. A placeholder signature (`ret: Unit`, no parameters)
/// made every bound call through a generic receiver ill-typed even once the
/// row existed, while a user trait's declared signatures dispatched — this is
/// the same row a declaration would have written. Traits the floor declares
/// for itself (`Debug`, `Display`, `Hash`) reach here only when no such row
/// exists, and keep the required names with the shapes that still name.
fn builtin_trait_methods(store: &Store, res: &Resolution, name: &str) -> Vec<TraitMethod> {
    let method = |mname: &str, receiver: Option<ReceiverKind>, params: Vec<Ty>, ret: Ty| TraitMethod {
        name: mname.to_owned(),
        receiver,
        params,
        ret,
        own_params: Vec::new(),
        sized_self: false,
        default: None,
        span: Span::DUMMY,
    };
    let self_ty = Ty::Param(0);
    let self_ref = Ty::ParamRef { index: 0, mutable: false };
    let arg_ty = Ty::Param(1);
    let shaped = |mname: &str| method(mname, Some(ReceiverKind::Ref), vec![Ty::ParamRef { index: 0, mutable: true }], Ty::Unit);
    match name {
        "Clone" => vec![method("clone", Some(ReceiverKind::Ref), Vec::new(), self_ty)],
        // `ne` is rustc's provided method and no impl here writes it: the row
        // declares only what an impl must write (`eq`), exactly the required
        // set below, or every shim `impl PartialEq` disagrees with its trait.
        "PartialEq" => vec![method("eq", Some(ReceiverKind::Ref), vec![self_ref], Ty::Bool)],
        "PartialOrd" => ["lt", "le", "gt", "ge"]
            .iter()
            .map(|mname| method(mname, Some(ReceiverKind::Ref), vec![self_ref], Ty::Bool))
            .collect(),
        "Ord" => {
            let ordering = ["core".to_owned(), "cmp".to_owned(), "Ordering".to_owned()];
            let ret = match res.item_path(store, CRATE_ROOT, &ordering, false, Namespace::Type, Span::DUMMY) {
                Ok(found) => Ty::Adt(found),
                Err(_) => Ty::Unit,
            };
            vec![method("cmp", Some(ReceiverKind::Ref), vec![self_ref], ret)]
        }
        "Hash" => vec![method(
            "hash",
            Some(ReceiverKind::Ref),
            vec![Ty::ParamRef { index: 1, mutable: true }],
            Ty::Unit,
        )],
        "Default" => vec![method("default", None, Vec::new(), self_ty)],
        "Debug" | "Display" => {
            let formatter = ["core".to_owned(), "fmt".to_owned(), "Formatter".to_owned()];
            let param = match res.item_path(store, CRATE_ROOT, &formatter, false, Namespace::Type, Span::DUMMY) {
                Ok(found) => Ty::Ref { def: found, mutable: true },
                Err(_) => Ty::ParamRef { index: 0, mutable: true },
            };
            let result = ["core".to_owned(), "fmt".to_owned(), "Result".to_owned()];
            let ret = match res.item_path(store, CRATE_ROOT, &result, false, Namespace::Type, Span::DUMMY) {
                Ok(found) => Ty::Adt(found),
                Err(_) => Ty::Unit,
            };
            vec![method("fmt", Some(ReceiverKind::Ref), vec![param], ret)]
        }
        "From" => vec![method("from", None, vec![arg_ty], self_ty)],
        "Into" => vec![method("into", Some(ReceiverKind::Value), Vec::new(), arg_ty)],
        "TryFrom" => vec![method("try_from", None, vec![arg_ty], Ty::Unit)],
        "TryInto" => vec![method("into", Some(ReceiverKind::Value), Vec::new(), Ty::Unit)],
        "AsRef" => vec![method(
            "as_ref",
            Some(ReceiverKind::Ref),
            Vec::new(),
            Ty::ParamRef { index: 1, mutable: false },
        )],
        "AsMut" => vec![method(
            "as_mut",
            Some(ReceiverKind::MutRef),
            Vec::new(),
            Ty::ParamRef { index: 1, mutable: true },
        )],
        _ => builtin_trait_required(name)
            .iter()
            .map(|required| shaped(required))
            .collect(),
    }
}

/// Public because a `use` written inside a block is resolved where the block
/// opens: its names belong to that block's scope, and the checker asks the same
/// questions of the same resolver.
pub fn resolve_leaf(
    res: &Resolution,
    store: &Store,
    from: ModuleId,
    vis: &Vis,
    leaf: &UseLeaf,
) -> Result<(Target, String), PathError> {
    let segments = &leaf.segments;
    if segments.is_empty() {
        return Err(PathError { code: Code::UNRESOLVED_IMPORT, message: "unresolved import".to_owned() });
    }
    // A `use` whose last segment names an enum's variant binds the variant, not
    // the type: `use core::result::Result::Err;` makes a bare `Err` a value, a
    // constructor and a pattern of `Result` — the same binding `use
    // core::result::Result::*;` makes, made by one name instead of a set. rustc
    // decides the path through the type's own visibility, and a re-export may not
    // reach wider than the type it reaches through.
    if let Some(found) = variant_leaf(res, store, from, segments, leaf.leading_colon) {
        let VariantLeaf { at, ty_name, def, index, vis: ty_vis } = found;
        if !res.visible(&ty_vis, at, from) {
            return Err(PathError { code: Code::PRIVATE_ITEM, message: format!("enum `{ty_name}` is private") });
        }
        if wider_than(res, vis, from, &ty_vis, at) {
            let name = leaf.alias.clone().unwrap_or_else(|| segments[segments.len() - 1].clone());
            if name_held_here(res, store, from, &name) {
                return Err(PathError {
                    code: Code::IMPORT_CONFLICT,
                    message: format!("the name `{name}` is defined multiple times"),
                });
            }
            return Err(widening_error(store, def, &ty_name));
        }
        let scope = export_scope(res, from, vis)?;
        if !res.visible(&ty_vis, at, scope) {
            return Err(PathError { code: Code::PRIVATE_ITEM, message: format!("enum `{ty_name}` is private") });
        }
        let name = leaf.alias.clone().unwrap_or_else(|| segments[segments.len() - 1].clone());
        return Ok((Target { module: None, defs: Vec::new(), variants: vec![(def, index)] }, name));
    }
    // `use crate as r;`: the leaf names a module and the alias names it. A keyword
    // is not a name a `use` may bind, so the alias is required — rustc answers
    // "imports need to be explicitly named", which carries no code.
    if segments.len() == 1 && matches!(segments[0].as_str(), "crate" | "self" | "super") {
        let Some(alias) = &leaf.alias else {
            return Err(PathError {
                code: Code::UNRESOLVED_IMPORT,
                message: format!("unresolved import `{}`", segments[0]),
            });
        };
        let module = leaf_modules(res, store, from, segments, leaf.leading_colon)?;
        return Ok((Target { module: Some(module), defs: Vec::new(), variants: Vec::new() }, alias.clone()));
    }
    // `use crate::a::{self}` imports the module itself, under its own name.
    if segments.last().is_some_and(|last| last == "self") {
        let path = &segments[..segments.len() - 1];
        let Some(module_name) = path.last() else {
            return Err(PathError {
                code: Code::UNRESOLVED_IMPORT,
                message: format!("unresolved import `{}`", segments.join("::")),
            });
        };
        let scope = export_scope(res, from, vis)?;
        if matches!(module_name.as_str(), "crate" | "self" | "super") {
            // `use crate::{self as r};` names the crate root itself, and again the
            // alias is the only thing that can name it.
            let Some(alias) = &leaf.alias else {
                return Err(PathError {
                    code: Code::UNRESOLVED_IMPORT,
                    message: format!("unresolved import `{}`", segments.join("::")),
                });
            };
            let module = leaf_modules(res, store, from, path, leaf.leading_colon)?;
            if name_held_here(res, store, from, alias) {
                return Err(PathError {
                    code: Code::IMPORT_CONFLICT,
                    message: format!("the name `{alias}` is defined multiple times"),
                });
            }
            return Ok((Target { module: Some(module), defs: Vec::new(), variants: Vec::new() }, alias.clone()));
        }
        let parent = leaf_modules(res, store, from, &path[..path.len() - 1], leaf.leading_colon)?;
        let child = res.child(store, parent, module_name).ok_or_else(|| PathError {
            code: Code::UNRESOLVED_IMPORT,
            message: format!("unresolved import `{}`", segments.join("::")),
        })?;
        // `{self}` imports the module itself, so it answers to the same rules in the
        // same order as `use path::name;` written out: privacy at the `use`, then
        // widening, then the import's own reach. Testing the reach first made
        // `pub use self::b as bb` and `pub use self::b::{self as bb}` answer with
        // different codes for one program.
        if !res.visible(&child.vis, parent, from) {
            return Err(PathError {
                code: Code::PRIVATE_ITEM,
                message: format!("module `{module_name}` is private"),
            });
        }
        if wider_than(res, vis, from, &child.vis, parent) {
            let name = leaf.alias.clone().unwrap_or_else(|| module_name.clone());
            if name_held_here(res, store, from, &name) {
                return Err(PathError {
                    code: Code::IMPORT_CONFLICT,
                    message: format!("the name `{name}` is defined multiple times"),
                });
            }
            return Err(PathError {
                code: Code::RE_EXPORT_MODULE,
                message: format!(
                    "`{module_name}` is only public within the crate, and cannot be re-exported outside"
                ),
            });
        }
        if !res.visible(&child.vis, parent, scope) {
            return Err(PathError {
                code: Code::PRIVATE_ITEM,
                message: format!("module `{module_name}` is private"),
            });
        }
        let name = leaf.alias.clone().unwrap_or_else(|| module_name.clone());
        // `{self}` names the module and nothing else: where a function shares the
        // module's name, rustc still binds only the module, and `b()` is then
        // "expected function, found module `b`".
        return Ok((Target { module: Some(child.module), defs: Vec::new(), variants: Vec::new() }, name));
    }
    let Some((last, path)) = segments.split_last() else {
        return Err(PathError { code: Code::UNRESOLVED_IMPORT, message: "unresolved import".to_owned() });
    };
    let scope = export_scope(res, from, vis)?;
    let module = leaf_modules(res, store, from, path, leaf.leading_colon)?;
    let name = leaf.alias.clone().unwrap_or_else(|| last.clone());
    if let Some(child) = res.child(store, module, last) {
        // A module the `use` itself cannot see is rustc's E0603. One it can see but
        // the re-export's own reach cannot is a *widening* — `E0364`/`E0365` — which
        // is why the widening test comes before the reach test.
        if !res.visible(&child.vis, module, from) {
            return Err(PathError { code: Code::PRIVATE_ITEM, message: format!("module `{last}` is private") });
        }
        // A re-export may not reach wider than the module it re-exports: rustc's
        // `E0365`, decided by what the two visibilities reach rather than by the
        // keyword — `pub(super)` on a module of a top-level module reaches the whole
        // crate, so `pub(crate) use` of it widens nothing.
        if wider_than(res, vis, from, &child.vis, module) {
            // A name this module already holds is a conflict first: rustc reports the
            // collision before the widening it would also cause.
            if name_held_here(res, store, from, &name) {
                return Err(PathError {
                    code: Code::IMPORT_CONFLICT,
                    message: format!("the name `{name}` is defined multiple times"),
                });
            }
            return Err(PathError {
                code: Code::RE_EXPORT_MODULE,
                message: format!("`{last}` is only public within the crate, and cannot be re-exported outside"),
            });
        }
        if !res.visible(&child.vis, module, scope) {
            return Err(PathError { code: Code::PRIVATE_ITEM, message: format!("module `{last}` is private") });
        }
        // A module may share its name with a function or a type, and one `use` binds
        // both: returning only the module would make `x::f()` resolve and `x()` fail.
        // The twins carry their *own* visibility — rustc neither widens nor refuses
        // them here, it binds them as they are declared.
        let defs = holders(res, store, module, last);
        return Ok((Target { module: Some(child.module), defs, variants: Vec::new() }, name));
    }
    let defs = holders(res, store, module, last);
    if !defs.is_empty() {
        for def in &defs {
            let Some(entry) = binding_of(res, store, module, last, *def) else { continue };
            if !res.visible(&entry.vis, module, from) {
                return Err(PathError {
                    code: Code::PRIVATE_ITEM,
                    message: format!("{} `{last}` is private", noun_of(res, store, entry.def)),
                });
            }
            if wider_than(res, vis, from, &entry.vis, module) {
                // The name the *import* binds, not the one the path ends with: an
                // alias makes them different, and it is the bound name that can
                // collide with something declared here.
                if name_held_here(res, store, from, &name) {
                    return Err(PathError {
                        code: Code::IMPORT_CONFLICT,
                        message: format!("the name `{last}` is defined multiple times"),
                    });
                }
                return Err(widening_error(store, entry.def, last));
            }
            if !res.visible(&entry.vis, module, scope) {
                return Err(PathError {
                    code: Code::PRIVATE_ITEM,
                    message: format!("{} `{last}` is private", noun_of(res, store, entry.def)),
                });
            }
        }
        return Ok((Target { module: None, defs, variants: Vec::new() }, name));
    }
    // `use alloc::vec::Vec;` and its `String`/`Box` siblings: the three are
    // builtins of this build rather than declarations, so the import binds nothing
    // and the name keeps resolving through the same prelude fallback a bare `Vec`
    // uses. Restricting it to the module that really carries the name keeps
    // `use crate::vec::Vec;` on a crate's own empty module an error.
    if builtin_type_import(res, module, last) {
        return Ok((Target { module: None, defs: Vec::new(), variants: Vec::new() }, name));
    }
    // `use alloc::format;`, `use core::{concat, stringify};`: a `use` whose last
    // segment names a macro this build expands. A macro is a name in a namespace of
    // its own, and expansion answers the invocation by that name, so the import
    // binds nothing — the shape [`builtin_type_import`] gives `Vec`. Only a floor
    // module may answer this: a name missing from a crate's own module is the
    // crate's own mistake, and rustc's `E0432` is the truth about it.
    if res.is_floor(module) && busty_syntax::is_builtin_macro(last) {
        return Ok((Target { module: None, defs: Vec::new(), variants: Vec::new() }, name));
    }
    // `use dep::name;` for a `#[macro_export]` macro `dep`'s image carried the arms
    // of. A macro is a name in a namespace of its own — there is no item row to
    // bind, and no def the rest of this crate could reach it through — so the
    // import binds nothing here and expansion has already registered the arms under
    // the bound name, which is where an invocation of it is answered.
    if res.extern_macro_with_arms(module, last) {
        return Ok((Target { module: None, defs: Vec::new(), variants: Vec::new() }, name));
    }
    // `pub use anyhow as format_err;` — an import of a macro *this* crate wrote.
    // A `#[macro_export]` definition is a name at the crate root's macro
    // namespace whoever wrote it (anyhow's `anyhow` lives in `src/macros.rs` and
    // is still `crate::anyhow`), and a plain `macro_rules!` is a name in its own
    // module. Either way the import binds the macro and nothing else: there is no
    // item row, so nothing is bound here and expansion has already put the arms
    // under the bound name.
    // `use local as other;` — a bare name, which is the module's own textual
    // scope, so the macro may be written there without any re-export.
    if path.is_empty() && res.macro_named(module, last) {
        return Ok((Target { module: None, defs: Vec::new(), variants: Vec::new() }, name));
    }
    // A qualified path — `use crate::name;`, `use crate::m::mac;` — reaches a
    // macro only where the module it walks to *re-exports* the name:
    // `#[macro_export]` at the crate root, or a `use` there that binds it
    // (`pub(crate) use mac;`, `pub(crate) use mac as other;`). A `macro_rules!` a
    // module writes and does not re-export is not path-addressable — rustc's
    // `E0432` — so this asks for a binding, not for a definition.
    if res.macro_reexported(store, module, last, from) {
        return Ok((Target { module: None, defs: Vec::new(), variants: Vec::new() }, name));
    }
    if res.macro_alias_too_deep(store, module, last, from) {
        return Err(PathError {
            code: Code::UNSUPPORTED,
            message: format!(
                "a `use` that reaches `{last}` through more than {ALIAS_DEPTH_LIMIT} re-exports is not implemented in this build"
            ),
        });
    }
    if res.macro_alias_hidden(store, module, last, from) {
        return Err(PathError {
            code: Code::PRIVATE_ITEM,
            message: format!("macro import `{last}` is private"),
        });
    }
    let mut written: Vec<String> = path.to_vec();
    written.push(last.clone());
    // `use core::arch::asm;` imports a builtin *macro*, not an item: expansion
    // owns the invocation, so the import binds nothing — the same shape
    // [`builtin_type_import`] gives `Vec` — and the name must not be refused as an
    // absent `core::arch` intrinsic the way a vector op is.
    if written.len() == 3
        && (written[0] == "core" || written[0] == "std")
        && written[1] == "arch"
        && written[2] == "asm"
    {
        return Ok((Target { module: None, defs: Vec::new(), variants: Vec::new() }, name));
    }
    // `core::arch` is different from the rest of the floor: its content is a
    // *declared* subset, so a name missing from it is one this build chose not
    // to lower rather than one the crate mistyped. Refused by name and with the
    // reason, ahead of the shipped-module sentence the floor gives, because that
    // one says the item is missing and this one says why it is missing, so a
    // vector op keeps the message that names it rather than the module's.
    if let Some(intrinsic) = arch_intrinsic(&written) {
        return Err(PathError { code: Code::UNSUPPORTED, message: arch_intrinsic_message(intrinsic) });
    }
    // A path into a crate this build *did* read metadata for: the item may be one
    // the dependency exports and the image cannot carry, and that is the one case
    // where "unresolved import" is a false statement — rustc accepts the program.
    // The shape that withheld it is named, and a name the dependency does not
    // export at all stays rustc's E0432.
    if let Some(reason) = res.extern_reason(module, last) {
        return Err(PathError { code: Code::UNSUPPORTED, message: reason });
    }
    if res.is_floor(module) {
        // The module is one this compiler ships and the item is one it has not
        // built: refused by name, so the next crate's first blocker says which
        // item the compiler is missing rather than "unresolved import".
        return Err(PathError {
            code: Code::UNSUPPORTED,
            message: format!(
                "an import of `{}` is not implemented in this build: `{}` ships as a module and `{}` is not built in it yet{}",
                written.join("::"),
                res.module_name(module),
                last,
                not_built_reason(&written.join("::"))
            ),
        });
    }
    // A name under `std` that this build does not declare at all: the library here
    // is the prelude's own plus the floor's modules, and rustc would resolve the
    // rest from a sysroot this build reads nothing of. Refused by name rather than
    // reported unresolved, which would claim rustc refuses a program it accepts.
    if written.len() > 1 && written[0] == "std" {
        return Err(PathError {
            code: Code::UNSUPPORTED,
            message: format!(
                "a `std` path this build does not declare is not implemented in this build: `{}`",
                written.join("::")
            ),
        });
    }
    Err(PathError { code: Code::UNRESOLVED_IMPORT, message: format!("unresolved import `{}`", written.join("::")) })
}

/// Whether `use <module>::<last>;` names one of the three collection types this
/// build provides as builtins, in the module that really carries it.
/// The builtin a written *type path* names, when the path is the one rustc's own
/// module puts it in: `std::boxed::Box`, `alloc::boxed::Box` and the `Vec` sibling.
/// [`builtin_type_import`] already answers the `use` spelling of the same names; a
/// path is that name written at the point of use, and rustc resolves both.
/// `memchr`'s `cow.rs` writes `alloc::boxed::Box<[u8]>` as a field.
///
/// `String` is absent on purpose: it takes no arguments, so a written path to it is
/// resolved by a different site, and this rule would claim a spelling it does not
/// answer.
pub fn builtin_path_name(name: &str) -> Option<&'static str> {
    match name {
        "std::boxed::Box" | "alloc::boxed::Box" | "__busty_alloc_crate::boxed::Box" => Some("Box"),
        "std::vec::Vec" | "alloc::vec::Vec" | "__busty_alloc_crate::vec::Vec" => Some("Vec"),
        _ => None,
    }
}

fn builtin_type_import(res: &Resolution, module: ModuleId, last: &str) -> bool {
    builtin_carried_by(res, module, last)
}

/// Whether `module` is the module rustc declares `name` in: `Vec` in `vec`, `Box`
/// in `boxed`, `String` in `string`, under either sysroot root.
///
/// The test is the module, not the spelling, because one module has several
/// spellings — `alloc::vec`, `std::vec`, and whatever a crate's own `use` binds
/// the module to — and every one of them names the same builtin. A crate's own
/// module of the same name is not a root this compiler ships, so it does not
/// answer here and its `Vec` stays the crate's own type.
fn builtin_carried_by(res: &Resolution, module: ModuleId, name: &str) -> bool {
    let module_name = res.module_name(module);
    let Some((root, tail)) = module_name.split_once("::") else { return false };
    if root != "std" && root != "alloc" {
        return false;
    }
    match name {
        "Vec" => tail == "vec",
        "Box" => tail == "boxed",
        "String" => tail == "string",
        _ => false,
    }
}

/// The builtin collection type a written path names, when the path is one of the
/// three reached through the module that really carries it: `alloc::vec::Vec`,
/// `std::vec::Vec`, and the same under a crate's own alias — `use alloc::vec;`
/// then `vec::Vec<T>` is the name written at the point of use, and rustc resolves
/// it to the one type.
///
/// A path is read through modules and the last segment is an item of the module
/// it lands in; for these three there is no item row to land on (they are
/// builtins this compiler models without a declaration), so the walk would report
/// the name missing in a module that really carries it.
pub fn builtin_type_path(res: &Resolution, store: &Store, from: ModuleId, segments: &[String]) -> Option<&'static str> {
    if segments.len() < 2 {
        return None;
    }
    // `start` may consume more than one segment — a leading `::` names a crate in
    // two — so the item and its module prefix are read from what it left.
    let (start, consumed) = res.start(store, from, segments, false, Span::DUMMY).ok()?;
    let (last, prefix) = segments[consumed.min(segments.len())..].split_last()?;
    let module = res.walk_modules(store, start, prefix, from).ok()?;
    builtin_carried_by(res, module, last).then(|| match last.as_str() {
        "Vec" => "Vec",
        "Box" => "Box",
        _ => "String",
    })
}

/// The builtin collection type a written *type* names, in any spelling: the
/// absolute path ([`builtin_path_name`]) or one reached through a crate's module
/// alias ([`builtin_type_path`]).
pub fn builtin_type_spelling(res: &Resolution, store: &Store, from: ModuleId, name: &str) -> Option<&'static str> {
    if let Some(bare) = builtin_path_name(name) {
        return Some(bare);
    }
    if !name.contains("::") {
        return None;
    }
    let segments: Vec<String> = name.split("::").map(str::to_owned).collect();
    builtin_type_path(res, store, from, &segments)
}

fn export_scope(res: &Resolution, from: ModuleId, vis: &Vis) -> Result<ModuleId, PathError> {
    match vis {
        Vis::Public | Vis::Crate => Ok(CRATE_ROOT),
        Vis::Super => res.module(from).parent.ok_or_else(|| PathError {
            code: Code::RESOLVE_FAILED,
            message: "too many leading `super` keywords".to_owned(),
        }),
        Vis::Private | Vis::SelfOnly | Vis::In(_) => Ok(from),
    }
}

fn leaf_modules(
    res: &Resolution,
    store: &Store,
    from: ModuleId,
    path: &[String],
    leading: bool,
) -> Result<ModuleId, PathError> {
    let (start, consumed) = res.start(store, from, path, leading, Span::DUMMY).map_err(|error| {
        // In a `use`, a leading `::` that names no crate is an unresolved import,
        // not a path that failed to resolve — rustc keeps those codes apart.
        if leading && error.code == Code::RESOLVE_FAILED && !error.message.starts_with("global paths") {
            PathError {
                code: Code::UNRESOLVED_IMPORT,
                message: format!("unresolved import `::{}`", path.first().cloned().unwrap_or_default()),
            }
        } else {
            error
        }
    })?;
    let mut module = start;
    let mut written: Vec<String> = path[..consumed].to_vec();
    for segment in &path[consumed..] {
        written.push(segment.clone());
        match res.child(store, module, segment) {
            Some(child) => {
                if !res.visible(&child.vis, module, from) {
                    return Err(PathError { code: Code::PRIVATE_ITEM, message: format!("module `{segment}` is private") });
                }
                module = child.module;
            }
            None if written.len() == 1 && consumed == 0 => {
                // A `use` path's first segment can name a crate: `use dep::x;`
                // written in a *nested* module still reaches the dependency, which
                // is why a `use` written below the crate root is not resolved
                // against the module it sits in. A plain local module needs
                // `crate::` there, and rustc says so too.
                if let Some(root) = res.crate_root_named(store, segment) {
                    module = root;
                    continue;
                }
                // A crate this build loaded no image for: `use std::fmt;` is a crate
                // this compiler ships, and one it has no image of is refused by name
                // rather than reported unresolved, which would claim rustc refuses a
                // program it accepts.
                return Err(PathError {
                    code: Code::UNSUPPORTED,
                    message: format!(
                        "an import from crate `{}` is not implemented in this build: it resolves its own crate and reads no crate's metadata",
                        written[0]
                    ),
                });
            }
            // A path that runs into a shipped module is a surface this build has
            // not built yet, not a name the crate mistyped: said so by the full
            // path rather than as an unresolved import rustc would accept.
            None if res.is_floor(module) => {
                return Err(PathError {
                    code: Code::UNSUPPORTED,
                    message: format!(
                        "an import of `{}` is not implemented in this build: `{}` ships as a module and its items are not built yet",
                        written.join("::"),
                        res.module_name(module)
                    ),
                })
            }
            None => {
                // A name under `std` that this build does not declare: the
                // library's surface here is the prelude's own (`io`, `fs`, `str`,
                // `result`, `option`), and rustc would resolve the rest from a
                // sysroot this build reads nothing of. Refused by name rather than
                // reported unresolved, which would claim rustc refuses a program it
                // accepts.
                if written.len() > 1 && written[0] == "std" {
                    return Err(PathError {
                        code: Code::UNSUPPORTED,
                        message: format!(
                            "a `std` path this build does not declare is not implemented in this build: `{}`",
                            written.join("::")
                        ),
                    });
                }
                return Err(PathError {
                    code: Code::UNRESOLVED_IMPORT,
                    message: format!("unresolved import `{}`", written.join("::")),
                })
            }
        }
    }
    Ok(module)
}

/// One `use` path whose last segment names a variant of the enum its parent
/// segments name, and everything binding it needs: the module the type was found
/// in, that type's own visibility, the def and the variant's index.
struct VariantLeaf {
    at: ModuleId,
    ty_name: String,
    def: DefId,
    index: u32,
    vis: Vis,
}

fn variant_leaf(
    res: &Resolution,
    store: &Store,
    from: ModuleId,
    segments: &[String],
    leading: bool,
) -> Option<VariantLeaf> {
    let (last, path) = segments.split_last()?;
    let (ty_name, modules) = path.split_last()?;
    let at = leaf_modules(res, store, from, modules, leading).ok()?;
    let entry = res.binding(store, at, ty_name, Namespace::Type)?;
    let (_, variants) = res.enum_variants.iter().find(|(seen, _)| *seen == entry.def)?;
    let index = variants.iter().position(|variant| variant == last)?;
    Some(VariantLeaf { at, ty_name: ty_name.clone(), def: entry.def, index: index as u32, vis: entry.vis.clone() })
}

fn bind(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    name: &str,
    target: Target,
    vis: &Vis,
    span: Span,
    diags: &mut Diags,
) {
    let imported = true;
    // An anonymous import (`use a::Trait as _`) binds no name a program can
    // spell, so two of them never collide — rustc's rule, and proc-macro2's
    // `ToOwned as _` beside `ToString as _`. The defs still bind, under a
    // synthetic name no source path can write (a control character never
    // starts an identifier here), because bringing the trait into scope is
    // the whole point of the import: `trait_in_scope` reads the binding by
    // def, not by name.
    if name == "_" {
        for def in target.defs {
            let synthetic = store.intern_str(&format!("\u{1}anon_{}_{def}", module as u32));
            let namespaces: &[Namespace] = if res.traits.iter().any(|decl| decl.def == def)
                || matches!(kind_of(store, def), def_kind::STRUCT | def_kind::UNION | def_kind::ENUM | def_kind::TRAIT)
            {
                &[Namespace::Type]
            } else if matches!(kind_of(store, def), def_kind::FN | def_kind::METHOD | def_kind::CONST) {
                &[Namespace::Value]
            } else {
                &[]
            };
            for ns in namespaces {
                let entry = Name { name: synthetic, def, vis: vis.clone(), imported: true, owner: None };
                if *ns == Namespace::Type {
                    res.modules.modules[module as usize].types.push(entry);
                } else {
                    res.modules.modules[module as usize].values.push(entry);
                }
            }
        }
        if let Some(child) = target.module {
            let synthetic = store.intern_str(&format!("\u{1}anonmod_{module}_{child}"));
            res.modules.modules[module as usize].children.push(Child { name: synthetic, module: child, vis: vis.clone(), imported });
        }
        return;
    }
    let name_id = store.intern_str(name);
    // The module first: it lives in the type namespace, so a *type* of that name
    // collides with it and a value does not — `use a::x` naming a function next to
    // `use b::x` naming a module is legal, and two imports of one module are E0252.
    if let Some(child) = target.module {
        if let Some(existing) = res.child(store, module, name) {
            let code = collides_existing_child(existing);
            diags.error(code, span, format!("the name `{name}` is defined multiple times"));
            return;
        }
        if let Some(existing) = res.binding(store, module, name, Namespace::Type) {
            // Two imports of one name are E0252 whichever of them names the module;
            // an item declared here holding the name is E0255.
            let code = if existing.imported { Code::DUPLICATE_IMPORT } else { Code::IMPORT_CONFLICT };
            diags.error(code, span, format!("the name `{name}` is defined multiple times"));
            return;
        }
        res.modules.modules[module as usize].children.push(Child {
            name: name_id,
            module: child,
            vis: vis.clone(),
            imported,
        });
    }
    for def in target.defs {
        bind_item(store, res, module, name, name_id, def, vis, span, diags);
    }
    for (def, index) in target.variants {
        bind_variant(store, res, module, name, def, index, span, diags);
    }
}

/// Bind one enum variant an explicit `use` named, in the value namespace.
///
/// A variant has no def of its own, so it is held in the variant table rather
/// than in a `Name` row, and a reader of a bare name asks
/// [`Resolution::variant_binding`] for it and for a glob's alike. The name is
/// already the leaf's own: the enum's visibility was decided where the leaf
/// resolved, and an alias was applied there.
fn bind_variant(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    name: &str,
    def: DefId,
    index: u32,
    span: Span,
    diags: &mut Diags,
) {
    if let Some(existing) = res.binding(store, module, name, Namespace::Value) {
        let code = if existing.imported { Code::DUPLICATE_IMPORT } else { Code::IMPORT_CONFLICT };
        diags.error(code, span, format!("the name `{name}` is defined multiple times"));
        return;
    }
    if res.variant_imported(module, name) {
        diags.error(Code::DUPLICATE_IMPORT, span, format!("the name `{name}` is defined multiple times"));
        return;
    }
    res.variant_imports.push((module, name.to_owned(), def, index));
}

fn holders(res: &Resolution, store: &Store, module: ModuleId, name: &str) -> Vec<DefId> {
    let mut defs: Vec<DefId> = Vec::new();
    for ns in [Namespace::Type, Namespace::Value] {
        if let Some(entry) = res.binding(store, module, name, ns) {
            if !defs.contains(&entry.def) {
                defs.push(entry.def);
            }
        }
    }
    defs
}

fn binding_of<'a>(res: &'a Resolution, store: &Store, module: ModuleId, name: &str, def: DefId) -> Option<&'a Name> {
    [Namespace::Type, Namespace::Value]
        .into_iter()
        .filter_map(|ns| res.binding(store, module, name, ns))
        .find(|entry| entry.def == def)
}

fn wider_than(res: &Resolution, vis: &Vis, from: ModuleId, item_vis: &Vis, at: ModuleId) -> bool {
    let ours = reach(res, vis, from);
    let theirs = reach(res, item_vis, at);
    match (ours, theirs) {
        // `pub` reaches everything, and only `pub` does.
        (None, None) => false,
        (None, Some(_)) => true,
        (Some(_), None) => false,
        (Some(ours), Some(theirs)) => ours != theirs && res.modules.is_ancestor(ours, theirs),
    }
}

fn reach(res: &Resolution, vis: &Vis, from: ModuleId) -> Option<ModuleId> {
    match vis {
        Vis::Public => None,
        Vis::Crate | Vis::In(_) => Some(CRATE_ROOT),
        Vis::Super => res.module(from).parent.or(Some(from)),
        Vis::Private | Vis::SelfOnly => Some(from),
    }
}

fn name_held_here(res: &Resolution, store: &Store, module: ModuleId, name: &str) -> bool {
    res.child(store, module, name).is_some()
        || [Namespace::Type, Namespace::Value].into_iter().any(|ns| {
            res.binding(store, module, name, ns).is_some_and(|entry| !entry.imported)
        })
}

fn widening_error(store: &Store, def: DefId, name: &str) -> PathError {
    let code = if kind_of(store, def) == def_kind::MOD { Code::RE_EXPORT_MODULE } else { Code::RE_EXPORT_ITEM };
    PathError {
        code,
        message: format!("`{name}` is only public within the crate, and cannot be re-exported outside"),
    }
}

fn bind_item(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    name: &str,
    name_id: u32,
    def: DefId,
    vis: &Vis,
    span: Span,
    diags: &mut Diags,
) {
    {
        {
            // The namespaces the item lives in: a struct is a type, a unit struct
            // is a type and a value, and a function is a value. A `use` of it binds
            // every one of them, as rustc does. A module-level `const` and a
            // `static` are values like a function: a crate that keeps its tables in
            // one module reads them through a `use` as often as through a path.
            let mut namespaces: Vec<Namespace> = Vec::new();
            match kind_of(store, def) {
                def_kind::STRUCT | def_kind::UNION | def_kind::ENUM | def_kind::TRAIT => namespaces.push(Namespace::Type),
                def_kind::FN | def_kind::METHOD | def_kind::CONST => namespaces.push(Namespace::Value),
                // A type alias is a type-namespace name; an import binds it and a
                // use of the bound name expands through the alias like a path does.
                // A `pub type First<T> = <T as Pair>::First;` imported and used with
                // a concrete argument is `serde_core`'s `First`, and the projection
                // normalise reads it once the self type is settled.
                def_kind::ALIAS => namespaces.push(Namespace::Type),
                _ => {}
            }
            // A `trait` is a type-namespace name like a struct: `use core::fmt::Display;`
            // binds it, and rustc lets a trait be imported and re-exported. A row
            // this pass synthesised has no `TRAIT` kind, so the trait table is what
            // decides for it; a declared one is already in the namespace above, and
            // pushing it twice would bind the name twice and turn the next import of
            // it into a duplicate.
            if !namespaces.contains(&Namespace::Type) && res.traits.iter().any(|decl| decl.def == def) {
                namespaces.push(Namespace::Type);
            }
            if res.unit_structs.contains(&def) {
                namespaces.push(Namespace::Value);
            }
            if namespaces.is_empty() {
                // Every def a `use` can name has a namespace: a module binds
                // through `target.module` above, and a function, a type, a trait
                // and a module-level value each have their own. A def kind that
                // reaches here is a hole in this table, not a construct to refuse
                // by name — this compiler not implementing a surface is said with
                // `BUSTY002`, and this is not that.
                diags.error(
                    Code::NOT_BUILT,
                    span,
                    format!("an import of `{name}` names a def with no namespace ({})", kind_of(store, def)),
                );
                return;
            }
            // A name already bound here: rustc's E0255 when an item holds it and
            // E0252 when another import does — the same item imported twice under
            // one name included, which rustc refuses like any other duplicate.
            let mut collides: Option<Code> = None;
            for ns in &namespaces {
                if let Some(existing) = res.binding(store, module, name, *ns) {
                    let code = if existing.imported { Code::DUPLICATE_IMPORT } else { Code::IMPORT_CONFLICT };
                    collides = Some(code);
                }
            }
            // A module of that name holds it too, in the type namespace, and two
            // imports of one name are E0252 whichever of them is the module.
            if namespaces.contains(&Namespace::Type) {
                if let Some(existing) = res.child(store, module, name) {
                    let code = if existing.imported { Code::DUPLICATE_IMPORT } else { Code::IMPORT_CONFLICT };
                    collides = Some(code);
                }
            }
            if let Some(code) = collides {
                diags.error(code, span, format!("the name `{name}` is defined multiple times"));
                return;
            }
            for ns in namespaces {
                let entry = Name { name: name_id, def, vis: vis.clone(), imported: true, owner: None };
                if ns == Namespace::Type {
                    res.modules.modules[module as usize].types.push(entry);
                } else {
                    res.modules.modules[module as usize].values.push(entry);
                }
            }
        }
    }
}

fn collides_existing_child(child: &Child) -> Code {
    if child.imported { Code::DUPLICATE_IMPORT } else { Code::IMPORT_CONFLICT }
}

fn visibility_is_plain(res: &Resolution, vis: &Vis, at: ModuleId, span: Span, diags: &mut Diags) -> bool {
    match vis {
        Vis::In(path) => {
            refusal(diags, span, &format!("`pub(in {path})` (this build has `pub`, `pub(crate)` and `pub(super)`)"));
            false
        }
        Vis::Super if res.module(at).parent.is_none() => {
            diags.error(Code::RESOLVE_FAILED, span, "too many leading `super` keywords");
            false
        }
        _ => true,
    }
}

fn refusal(diags: &mut Diags, span: Span, what: &str) {
    diags.error(Code::UNSUPPORTED, span, format!("{what} is not implemented in this build"));
}

/// The item kind an attribute sits on. `#[repr]` is the one attribute whose answer
/// depends on it: a struct's layout is the backend's field order, which is C's,
/// while an enum here is a tag and a payload, which is not any `repr` rustc writes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape<'a> {
    Fn,
    Struct { fields: usize },
    Enum,
    /// A trait declaration, with the type and const parameters it wrote: the
    /// payload of `#[diagnostic::on_unimplemented]` interpolates them by name, so
    /// judging that attribute is judging it against this list.
    Trait { params: &'a [String] },
    Impl,
    Mod,
    Use,
    /// An item without one of the shapes above: a `static`, a `macro_rules!`, a
    /// `type`. Its attributes are judged like any other item's, so none of them is
    /// dropped without a verdict.
    Item,
}

impl Shape<'_> {
    fn describe(self) -> &'static str {
        match self {
            Shape::Fn => "a function",
            Shape::Struct { .. } => "a struct",
            Shape::Enum => "an enum",
            Shape::Trait { .. } => "a trait",
            Shape::Impl => "an `impl` block",
            Shape::Mod => "a `mod` item",
            Shape::Use => "a `use` declaration",
            Shape::Item => "this item",
        }
    }
}

/// The payload a trait declaration's `#[diagnostic::on_unimplemented(…)]` carries,
/// read from the attribute the item was written with.
///
/// Read here rather than at the failure site because `register_trait` is where the
/// declaration is still whole: the payload has already been judged by [`classify`]
/// (the grammar, and each `{…}` against the trait's own parameters), so anything
/// this returns is a payload this build can print.
fn on_unimplemented_of(attrs: &busty_syntax::Attrs) -> Option<busty_syntax::OnUnimplemented> {
    attrs.get("diagnostic::on_unimplemented").and_then(busty_syntax::Attr::on_unimplemented)
}

/// What this build does with one attribute. The rule is what the attribute
/// *decides*, not what it is called:
///
/// - an attribute that decides what the program means is **honoured** when this
///   build already is that thing (`#[repr(C)]` on a struct: the backend lays
///   fields out in declaration order with their natural alignment), and
///   **refused by name** when it is not;
/// - an attribute that decides diagnostics, a lint level, a formatter's mind or a
///   codegen hint decides nothing a single-crate build observes, so it is
///   **accepted and said out loud** rather than dropped silently;
/// - an attribute this build has never heard of is **refused by name**, because an
///   attribute nobody classified is exactly the class refusal that used to stop
///   every crate at its first `#[inline]` — and dropping one would compile a
///   program the source did not write.
///
/// `Applied` is the third answer for an attribute that decides nothing about the
/// program and is *used* anyway: the one member of the `diagnostic` namespace that
/// carries what a failed bound prints. It is reported rather than kept quiet —
/// a diagnostic that changed text is a thing a reader should be able to find in
/// the output — and it is not `Ignored`, whose own line would then claim the
/// payload was read and not applied while it was.
enum Verdict {
    Honoured,
    Ignored(&'static str),
    Applied(&'static str),
    Refused(&'static str),
}

fn classify(attr: &busty_syntax::Attr, shape: Shape<'_>) -> Verdict {
    let path = attr.path.as_str();
    // A lint tool's own attribute (`#[clippy::has_significant_drop]`) and a
    // formatter's (`#[rustfmt::skip]`) are instructions to that tool.
    if path.starts_with("rustfmt::") {
        return Verdict::Ignored("it is a formatter instruction");
    }
    if path.starts_with("clippy::") {
        return Verdict::Ignored("it is a lint tool's own annotation");
    }
    // The `diagnostic` namespace is rustc's: its members change what a *failed
    // bound* prints and nothing about the program, which is why the one this
    // build reads is accepted rather than refused. A member it has never heard of
    // is refused by name like any other attribute nobody classified — rustc only
    // warns about one, and a warning is exactly the silent acceptance this build
    // does not do.
    if let Some(member) = path.strip_prefix("diagnostic::") {
        return match (member, shape) {
            ("on_unimplemented", Shape::Trait { params }) => match attr.on_unimplemented() {
                Some(payload) if payload.placeholders_are_known(params) => {
                    Verdict::Applied("the text it carries is what a failed bound on this trait prints")
                }
                Some(_) => Verdict::Refused(
                    "a payload whose `{…}` is not `Self` or one of this trait's own parameters",
                ),
                None => Verdict::Refused(
                    "a payload that is not a list of `message`, `label` and `note` string items",
                ),
            },
            ("on_unimplemented", _) => Verdict::Refused(
                "`#[diagnostic::on_unimplemented]` on an item that is not a trait declaration",
            ),
            // A note withheld from one diagnostic: a bound that fails on this impl
            // is reported without rustc's "consider recommending" hint. This build
            // recommends no impl, so there is no hint to withhold — the attribute
            // decides nothing it observes, which is what `Ignored` says.
            ("do_not_recommend", _) => {
                Verdict::Ignored("this build suggests no impl, so there is no recommendation to withhold")
            }
            (_, _) => Verdict::Refused("this attribute of the `diagnostic` namespace"),
        };
    }
    match path {
        // The crate's own lints: this build has none, so a level changes no
        // diagnostic.
        "allow" | "warn" | "deny" | "forbid" | "expect" => {
            Verdict::Ignored("this build does not implement lint levels")
        }
        // Codegen hints. Each function is its own object in this build and the
        // linker does not inline across them, so nothing here observes inlining,
        // code placement or a caller location.
        "inline" => Verdict::Ignored("this build emits one object per function, so inlining is not a decision it makes"),
        "cold" => Verdict::Ignored("this build does not profile or lay out code sections"),
        "track_caller" => Verdict::Ignored("this build's panics carry no caller location"),
        // Diagnostic-only annotations.
        "deprecated" | "must_use" => Verdict::Ignored("this build emits no lint or use-site warning"),
        // `diagnostic` is a namespace of attributes (`diagnostic::on_unimplemented`),
        // not an attribute of its own: rustc cannot find one by that name either.
        "diagnostic" => Verdict::Refused("a namespace rather than an attribute, so the name alone decides nothing"),
        // Test metadata. `#[test]` and `#[ignore]` are honoured: the `--test`
        // build finds the functions they mark and runs the ones not ignored, and
        // an ordinary build keeps the function as rustc does. `#[should_panic]`
        // is not: a panic runs the frames' glue and ends the process, and there is
        // no `catch_unwind` for a harness to hold one.
        "test" | "ignore" => Verdict::Honoured,
        "should_panic" => Verdict::Ignored("a panic ends the process and there is no `catch_unwind` to hold it"),
        "bench" => Verdict::Ignored("this build runs no benchmarks"),
        // A crate-export annotation. `#[macro_export]` is honoured inside the crate:
        // it puts the macro in the crate root's macro namespace, so a bare `name!()`
        // reaches it from any module after its definition. The rest decide nothing
        // outside the crate being compiled.
        "macro_export" => Verdict::Honoured,
        "automatically_derived" | "non_exhaustive" | "doc"
        | "allow_internal_unstable" | "rustc_std_internal_symbol" | "rustc_builtin_macro" => {
            Verdict::Ignored("it decides nothing when one crate is compiled on its own")
        }
        // Layout. A struct's LLVM type here is `{ fields in declaration order }`
        // with each field's natural alignment, which is `#[repr(C)]`'s layout; a
        // one-field struct's layout is its field, which is `#[repr(transparent)]`'s.
        "repr" => {
            let terms: Vec<&str> = attr.args.split(',').map(str::trim).collect();
            match shape {
                Shape::Struct { .. } => {
                    // `align(N)` is a promise about the address a value is placed
                    // at, and a promise is readable: `align_of` and `size_of` both
                    // answer a type's layout here, so `align(N)` is carried onto the
                    // ADT (`repr_align` reads the same text) and honoured, exactly
                    // as `repr(C)`'s field order already is.
                    // `packed` is not: it promises field *offsets*, which is the
                    // layout the backend writes.
                    for term in &terms {
                        match *term {
                            "C" => {}
                            // rustc's rule is "at most one non-trivial field", not
                            // "exactly one field": a trailing `#[repr(transparent)]`
                            // beside a 1-ZST such as `()` changes no byte, and a
                            // fieldless transparent struct is a zero-sized type rustc
                            // accepts. The count of non-trivial fields needs the field
                            // types, so it is verified where they are laid out
                            // (`transparent_layout`), and the shape this pass *can*
                            // see — transparency beside another hint — is refused
                            // above, in rustc's `E0692`.
                            "transparent" => {}
                            // The argument tokens are spaced (`align (8)`), so the
                            // term is matched on its name and its parentheses, not
                            // on a spelling nobody writes.
                            _ if term.starts_with("align") && term.ends_with(')') => {
                                let inner = term
                                    .trim_start_matches("align")
                                    .trim()
                                    .trim_start_matches('(')
                                    .trim_end_matches(')')
                                    .trim();
                                match inner.parse::<u64>() {
                                    // rustc's E0589, "invalid alignment value:
                                    // not a power of two": a value with no
                                    // alignment at all is not a layout a program
                                    // can own. Refused on the same rule, from the
                                    // same pass, with this build's own text.
                                    Ok(n) if n.is_power_of_two() => {}
                                    _ => {
                                        return Verdict::Refused(
                                            "a `#[repr(align(N))]` whose N is not a power of two",
                                        )
                                    }
                                }
                            }
                            _ => {
                                return Verdict::Refused(
                                    "this layout: a struct's fields are laid out in declaration order with their natural alignment, so a packed field would be a different type",
                                )
                            }
                        }
                    }
                    Verdict::Honoured
                }
                // `#[repr(usize)]` on a fieldless enum asks for a discriminant as
                // wide as a machine word, which is the tag this build already
                // writes: a fieldless enum here is one integer, and on this host
                // `usize` is that integer's width. Accepted and said out loud
                // rather than refused, because there is no layout it asks for that
                // this build does not already produce.
                Shape::Enum if attr.args.trim() == "usize" => Verdict::Ignored(
                    "this build's fieldless enum is one machine-word tag, which is the width `repr(usize)` asks for",
                ),
                // A narrower integer repr (`#[repr(u8)]` on anstyle's
                // `AnsiColor`) asks for a tag one byte wide. This build writes
                // a machine-word tag whatever the repr asks for, so the width
                // is the one divergence accepted here, and it is said out loud:
                // `size_of` on such an enum answers the word width, where
                // rustc answers the repr's. The discriminant's value — every
                // cast and comparison — is the repr's either way.
                Shape::Enum
                    if matches!(
                        attr.args.trim(),
                        "u8" | "u16" | "u32" | "u64" | "i8" | "i16" | "i32" | "i64"
                    ) =>
                {
                    Verdict::Ignored(
                        "this build writes a machine-word tag whatever width `#[repr]` asks for, so `size_of` on this enum answers the word width rather than the repr's",
                    )
                }
                _ => Verdict::Refused("a `#[repr]` on this item: this build sets enum and function layout itself"),
            }
        }
        // A symbol, a section, a linker name or a global allocator decides how the
        // program is built and linked, not what it means: this build names and
        // places its own symbols and has one allocator.
        "no_mangle" | "export_name" | "link_section" | "link_name" | "global_allocator" | "panic_handler"
        | "used" | "start" | "thread_local" | "instruction_set" | "naked" => {
            Verdict::Refused("a symbol, section, allocator: this build names and places its own symbols")
        }
        // `#[target_feature(enable = "avx2")]` says which instruction set a function's
        // body may use. This build's backend emits baseline instructions and lowers
        // the vector intrinsics those features gate to lane arithmetic over the
        // value's halves, so the attribute enables nothing here — and it is said out
        // loud rather than dropped silently, because the silence would let a reader
        // read "the vector path ran" into the result.
        "target_feature" => match shape {
            Shape::Fn => Verdict::Ignored(
                "this build's backend emits baseline instructions, so a function's `#[target_feature]` enables nothing: the vector intrinsics it gates are lowered to lane arithmetic on those instructions",
            ),
            _ => Verdict::Refused(
                "a `#[target_feature]` on an item that is not a function, and only a function has instructions to enable",
            ),
        },
        // Internal plumbing a compiler reads about itself.
        "lang" | "fundamental" | "marker" | "may_dangle" | "rustc_layout_scalar_valid_range_start"
        | "rustc_layout_scalar_valid_range_end" | "prelude_import" | "automatically_derived_" => {
            Verdict::Refused("a compiler-internal attribute")
        }
        // `#[path]` on a `mod` is honoured by the loader, which reads the
        // named file relative to the declaring file (proc-macro2's
        // `#[path = "wrapper.rs"] mod imp;`); anywhere else it is not an
        // attribute rustc accepts either.
        "path" => match shape {
            Shape::Mod => Verdict::Honoured,
            _ => Verdict::Refused("it moves the file a module is read from, and only a `mod` item names one"),
        },
        // `#[macro_use]` on a `mod` is honoured by the expansion walk, which
        // imports the module's own definitions into the parent from that item
        // on (anstyle's `#[macro_use] mod macros;`); on any other item it is
        // not an attribute rustc accepts either.
        "macro_use" => match shape {
            Shape::Mod => Verdict::Honoured,
            _ => Verdict::Refused(
                "it decides which macros a module brings into the scope above it, and only a `mod` item brings any",
            ),
        },
        "cfg" | "cfg_attr" => Verdict::Refused(
            "a `#[cfg]`/`#[cfg_attr]` this build could not read, so it cannot decide whether the item exists",
        ),
        // `#[default]` is the `#[derive(Default)]` helper, and only a derive on
        // the enum reads it — the one on a variant of an enum that derives
        // `Default` is carried as that variant's flag and never reaches here. What
        // arrives is the mark beside no such derive, which rustc calls an
        // attribute it cannot find.
        "default" => Verdict::Refused(
            "a `#[default]` with no `#[derive(Default)]` on the enum it marks: `default` is that derive's own attribute",
        ),
        _ => Verdict::Refused("an attribute this build has not classified"),
    }
}

/// Decide every attribute on one item, and say what was decided: `false` when one
/// is refused, which stops the item from being registered.
///
/// This is the one place item attributes are judged, so no item kind can keep a
/// blanket refusal of its own and no accepted attribute can be dropped in silence:
/// an ignored one is reported as a warning naming what it decided that this build
/// does not.
/// The payload of `#[proc_macro_derive(…)]`: the name a use site invokes the
/// derive by, and the helper attributes the attribute registers.
///
/// One function, because two readers ask the same question: [`judge_attrs`] turns
/// a malformed payload into a diagnostic, and the driver reads the same answer to
/// generate the table a loader reads. A grammar written twice would be two
/// grammars, and a crate whose declaration one of them accepted and the other
/// refused would compile into an artifact no loader could read.
pub fn proc_macro_derive_spec(attr: &busty_syntax::Attr) -> Result<(String, Vec<String>), String> {
    let args = attr.args.trim();
    let mut terms = split_top_level(args).into_iter();
    let Some(derive) = terms.next().filter(|term| !term.is_empty()) else {
        return Err("it names no derive".to_owned());
    };
    let derive: &str = &derive;
    if !is_one_identifier(derive) {
        return Err(format!("it names `{derive}`, and a derive's name is one identifier"));
    }
    let mut helpers: Vec<String> = Vec::new();
    for term in terms {
        // The arguments are token text, so a space sits between `attributes` and
        // its parentheses (`attributes (a , b)`): the term is matched on its name
        // and its parentheses, and the spaces between tokens are skipped.
        let term: &str = &term;
        let Some(inner) = term.strip_prefix("attributes").map(str::trim) else {
            return Err(format!(
                "`{term}` is not `attributes(…)`, the one term that follows a derive's name"
            ));
        };
        let Some(inner) = inner.strip_prefix('(').and_then(|rest| rest.strip_suffix(')')) else {
            return Err("its `attributes` term has no parentheses".to_owned());
        };
        for helper in inner.split(',').map(str::trim).filter(|item| !item.is_empty()) {
            if !is_one_identifier(helper) {
                return Err(format!("it registers helper attribute `{helper}`, and a helper attribute's name is one identifier"));
            }
            helpers.push(helper.to_owned());
        }
    }
    Ok((derive.to_owned(), helpers))
}

/// Decide one of the three proc-macro entry-point attributes, or answer `None` for
/// every other attribute (which [`classify`] decides).
///
/// `#[proc_macro_derive(Name)]` declares a derive: a use site writes
/// `#[derive(Name)]` and this crate's `pub fn` is the expander. rustc reads it on a
/// function of a `--crate-type proc-macro` crate and nowhere else, so a function is
/// the only shape it is accepted on here; the crate-type half is the driver's to
/// check, because only the driver knows what artifact it was asked for.
///
/// `#[proc_macro]` (a function-like macro) and `#[proc_macro_attribute]` are
/// **refused by kind**: the compiler has no surface that invokes either, so a
/// declaration of one would be a macro nothing could expand, and the diagnostic
/// says which kind rather than "an attribute this build has not classified".
fn judge_proc_macro_attr(
    attr: &busty_syntax::Attr,
    shape: Shape<'_>,
    span: Span,
    name: &str,
    subject: &str,
    res: &mut Resolution,
    diags: &mut Diags,
) -> Option<Verdict> {
    match attr.path.as_str() {
        "proc_macro_derive" => {}
        "proc_macro" | "proc_macro_attribute" => {
            let kind = match attr.path.as_str() {
                "proc_macro" => "a function-like proc macro",
                _ => "an attribute proc macro",
            };
            diags.error(
                Code::UNSUPPORTED,
                span,
                format!(
                    "{} on {subject} is not implemented in this build: it declares {kind}, and only a derive (`#[proc_macro_derive]`) is expanded"
                , attr.describe()),
            );
            return Some(Verdict::Refused("it declares a proc macro kind this build cannot invoke"));
        }
        _ => return None,
    }
    match shape {
        Shape::Fn => {}
        _ => {
            diags.error(
                Code::UNSUPPORTED,
                span,
                format!(
                    "{} on {subject} is not implemented in this build: it declares a derive, and only a function declares one",
                    attr.describe()
                ),
            );
            return Some(Verdict::Refused("only a function can be an expander"));
        }
    }
    // `#[proc_macro_derive(Name)]` or `#[proc_macro_derive(Name, attributes(a, b))]`,
    // read by the one function that knows that grammar: `judge_attrs` is where a
    // malformed one becomes a diagnostic, and the pipeline reads the same function
    // to generate the registration a loader calls.
    let (derive, helpers) = match proc_macro_derive_spec(attr) {
        Ok(spec) => spec,
        Err(reason) => {
            diags.error(
                Code::UNSUPPORTED,
                span,
                format!("{} on {subject} is not implemented in this build: {reason}", attr.describe()),
            );
            return Some(Verdict::Refused("the attribute is not the derive grammar"));
        }
    };
    // Two declarations of one macro name are rustc's `E0428` at the second one: a
    // use site that asked for it could not be told which expander runs. Two derives
    // may share an expander function (one function can declare several macros), so
    // the name is what collides.
    if res.proc_macro_derives.iter().any(|decl| decl.name == derive) {
        diags.error(
            Code::RESOLVE_FAILED,
            span,
            format!("the name `{derive}` is defined twice: `#[proc_macro_derive({derive})]` is already declared in this crate"),
        );
        return Some(Verdict::Refused("a derive of this name is already declared"));
    }
    res.proc_macro_derives.push(ProcMacroDerive { name: derive.to_owned(), function: name.to_owned(), attributes: helpers });
    Some(Verdict::Honoured)
}

/// The comma-separated terms of one attribute's argument text, split where the
/// comma is not inside parentheses: `Name , attributes (a , b)` is two terms, and
/// the two helper names are one term's payload rather than terms of their own.
fn split_top_level(text: &str) -> Vec<String> {
    let mut terms: Vec<String> = Vec::new();
    let mut depth = 0usize;
    let mut current = String::new();
    for ch in text.chars() {
        match ch {
            '(' => {
                depth += 1;
                current.push(ch);
            }
            ')' => {
                depth = depth.saturating_sub(1);
                current.push(ch);
            }
            ',' if depth == 0 => {
                terms.push(current.trim().to_owned());
                current.clear();
            }
            other => current.push(other),
        }
    }
    terms.push(current.trim().to_owned());
    terms
}

/// Whether the text is exactly one identifier: a name a macro or an attribute can
/// be invoked by. Written as the same rule the lexer uses rather than as a
/// character test, so `foo::bar` and `r#type` are not names this answers for.
fn is_one_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else { return false };
    if !(first.is_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|ch| ch.is_alphanumeric() || ch == '_')
}

fn judge_attrs(
    attrs: &busty_syntax::Attrs,
    shape: Shape<'_>,
    span: Span,
    name: &str,
    res: &mut Resolution,
    diags: &mut Diags,
) -> bool {
    let mut accepted = true;
    // `#[repr(transparent)]` fixes the layout to a field's, so any other hint asks
    // for a layout that is already decided: rustc refuses the pair (`E0692`),
    // whichever attribute each one is written in, which is why the check reads the
    // whole list rather than one attribute at a time.
    if shape_may_be_transparent(shape) {
        let mut hints: Vec<&str> = attrs
            .list
            .iter()
            .filter(|attr| attr.path == "repr")
            .flat_map(|attr| attr.args.split(','))
            .map(str::trim)
            .collect();
        if hints.iter().any(|term| *term == "transparent") && hints.iter().any(|term| *term != "transparent") {
            hints.retain(|term| *term != "transparent");
            let subject = match name.is_empty() {
                true => shape.describe().to_owned(),
                false => format!("{} `{}`", shape.describe(), name),
            };
            diags.error(
                Code::TRANSPARENT_WITH_OTHER_REPR,
                span,
                format!(
                    "transparent struct cannot have other repr hints: `#[repr(transparent)]` on {subject} fixes the layout to a field's, and `{}` asks for another",
                    hints.join(", ")
                ),
            );
            accepted = false;
        }
    }
    // An item with no name to quote (a `static`, a `macro_rules!`) is named by its
    // shape alone, so the message reads `on this item` rather than `on this item ``.
    let subject = match name.is_empty() {
        true => shape.describe().to_owned(),
        false => format!("{} `{}`", shape.describe(), name),
    };
    for attr in &attrs.list {
        // The three attributes that make a function an entry point of a proc-macro
        // crate are decided here rather than in [`classify`]: they are the only
        // attributes whose answer depends on what the *crate* is, and the only ones
        // a declaration is read out of rather than a layout decided by.
        if let Some(verdict) = judge_proc_macro_attr(attr, shape, span, name, &subject, res, diags) {
            if !matches!(verdict, Verdict::Honoured) {
                accepted = false;
            }
            continue;
        }
        match classify(attr, shape) {
            Verdict::Honoured => {}
            // Said once per reason per crate: the message names the first item
            // that carried the attribute, and every later item that decided the
            // same thing decides it without a second line.
            Verdict::Ignored(reason) if res.reported_attr_reasons.insert(reason) => diags.push(
                busty_diag::Diagnostic::warning(
                    None,
                    span,
                    format!("{} on {subject} is accepted and not applied: {}", attr.describe(), reason),
                ),
            ),
            Verdict::Ignored(_) => {}
            // The same one-line-per-reason rule: `serde_core` writes this on 21
            // traits and one line says they print their own text.
            Verdict::Applied(reason) if res.reported_attr_reasons.insert(reason) => diags.push(
                busty_diag::Diagnostic::warning(
                    None,
                    span,
                    format!("{} on {subject} is applied: {}", attr.describe(), reason),
                ),
            ),
            Verdict::Applied(_) => {}
            Verdict::Refused(reason) => {
                diags.error(
                    Code::UNSUPPORTED,
                    span,
                    format!("{} on {subject} is not implemented in this build: {}", attr.describe(), reason),
                );
                accepted = false;
            }
        }
    }
    accepted
}

/// The generic parameters of one item, in the flat parameter space a
/// [`Ty::Param`] index is written in: an impl's parameters followed by the
/// method's own, and `Self` first for a trait.
struct Scope<'a> {
    params: &'a [GenericParam],
    self_ty: Option<Ty>,
    /// The trait a `Self` belongs to, inside a trait declaration: `Self::Buffer`
    /// there is that trait's associated type, and it names no impl yet.
    self_trait: Option<DefId>,
    /// The associated type bindings an `impl` block declares, so `Self::Buffer` in
    /// the block's own signatures is the type the block gave rather than a
    /// projection that would have to name an impl this one is.
    bindings: &'a [(String, Ty)],
    /// The item whose body this signature is written in, when it is a block's:
    /// the names that body declares are the ones this signature may use.
    owner: Option<DefId>,
    /// The blocks whose names this declaration may use: the one an expansion
    /// declared it in, when one did. An `impl` a macro wrote names the struct the
    /// same macro wrote, and rustc's block scope is what lets it.
    blocks: Vec<(FileId, u32)>,
}

impl<'a> Scope<'a> {
    /// A scope with no trait and no impl bindings: a function's own parameters.
    fn plain(params: &'a [GenericParam], self_ty: Option<Ty>) -> Scope<'a> {
        Scope { params, self_ty, self_trait: None, bindings: &[], owner: None, blocks: Vec::new() }
    }

    /// The same scope, for a signature written in `owner`'s block: a `struct` that
    /// body declares is a type this signature may name.
    fn owned(mut self, owner: Option<DefId>) -> Scope<'a> {
        self.owner = owner;
        self
    }

    /// The same scope, for a declaration an expansion wrote inside a block: the
    /// names that block declares are ones it may use.
    fn within(mut self, block: Option<(FileId, u32)>) -> Scope<'a> {
        self.blocks.extend(block);
        self
    }
}

/// Pass 1: register every item lowering wrote into the store, and build each
/// function's signature, every ADT, every trait, every impl and every method. No
/// body is touched.
///
/// The store is the source of truth for *which* items exist — lowering wrote one
/// def per item with its name and kind — and the parsed file is the source of
/// truth for each function's signature, because a signature is a parsed shape and
/// not a store row.
///
/// `const_fns` is [`const_fns`] of the same files, taken by the caller **before**
/// lowering: a constant initialiser that calls a `const fn` is folded while
/// signatures are read, so those bodies have to be reachable here, and lowering
/// moves every body out of the parsed tree before this pass runs.
/// `places` in def order, once: `module_of` binary-searches it, and a caller
/// that pushed a late row makes the search answer with a crate root rather
/// than a wrong module only by keeping this invariant.
fn sort_places(res: &mut Resolution) {
    res.places.sort_by_key(|(def, _)| *def);
    res.places.dedup_by_key(|(def, _)| *def);
}

impl Resolution {
    /// Return every crate-wide table's growth slack to the allocator, once.
    /// Registration doubles these `Vec`s and `HashMap`s, so a table at N rows
    /// can hold up to 2N capacity; the driver calls this before the item pass
    /// so that slack is not resident through codegen and the archive — at
    /// `tier:100k` it is several MB of the peak. Tables the item pass still
    /// appends to (`instances`, `layouts`, `sigs` via instantiations) regrow
    /// from their live size, which is exactly the peak trade this makes.
    pub fn shrink_to_fit(&mut self) {
        // One row per def, and a row only for a def that declares parameters:
        // [`Resolution::push_params`] is the only writer, and the fourth push site
        // that answers "this def has none" by pushing an empty list was 98.8% of
        // the rows on a `tier:100k` crate. A debug build fails here rather than in
        // a measurement if a writer is added beside it.
        debug_assert!(
            self.generics.iter().all(|(_, params)| !params.is_empty()),
            "the generics table holds a row for a def that declares no parameters"
        );
        self.sigs.shrink_to_fit();
        self.adts.shrink_to_fit();
        self.layouts.shrink_to_fit();
        self.methods.shrink_to_fit();
        self.generics.shrink_to_fit();
        self.instances.shrink_to_fit();
        self.places.shrink_to_fit();
        self.impls.shrink_to_fit();
        self.traits.shrink_to_fit();
        self.c_abi.shrink_to_fit();
        self.projections.shrink_to_fit();
        self.values.shrink_to_fit();
        self.copies.shrink_to_fit();
        for module in &mut self.modules.modules {
            module.values.shrink_to_fit();
            module.types.shrink_to_fit();
            module.children.shrink_to_fit();
            module.imports.shrink_to_fit();
        }
        self.modules.modules.shrink_to_fit();
        self.impls_by_trait.shrink_to_fit();
        for v in self.impls_by_trait.values_mut() { v.shrink_to_fit(); }
        self.impls_by_head.shrink_to_fit();
        for v in self.impls_by_head.values_mut() { v.shrink_to_fit(); }
        self.blanket_impls.shrink_to_fit();
        for v in self.blanket_impls.values_mut() { v.shrink_to_fit(); }
        self.inherent_impls.shrink_to_fit();
        self.clones.shrink_to_fit();
        for v in self.clones.values_mut() { v.shrink_to_fit(); }
        self.apps.shrink_to_fit();
        self.app_by_def.shrink_to_fit();
        for v in self.app_by_def.values_mut() { v.shrink_to_fit(); }
        self.extern_symbols.shrink_to_fit();
        for (_, s) in &mut self.extern_symbols { s.shrink_to_fit(); }
    }

    /// Free the tables only the item pass reads. After the pass, neither
    /// metadata nor the archive reads `clones` (the instantiation cache),
    /// `instances`/`pending` (the work the pass drained) or `apps` (open
    /// applications) — `metadata_image` reads modules,
    /// signatures and ADT shapes only. At `tier:100k` the instantiation
    /// tables are ~8 MB held through the archive peak for no reader.
    pub fn drop_pass_tables(&mut self) {
        self.clones.clear();
        self.clones.shrink_to_fit();
        self.instances.clear();
        self.pending.clear();
        self.pending.shrink_to_fit();
        self.apps.clear();
        self.apps.shrink_to_fit();
        self.app_by_def.clear();
        self.app_by_def.shrink_to_fit();
    }
}

pub fn register(
    store: &mut Store,
    files: &[ParsedFile],
    const_fns: ConstFns,
    externs: &Externs,
    hoisted: &[(Span, (FileId, u32), Option<(FileId, u32)>)],
    diags: &mut Diags,
) -> Resolution {
    // The items a body declared — their span, and the def of the item that
    // declared them: the driver read the bodies and knows which is which, and two
    // items with one span cannot be told apart here either (`DefIndex::take`
    // proves the same).
    let mut owners = Hoisted::default();
    if !hoisted.is_empty() {
        let mut by_span: HashMap<(FileId, u32), DefId> = HashMap::new();
        for (def, row) in store.defs.iter().enumerate() {
            by_span.entry((row.file, row.span_lo)).or_insert(def as DefId);
        }
        for (span, owner, block) in hoisted {
            if let Some(def) = by_span.get(owner) {
                owners.items.push((*span, *def));
                owners.starts.insert((span.file, span.lo), *def);
                if let Some(block) = block {
                    owners.blocks.insert((span.file, span.lo), *block);
                }
            }
        }
    }
    let mut res = Resolution {
        assoc_decl_bounds: Vec::new(),
        builtins: Builtins::default(),
        nested: HashMap::new(),
        block_scoped: HashMap::new(),
        modules: ModuleTree { modules: vec![Module {
            def: None,
            parent: None,
            name: String::new(),
            values: Vec::new(),
            types: Vec::new(),
            children: Vec::new(),
            imports: Vec::new(),
            globs: Vec::new(),
        }] },
        floor: Vec::new(),
        floor_roots: Vec::new(),
        unspliced: Vec::new(),
        main: None,
        sigs: Table::new(),
        adts: Table::new(),
        layouts: Table::new(),
        methods: Methods::new(),
        traits: Vec::new(),
        provided_bodies: HashMap::new(),
        impls: Vec::new(),
        impls_by_trait: HashMap::new(),
        impls_by_head: HashMap::new(),
        blanket_impls: HashMap::new(),
        inherent_impls: Vec::new(),
        projections: Vec::new(),
        copies: std::collections::HashSet::new(),
        derefs: Vec::new(),
        drops: Vec::new(),
        consts: Vec::new(),
        const_fns,
        const_fn_bodies: HashMap::new(),
        consts_settled: false,
        values: Vec::new(),
        places: Vec::new(),
        unit_structs: Vec::new(),
        enum_variants: Vec::new(),
        opaques: Vec::new(),
        statics: Vec::new(),
        reported_attr_reasons: std::collections::BTreeSet::new(),
        generics: Table::new(),
        aliases: Table::new(),
        instances: Instances::new(),
        instance_params: HashMap::new(),
        instantiated_from: HashMap::new(),
        open_impl_args: Vec::new(),
        apps: Vec::new(),
        app_by_def: HashMap::new(),
        clones: HashMap::new(),
        pending: Vec::new(),
        chain: Vec::new(),
        recursion_limit: false,
        recursing: None,
        reported_instantiation: None,
        reported_assoc: None,
        closed_subjects: Vec::new(),
        building: Vec::new(),
        infinite: None,
        stuck_projection: None,
        layout_refusals: Vec::new(),
        pending_layouts: Vec::new(),
        impls_read: false,
        instantiation_settled: false,
        unlaid_field: None,
        in_layout_walk: false,
        pending_sites: HashMap::new(),
        len_self_ty: None,
        builtin: Builtins::default(),
        extern_symbols: Vec::new(),
        c_abi: Table::new(),
        macros: Vec::new(),
        proc_macro_derives: Vec::new(),
        extern_images: Vec::new(),
        foreign_methods: Vec::new(),
        ambiguous: Vec::new(),
        glob_variants: Vec::new(),
        variant_imports: Vec::new(),
    };
    // Lowering creates one def per item, in item order, before this pass runs. The
    // two lists are walked together so a signature is always attached to the def
    // its own item produced; a length mismatch is this compiler's own bug and says
    // so rather than silently pairing the wrong rows.
    // The driver splices a `mod name;` file's items into the module it declares,
    // so the whole crate is one parsed tree. A second parsed file here would be
    // items with no module to belong to.
    let [root] = files else {
        diags.error(
            Code::NOT_BUILT,
            Span::DUMMY,
            format!("registration was handed {} parsed files, and the crate is one tree", files.len()),
        );
        sort_places(&mut res);
        return res;
    };
    let items = count_items(&root.items);
    let methods = count_methods(&root.items);
    if items + methods != store.defs.len() {
        diags.error(
            Code::NOT_BUILT,
            Span::DUMMY,
            format!(
                "lowering wrote {} defs for {items} items and {methods} methods",
                store.defs.len()
            ),
        );
        sort_places(&mut res);
        return res;
    }

    // 1. Every name, in one walk, so a type declared below its use resolves and a
    //    duplicate is refused before anything else can be attached to it. The ADT
    //    rows are written with their variant and field *shapes* here; their field
    //    types wait for every name to exist.
    let mut pending: Vec<(DefId, PendingItem<'_>, ModuleId)> = Vec::new();
    let mut impls: Vec<(DefId, &ImplTree, Span, bool)> = Vec::new();
    let mut extern_crates: Vec<(ModuleId, String, String)> = Vec::new();
    let mut index = DefIndex::of(store);
    register_items(store, &mut res, &root.items, CRATE_ROOT, &mut index, &mut pending, &mut impls, &mut extern_crates, &owners, diags);
    // After the items, because a `core` module the crate (or the driver's prelude)
    // declared is the one a path means: the floor adds the modules it lacks rather
    // than standing beside it. Before the imports, because a `use core::…` is what
    // reads it.
    register_floor(store, &mut res);
    // 1b. The `--extern` crates: each one a module at the crate root with the
    //     public items its metadata image carries, registered as defs this crate
    //     can name. Before the imports, so `use dep::add;` resolves, and after
    //     the floor, so a dependency named `std` cannot shadow the shipped one.
    register_externs(store, &mut res, externs, diags);
    bind_extern_crates(store, &mut res, &extern_crates, diags);
    // 1c. The floor items rustc declares at two paths, bound at the second: they
    //     are `pub use`s rustc writes and this build's surface does not, so
    //     `use core::time::Duration;` answered and `use std::time::Duration;` —
    //     the spelling a crate actually writes — was refused as an item the floor
    //     had not built. Before the imports, because a `use` is what reads it.
    mirror_floor_items(store, &mut res);
    // Should be for (def,module) in impls for the module of each impl too
    // 2. The imports, now that every module and item exists. A `use` is resolved
    //    against the tree and written into the importing module's own namespaces.
    resolve_imports(store, &mut res, diags);
    if diags.has_errors() {
        sort_places(&mut res);
        return res;
    }
    // 2b. The one prelude type a *type position* has to read as a builtin, and
    //     the earliest it can be known: `Option`, whose declared item is the
    //     tag-and-payload type `Some`/`None` build. Every field, signature and
    //     impl header lowered from here on asks [`Resolution::is_option_def`],
    //     so the answer cannot wait for the rest of the builtin table (step 7).
    {
        let segments = ["std", "option", "Option"].map(str::to_owned);
        res.builtins.option = res.item_path(store, CRATE_ROOT, &segments, false, Namespace::Type, Span::DUMMY).ok();
    }

    // 2. Every generic item's parameters, so a field, a signature or an impl
    //    header written below can name one.
    for (def, item, module) in &pending {
        let params = match item {
            PendingItem::Fn(f) => match generic_params(store, &mut res, *module, &f.generics, None, None, &[], false, diags) {
                // A clause this build cannot fold has already been refused by name;
                // the parameters stay registered so the signature below names the
                // one mistake rather than adding a second complaint about them.
                Some(mut params) => {
                    where_bounds(store, &mut res, *module, &f.generics, &mut params, None, None, &[], diags);
                    Some(params)
                }
                None => None,
            },
            // A struct's or an enum's parameters, with its `where` clause folded
            // into them: `struct S<T> where T: Show` constrains `T` exactly as
            // `struct S<T: Show>` does, and a clause about something that is not
            // a parameter is refused by name, as a function's is.
            PendingItem::Struct(s) | PendingItem::Union(s) => adt_params(store, &mut res, *module, &s.generics, diags),
            PendingItem::Enum(e) => adt_params(store, &mut res, *module, &e.generics, diags),
            // A trait's parameter list is `Self` first and then what it declared:
            // `trait Carrier<K: Kernel>` has two, and a method's signature names
            // them by those positions. A declaration this build cannot read has
            // already been refused by name; `Self` alone still goes in, so the
            // signatures below name one mistake rather than a second one about a
            // type the source did declare.
            // A trait's own list is read before the trait has a def, so a bound
            // written there that names `Self::Item` inside a `Fn(..)` has no trait
            // to read the projection from; a method's list, below, has one.
            PendingItem::Trait(t) => match generic_params(store, &mut res, *module, &t.generics, Some(Ty::Param(0)), None, &[], true, diags) {
                Some(mut params) => {
                    params.insert(
                        0,
                        GenericParam {
                            name: "Self".to_owned(),
                            bounds: Vec::new(),
                            markers: Vec::new(),
                            call: None,
                            assoc: Vec::new(),
                            applied: Vec::new(),
                            higher_ranked: Vec::new(),
                            subject: Vec::new(),
                            is_const: false,
                            const_ty: None,
                            default: None,
                            span: Span::DUMMY,
                        },
                    );
                    // After `Self` is in place, so a clause's subject names the
                    // parameter at the position the finished list gives it.
                    where_bounds(store, &mut res, *module, &t.generics, &mut params, None, None, &[], diags);
                    // `trait Add<Rhs = Self>`: a default is a type the trait's
                    // own parameters name, so it is read here, in the scope with
                    // `Self` at position 0 — the same position the trait's own
                    // `Self` holds everywhere after this pass.
                    param_defaults(store, &mut res, *module, &t.generics, &mut params, DefaultSite::Trait, diags);
                    Some(params)
                }
                None => Some(vec![GenericParam {
                    name: "Self".to_owned(),
                    bounds: Vec::new(),
                    markers: Vec::new(),
                    call: None,
                    assoc: Vec::new(),
                    applied: Vec::new(),
                    higher_ranked: Vec::new(),
                    subject: Vec::new(),
                    is_const: false,
                    const_ty: None,
                    default: None,
                    span: Span::DUMMY,
                }]),
            },
            // A constant has no parameters of its own: a generic constant is a
            // construct this build refuses by name rather than guesses.
            PendingItem::Const(_) => None,
            // A type alias's parameters are plain, and positions are what a use
            // site substitutes by: `type Pair<A, B> = (B, A)` names them at 0 and
            // 1 as written. A default on a trailing parameter is folded here, so
            // a use that omits it (`Result<T>`) takes it at the same pass.
            PendingItem::TypeAlias(a) => match generic_params(store, &mut res, *module, &a.generics, None, None, &[], false, diags) {
                Some(mut params) => {
                    param_defaults(store, &mut res, *module, &a.generics, &mut params, DefaultSite::Alias, diags);
                    Some(params)
                }
                None => None,
            },
        };
        if let Some(params) = params {
            if !params.is_empty() {
                res.push_params(*def, params);
            }
        }
    }

    // 3. Every declared trait's supertraits: the trait, the arguments the bound
    //    wrote, and any binding beside them. A field of `T::Buffer` under `T:
    //    Encode` reaches the type through `Encode: Sealed`, so this has to be
    //    settled before any field is resolved; it comes after the parameter lists
    //    because a bound's arguments are written in the declaring trait's own
    //    scope (`Self` is parameter 0) and a bare bound takes the parameters'
    //    defaults.
    for (def, item, module) in &pending {
        let PendingItem::Trait(t) = item else { continue };
        let params = res.params(*def).to_vec();
        let scope = Scope { params: &params, self_ty: Some(Ty::Param(0)), self_trait: Some(*def), bindings: &[], owner: res.nested.get(def).copied(), blocks: res.block_scoped.get(def).copied().into_iter().collect() };
        let mut supertraits = Vec::new();
        for bound in &t.supertraits {
            let (name, written, bound_bindings): (&String, &[TySrc], &[(String, TySrc)]) = match bound {
                BoundTree::Trait(name) => (name, &[], &[]),
                BoundTree::Assoc { name, bindings } => (name, &[], bindings.as_slice()),
                BoundTree::Applied { name, args, bindings } => (name, args.as_slice(), bindings.as_slice()),
                // `trait Feed: for<'a> Tr<'a>`: the binder is erased with the
                // lifetime it binds and the supertrait is the trait it names,
                // with the arguments that are left.
                BoundTree::HigherRanked { name, args, bindings } => (name, args.as_slice(), bindings.as_slice()),
                // `trait Foo: 'static` promises a borrow this build does not track,
                // so the bound is erased with the lifetime it names. A parenthesised
                // call-trait bound is not a supertrait shape this build has.
                BoundTree::Static | BoundTree::Lifetime(_) | BoundTree::Maybe(_) => continue,
                BoundTree::Call { .. } => {
                    refusal(diags, t.name_span, "a supertrait that is not a trait this build declares");
                    continue;
                }
                BoundTree::Unsupported(text) => {
                    refusal(diags, t.name_span, text);
                    continue;
                }
            };
            // The same entry point a parameter's bound uses: a supertrait list is a
            // bound written after a colon, and `trait W: core::ops::Add<Output = Self>`
            // has to reach the row an impl header materialises exactly as
            // `T: core::ops::Add` does.
            let found = match bound_trait(store, &mut res, *module, name) {
                Some(def) => def,
                None if marker_bound(name) => continue,
                // A prelude trait that no `impl` or import has materialised yet gets
                // its row here, exactly as it does in a parameter's bound: the
                // supertraits are resolved before any body is, and `zmij`'s
                // `trait UInt: Copy + From<u8> + … + PartialOrd + Into<u64>` names
                // four the crate never imports because rustc's prelude does.
                None if materialisable_builtin_bound(name) => {
                    let bare = name.rsplit("::").next().unwrap_or(name.as_str());
                    ensure_builtin_trait(store, &mut res, bare)
                }
                None => {
                    diags.error(Code::TRAIT_NOT_FOUND, t.name_span, format!("cannot find trait `{name}` in this scope"));
                    continue;
                }
            };
            // `trait Sub: Sup` where `trait Sup<A>` asks for `Sup<A>`: the path
            // wrote no argument the declaration requires, which is rustc's E0107.
            // A supertrait whose parameters all declare defaults is the legal
            // shape it fills in below (`trait UInt: Add<Output = Self>`).
            if trait_arity(&res, found, written.len(), t.name_span, diags).is_none() {
                continue;
            }
            let mut concrete: Vec<Ty> = Vec::with_capacity(written.len());
            let mut read = true;
            for arg in written {
                // A bare `str` as a supertrait argument is the `&str` view this
                // build spells `Ty::Str`, exactly as in a bound or an impl header.
                let resolved = if matches!(arg, TySrc::Str) {
                    Some(Ty::Str)
                } else {
                    ty_of(store, &mut res, *module, arg, &scope, "a type argument of a supertrait", t.name_span, diags)
                };
                match resolved {
                    Some(ty) => concrete.push(ty),
                    None => read = false,
                }
            }
            // A bound this build cannot read the arguments of is registered
            // without them: asking the obligation bare would fail every impl of a
            // trait whose rows are keyed with arguments, which is the defect this
            // pass exists to remove. The diagnostic that failed the argument has
            // already been reported.
            let args = if !read {
                None
            } else {
                match fill_trait_args(&mut res, store, found, concrete, Ty::Param(0)) {
                    Some(filled) => Some(filled),
                    None => {
                        diags.error(
                            Code::GENERIC_ARGS,
                            t.name_span,
                            format!("the default for a parameter of the trait `{name}` names no type this build can fill"),
                        );
                        None
                    }
                }
            };
            // `trait UInt: Add<Output = Self>` passes `Self` — here, through the
            // default `Rhs = Self` — to a supertrait's type parameter, and every
            // parameter and associated type carries an implicit `Sized` bound. A
            // trait's own `Self` is `?Sized`, so the declaration is only well
            // formed when it promises `Sized` itself; rustc refuses it otherwise,
            // and this build says so by name rather than accepting a promise about
            // a size nobody promised.
            if !declared_sized(t) && args.as_ref().is_some_and(|args| args.iter().any(|arg| *arg == Ty::Param(0))) {
                refusal(
                    diags,
                    t.name_span,
                    &format!("a supertrait applied to `Self` by value (`{name}` requires `Self: Sized`)"),
                );
                continue;
            }
            let mut bindings = Vec::new();
            for (assoc_name, src) in bound_bindings {
                let resolved = if matches!(src, TySrc::Str) {
                    Some(Ty::Str)
                } else {
                    ty_of(
                        store,
                        &mut res,
                        *module,
                        src,
                        &scope,
                        "an associated-type binding in a supertrait bound",
                        t.name_span,
                        diags,
                    )
                };
                if let Some(ty) = resolved {
                    bindings.push((assoc_name.clone(), ty));
                }
            }
            supertraits.push(SuperTrait { def: found, args, bindings, written: written.len() });
        }
        if let Some(declared) = res.traits.iter_mut().find(|declared| declared.def == *def) {
            declared.supertraits = supertraits;
        }
    }

    // 4. Resolve every field type now that the type namespace is complete, then
    //    compute every layout. A field naming a type that is not declared is
    //    rustc's E0412, not an "unsupported".
    // A field may name an instantiation of a type declared *below* it, and an
    // instantiation needs that template's fields — so this runs to a fixpoint
    // rather than in source order. A field that fails with a diagnostic has
    // failed for good and is reported once; a field that fails silently was
    // waiting for a template this pass has not reached yet, and is retried.
    let mut remaining: Vec<(DefId, &PendingItem, ModuleId)> = pending
        .iter()
        .filter(|(_, item, _)| matches!(item, PendingItem::Struct(_) | PendingItem::Union(_) | PendingItem::Enum(_)))
        .map(|(def, item, module)| (*def, item, *module))
        .collect();
    let mut deferred: Vec<(DefId, &PendingItem, ModuleId)> = Vec::new();
    while !remaining.is_empty() {
        let mut next: Vec<(DefId, &PendingItem, ModuleId)> = Vec::new();
        let mut resolved_any = false;
        for (def, item, module) in remaining {
            let params = res.params(def).to_vec();
            let scope = Scope::plain(&params, None);
            let mut scratch = Diags::new();
            // A field that instantiates the type being declared is a type that
            // contains itself with no indirection: the instantiation has to be
            // built from fields that do not exist yet, which is the cycle.
            res.building.push(def);
            let resolved = resolve_adt(store, &mut res, module, item, &scope, &mut scratch);
            res.building.pop();
            match resolved {
                Some(adt_def) => {
                    res.adts.push(def, adt_def);
                    resolved_any = true;
                }
                None if scratch.has_errors() => {
                    for diagnostic in scratch.items() {
                        diags.push(diagnostic.clone());
                    }
                }
                None => next.push((def, item, module)),
            }
        }
        if next.is_empty() {
            break;
        }
        if !resolved_any {
            // Every one of them is waiting for something this pass cannot provide.
            // A field sized by an associated constant waits for an `impl` written
            // below it, which is read after this pass; the retry there reports the
            // ones nothing answers.
            deferred = next;
            break;
        }
        remaining = next;
    }

    // 4b. Type aliases: the type each right-hand side names, with the alias's
    //     parameters held as slots. It runs after the fields above because
    //     `type R<T> = Result<T, Error>` instantiates an enum whose layout this
    //     pass has just built, and to a fixpoint for the same reason a field is:
    //     an alias may name another declared below it.
    //
    //     A right-hand side that instantiates a struct whose own fields were still
    //     waiting on an alias finds no layout yet — `type A2 = Foo<u8>` where
    //     `Foo`'s field is `Alias<T>` — which is ordering rather than a defect:
    //     [`Resolution::instantiation_settled`] keeps that answer quiet, the alias
    //     is left waiting, and it is asked again once the struct retries are done.
    //     Only what is still waiting then is a cycle.
    let mut alias_pending: Vec<(DefId, &TypeAliasTree, ModuleId)> = pending
        .iter()
        .filter_map(|(def, item, module)| match item {
            PendingItem::TypeAlias(a) => Some((*def, *a, *module)),
            _ => None,
        })
        .collect();
    let mut alias_waiting = resolve_alias_rows(store, &mut res, alias_pending, diags);

    // 4c. The two fixpoints above wait on each other where an alias names a struct
    //     whose own field names another alias, so they alternate until neither has
    //     anything left to give: each round retries the structs the field pass
    //     deferred, then the aliases that wanted one of them. Silent, because a
    //     field or an alias that still fails is reported where its other reasons
    //     are known — the deferred pass after the impls and the one after the
    //     constants.
    loop {
        let (left, moved) = retry_adt_fields(store, &mut res, deferred);
        deferred = left;
        let before = alias_waiting.len();
        let waiting = resolve_alias_rows(store, &mut res, std::mem::take(&mut alias_waiting), diags);
        let aliases_moved = waiting.len() < before;
        alias_waiting = waiting;
        if !moved && !aliases_moved {
            break;
        }
    }
    res.instantiation_settled = true;

    // 4c. The fields that waited for an alias. The field pass above runs before
    //     the alias pass because an alias may name a struct whose fields are laid
    //     out there (`type R<T> = Result<T, Error>`), and the alias pass runs to a
    //     fixpoint for the reason it gives. The two orders are both needed, so a
    //     struct whose field names a generic alias applied to its own parameter
    //     (`type Buf<T> = Vec<T>; struct Bufs<T> { buf: Buf<T> }`) was deferred by
    //     the field pass and had no row when an `impl` below instantiated it at
    //     step 7 — refused as `an instantiation of `Bufs`, a type declared without a
    //     layout`. Every alias has a row now, so the wait is over here.
    //     A field still unresolved after this names something this pass cannot lay
    //     out — a length written as an associated constant is the shape — and it
    //     keeps waiting for the pass after the impls, which is where `deferred` goes.
    let mut still_deferred: Vec<(DefId, &PendingItem, ModuleId)> = Vec::with_capacity(deferred.len());
    for (def, item, module) in deferred {
        let params = res.params(def).to_vec();
        let scope = Scope::plain(&params, None);
        let mut scratch = Diags::new();
        res.building.push(def);
        let resolved = resolve_adt(store, &mut res, module, item, &scope, &mut scratch);
        res.building.pop();
        match resolved {
            Some(adt_def) => res.adts.push(def, adt_def),
            None if scratch.has_errors() => {
                for diagnostic in scratch.items() {
                    diags.push(diagnostic.clone());
                }
            }
            None => still_deferred.push((def, item, module)),
        }
    }
    let deferred = still_deferred;

    // 5. Signatures, now that `Ty` can name a struct or an enum.
    for (def, item, module) in &pending {
        let PendingItem::Fn(f) = item else { continue };
        let span = store.defs.get(*def as usize).map(|row| Span::new(row.file, row.span_lo, 0)).unwrap_or(Span::DUMMY);
        let params = res.params(*def).to_vec();
        let scope = Scope::plain(&params, None).owned(res.nested.get(def).copied()).within(res.block_scoped.get(def).copied());
        let Some(sig) = signature_of(store, &mut res, *module, *def, f, None, &scope, span, diags) else { continue };
        if f.foreign && !declare_c_abi(&mut res, *def, f, &sig, span, diags) {
            continue;
        }
        res.sigs.push(*def, sig);
    }

    // 6c. A trait the crate does not declare but the prelude provides (`From`,
    //     `Display`) gets a row of its own, so an impl of it names a trait and
    //     the impl's methods are reachable through it.
    let mut external: Vec<(String, busty_span::FileId)> = Vec::new();
    for (impl_def, tree, _, _) in impls.iter() {
        let Some(path) = &tree.trait_path else { continue };
        let last = path.rsplit("::").next().unwrap_or(path.as_str()).to_owned();
        if res.traits.iter().any(|trait_def| trait_def.name == last) || !builtin_trait(&last) {
            continue;
        }
        if !external.iter().any(|(seen, _)| seen == &last) {
            // The row belongs to the file the `impl` is written in, not to the crate
            // root: a prelude impl (`impl PartialEq for OsString`) is a prelude row,
            // and only the crate's own items are what the row budget counts.
            let file = store.defs.get(*impl_def as usize).map(|row| row.file).unwrap_or(busty_span::FileId::DUMMY);
            external.push((last, file));
        }
    }
    for (name, file) in external {
        // The one row-builder every materialisation shares, so a trait an
        // `impl` introduces carries the same signatures — and the same generic
        // parameters — as the row a bound materialised before it.
        let def = ensure_builtin_trait(store, &mut res, &name);
        if let Some(row) = store.defs.get_mut(def as usize) {
            if row.file == busty_span::FileId::DUMMY {
                row.file = file;
            }
        }
    }

    // 6. Traits: the promises a bound and an impl are checked against. The
    //    *names* of a trait's associated types were registered in pass 1, so a
    //    field or an impl header may already name one; the bounds and the methods
    //    are resolved here, where every type they mention exists.
    let traits: Vec<(DefId, &TraitTree, ModuleId)> = pending
        .iter()
        .filter_map(|(def, item, module)| match item {
            PendingItem::Trait(t) => Some((*def, *t, *module)),
            _ => None,
        })
        .collect();
    for (def, tree, module) in &traits {
        register_trait(store, &mut res, *module, *def, tree, diags);
    }

    // 7. The impls: each one's self type, the defs lowering wrote for its methods,
    //    and the signature a call through the type is checked against.
    for (impl_def, tree, span, derived) in impls {
        let module = res.module_of(impl_def);
        register_impl(store, &mut res, module, impl_def, tree, span, derived, diags);
    }
    // 7a. A trait method the declaration gave a body, on every impl that left it
    //     out: the row a call finds there names that body, instantiated at the
    //     implementing type.
    register_provided_methods(&mut res);
    // 7b. The same for a trait constant the declaration gave a value: the impl
    //     that left it out still reads a value, and it is the declaration's own
    //     initialiser at that implementing type.
    register_provided_consts(store, &mut res);
    // Every `impl` has been read, so a length written as an associated constant can
    // no longer be waiting for one: a field that is still unresolved now names a
    // constant nothing provides, and `array_len` says so.
    res.consts_settled = true;

    // `DerefMut` inherits `Deref`'s `Target` and names only its method, so its row
    // was written without a target: give it the one its `Deref` row names, keyed by
    // the self type both impls share. A `&mut self` method reached through the
    // mutable dereference has no other referent to be looked up on, and the
    // dereference chain reads the same row.
    let heads: Vec<Ty> = res.derefs.iter().map(|row| res.head(row.self_ty)).collect();
    let inherited: Vec<(Ty, Ty)> = res
        .derefs
        .iter()
        .zip(heads.iter())
        .filter(|(row, _)| !row.mutable && row.target != Ty::Unit)
        .map(|(row, head)| (*head, row.target))
        .collect();
    for (index, row) in res.derefs.iter_mut().enumerate() {
        if row.mutable && row.target == Ty::Unit {
            if let Some((_, target)) = inherited.iter().find(|(head, _)| *head == heads[index]) {
                row.target = *target;
            }
        }
    }

    // 7b. The fields that waited for an `impl` written below them — one sized by an
    //     associated constant (`[MaybeUninit<u8>; i128::MAX_STR_LEN]`) is the shape
    //     `itoa` writes. Now that every constant exists, each resolves or reports
    //     the defect that stopped it.
    let mut waiting: Vec<(DefId, &PendingItem, ModuleId)> = Vec::new();
    for (def, item, module) in deferred {
        let params = res.params(def).to_vec();
        let scope = Scope::plain(&params, None);
        let mut scratch = Diags::new();
        res.building.push(def);
        let resolved = resolve_adt(store, &mut res, module, item, &scope, &mut scratch);
        res.building.pop();
        match resolved {
            Some(adt_def) => res.adts.push(def, adt_def),
            None if scratch.has_errors() => {
                for diagnostic in scratch.items() {
                    diags.push(diagnostic.clone());
                }
            }
            // A field sized by a module-level `const` waits for that constant's
            // row, which registration reads below; this one is retried after it.
            None => waiting.push((def, item, module)),
        }
    }
    // Module-level constants: their declared type, which every read site is checked
    // against. After the impls, because a type may be sized by an associated
    // constant (`const TABLE: [u16; u8::M]`). The initialiser is kept for the
    // checker to expand where the value is used, so a constant that builds a
    // generic tuple struct needs no instantiation here.
    for (def, item, module) in &pending {
        let PendingItem::Const(c) = item else { continue };
        if c.value.is_none() {
            continue;
        }
        let Some(value) = c.value.clone() else { continue };
        let span = store.defs.get(*def as usize).map(|row| Span::new(row.file, row.span_lo, 0)).unwrap_or(Span::DUMMY);
        let scope = Scope::plain(&[], None);
        let what = format!("the type of `{}`", c.name);
        if let Some(ty) = ty_of(store, &mut res, *module, &c.ty, &scope, &what, span, diags) {
            // A `static`'s initialiser is evaluated here, at the item: the value
            // it starts with is data in the object, and every body that names the
            // static reads that one place. A `const` is the value itself and needs
            // no storage.
            let (folded, fold_refusal) = match c.is_static {
                false => (None, None),
                true => {
                    let mut seen = vec![*def];
                    match const_data::fold(store, &mut res, *module, ty, &value, &mut seen) {
                        Ok(data) => (Some(data), None),
                        Err(LenMiss::Refused(reason)) => (None, Some(reason)),
                        Err(LenMiss::Waiting) => (None, Some("an initialiser this pass could not settle".to_owned())),
                    }
                }
            };
            res.values.push(ValueItem {
                def: *def,
                module: *module,
                name: c.name.clone(),
                ty,
                value,
                is_static: c.is_static,
                mutable: c.mutable,
                folded,
                fold_refusal,
                span,
            });
        }
    }

    // 7b-bis. Enum discriminants: the tag each variant's values carry.
    //
    //     A discriminant may name a module-level constant (`V = FLAG as i8`), and
    //     this pass is the first with those values read, so the tag chain is
    //     settled here rather than at registration: explicit values as folded,
    //     every later variant as the previous value plus one. `E0081` — two
    //     variants with one tag — is reported where the second is written.
    for (def, item, module) in &pending {
        let PendingItem::Enum(e) = item else { continue };
        if !e.variants.iter().any(|variant| variant.discriminant.is_some()) {
            continue;
        }
        let mut next = 0i128;
        let mut values: Vec<i128> = Vec::with_capacity(e.variants.len());
        let mut failed = false;
        for variant in &e.variants {
            let mut value = next;
            if let Some(expr) = &variant.discriminant {
                let mut seen = Vec::new();
                match const_expr(*module, store, &res, expr, Ty::Unit, &mut seen) {
                    Some(ConstVal::Int(written)) => value = written,
                    _ => {
                        refusal(
                            diags,
                            variant.name_span,
                            &format!(
                                "the discriminant of `{}` (this build folds an integer constant there, and this one names something it cannot read yet)",
                                variant.name
                            ),
                        );
                        failed = true;
                    }
                }
            }
            if let Some(earlier) = values.iter().position(|seen| *seen == value) {
                diags.error(
                    Code::DUPLICATE_DISCRIMINANT,
                    variant.name_span,
                    format!("discriminant value `{value}` already exists (it is `{}`'s)", e.variants[earlier].name),
                );
                failed = true;
            }
            values.push(value);
            next = value + 1;
        }
        if failed {
            continue;
        }
        if let Some(row) = res.adts.get_mut(*def) {
            for (variant, value) in row.variants.iter_mut().zip(values) {
                variant.value = value;
            }
        }
    }

    // 7c. The fields that waited for a module-level `const`: `tail: [u8; TAIL_BYTES]`
    //     is the shape `semver` writes, and the constant it names is a value this
    //     pass folds. Now that every constant exists, each resolves or reports the
    //     defect that stopped it.
    for (def, item, module) in waiting {
        let params = res.params(def).to_vec();
        let scope = Scope::plain(&params, None);
        let mut scratch = Diags::new();
        res.building.push(def);
        let resolved = resolve_adt(store, &mut res, module, item, &scope, &mut scratch);
        res.building.pop();
        match resolved {
            Some(adt_def) => res.adts.push(def, adt_def),
            None if scratch.has_errors() => {
                for diagnostic in scratch.items() {
                    diags.push(diagnostic.clone());
                }
            }
            None => {
                // Which field, and where. Every route that has a reason of its own
                // has already reported one by now — this pass runs after the alias
                // fixpoint — so a field whose type still has nothing is one naming a
                // refused alias or a type this build cannot lay out. Named at the
                // field, because `BUSTY001 the fields of def 1849 could not be
                // resolved` reached the reader as an internal code with no span and
                // a number that meant nothing to them.
                // Every kind of declaration, not only a `struct`: `anyhow` writes
                // this shape as an enum variant (`ChainState::Buffered { rest:
                // vec::IntoIter<&dyn StdError> }`), and an enum that got only the
                // guard below said nothing a reader could act on.
                let mut named = false;
                let adt_name = store.defs.get(def as usize).and_then(|row| store.get_str(row.name)).map(str::to_owned).unwrap_or_default();
                for (variant, fields) in adt_field_groups(item) {
                    for field in fields {
                        let mut scratch = Diags::new();
                        let what = format!("a field of `{adt_name}`");
                        // An instantiation inside this field may fail on a type
                        // the wrapper cannot form (`Wrap<T>` at `Wrap<&dyn E>`),
                        // which is refused where it is written. This walk is the
                        // one caller that can name the field the program wrote, so
                        // it says so instead of that sentence: it speaks whether or
                        // not the inner one was made.
                        res.unlaid_field = None;
                        let field_ty = ty_of(store, &mut res, module, &field.ty, &scope, &what, field.span, &mut scratch);
                        let inner_unlaid = res.unlaid_field.is_some();
                        if field_ty.is_none() && (!scratch.has_errors() || inner_unlaid) {
                            let where_ = match variant {
                                Some(variant) => format!("field `{}` of variant `{variant}` of `{adt_name}`", field.describe()),
                                None => format!("field `{}` of `{adt_name}`", field.describe()),
                            };
                            diags.error(
                                Code::UNSUPPORTED,
                                field.span,
                                format!("the type of {where_} has no layout in this build: the type or alias it names was refused where it was declared"),
                            );
                            res.layout_refusals.push((def, where_));
                            named = true;
                        }
                    }
                }
                if !named {
                    // The guard for a route nobody has found yet: located and named,
                    // so a reader can act on it rather than on a def number.
                    let row = store.defs.get(def as usize).cloned();
                    let span = row.as_ref().map(|row| Span::new(row.file, row.span_lo, 0)).unwrap_or(Span::DUMMY);
                    let name = row.and_then(|row| store.get_str(row.name)).map(str::to_owned).unwrap_or_default();
                    diags.error(
                        Code::NOT_BUILT,
                        span,
                        format!("the fields of `{name}` could not be resolved: a type they name has no layout in this build"),
                    );
                }
            }
        }
    }

    // Every struct that can be built has been, so the aliases still waiting asked
    // for one that cannot be: each names a type whose fields never settled, and is
    // a cycle or a second report of a refusal already given.
    alias_waiting = resolve_alias_rows(store, &mut res, alias_waiting, diags);
    report_alias_cycle(store, &alias_waiting, diags);

    // Every type's layout, now that every field has one. Nothing before this point
    // needs it: an impl's self type and its methods' signatures name types, and only
    // a `Copy` check, the zero-sized-use check and the backend lay one out.
    // The impls that bind associated types are read, so an instantiation built
    // while the declarations were being read can be substituted again: a field
    // that named `T::Buffer` while `T` stood for `u8` now names what the impl
    // bound it to. A projection that survives this is one nothing binds, and it is
    // refused by name rather than sized at the width of an open type.
    res.impls_read = true;
    for (clone, template, args) in std::mem::take(&mut res.pending_layouts) {
        let Some(adt) = res.adt(template).cloned() else { continue };
        let site = res.pending_sites.get(&clone).copied().unwrap_or(Span::DUMMY);
        // The template's bounds are obligations here exactly as they are at a
        // call: `Holder<u64>` written as a signature names an instantiation whose
        // argument does not implement `Sealed`, and rustc answers `E0277` at the
        // place it was written rather than at the projection that cannot settle.
        let params = res.params(template).to_vec();
        let broken = res.broken_bounds(store, template, &args).into_iter().find(|(arg, bound, _)| {
            let copy = res.trait_of(*bound).is_some_and(|decl| decl.builtin && decl.name == "Copy");
            !copy || !res.is_copy(store, *arg)
        });
        if let Some((arg, bound, bound_args)) = broken {
            let trait_name = res.bound_name(bound, &bound_args, &params);
            let arg_name = res.ty_name(arg);
            diags.error(
                Code::TRAIT_NOT_IMPLEMENTED,
                site,
                format!("the trait bound `{arg_name}: {trait_name}` is not satisfied"),
            );
            continue;
        }
        let mut variants = Vec::with_capacity(adt.variants.len());
        for variant in &adt.variants {
            let mut fields = Vec::with_capacity(variant.fields.len());
            for field in &variant.fields {
                match res.subst_ty(store, field.ty, &args) {
                    Some(ty) => fields.push(FieldDef { ty, ..field.clone() }),
                    None => {
// Unreachable from a program, and kept as a guard. Every route to a
                        // projection that survives substitution either fails the template's bound
                        // first — `Holder<u64>` with no `Sealed` impl is `E0277` at the
                        // instantiation — or has an impl that binds the name, which settles it.
                        // A corpus row asserting this sentence would need a program that satisfies
                        // the bound without binding the projection, and there is none; the guard is
                        // what makes that a refusal rather than a size read from an open type.
                                                diags.error(
                            Code::UNSUPPORTED,
                            field.span,
                            format!(
                                "an instantiation of `{}` whose field is an associated type nothing binds: its layout is only known once the projection is settled, and this build refuses rather than read an open type as its width",
                                adt.name
                            ),
                        );
                        continue;
                    }
                }
            }
            variants.push(VariantDef { fields, ..variant.clone() });
        }
        let repaired = AdtDef { variants, ..adt };
        // The span is the field's, not the instantiation's: a refusal that cannot
        // say where it happens sends a reader to the whole file.
        if let Some(_unbound) = repaired
            .variants
            .iter()
            .flat_map(|variant| variant.fields.iter())
            .find(|field| names_projection(store, &res, field.ty))
        {
// Unreachable from a program, and kept as a guard. Every route to a
            // projection that survives substitution either fails the template's bound
            // first — `Holder<u64>` with no `Sealed` impl is `E0277` at the
            // instantiation — or has an impl that binds the name, which settles it.
            // A corpus row asserting this sentence would need a program that satisfies
            // the bound without binding the projection, and there is none; the guard is
            // what makes that a refusal rather than a size read from an open type.
                        diags.error(
                Code::UNSUPPORTED,
                site,
                format!(
                    "an instantiation of `{}` whose field is an associated type nothing binds: no impl in scope settles the projection, and this build refuses rather than read an open type as its width",
                    repaired.name
                ),
            );
            continue;
        }
        if let Some(row) = res.adts.get_mut(clone) {
            *row = repaired.clone();
        }
        res.layouts.push(clone, layout_from_adt(&repaired));
    }

    // Every projection a field, a signature or a constant carries is settled here,
    // once the impls are read and *before* the layouts are computed: a
    // `struct Holder { field: <S as Tr<u8>>::Out }` was laid out from the
    // unresolved row and read at its use as the binding, which reached the backend
    // as a four-byte store into a two-byte slot. Settling the field types first
    // makes `compute_layouts` derive every layout from the settled shape, so an
    // enclosing struct is right by construction rather than by a second walk over
    // the defs a settlement touched.
    settle_projections(store, &mut res, diags);

    compute_layouts(&res.adts, &mut res.layouts, diags, &store.tuples, &store.pointees);

    // `DerefMut` promises `Deref` as a supertrait: an impl of the mutable
    // dereference with no immutable one beside it is rustc's E0277. It is checked
    // here, after every impl is registered, so the two may be written in either
    // order.
    for row in res.derefs.clone() {
        if !row.mutable {
            continue;
        }
        let head = res.head(row.self_ty);
        if !res.derefs.iter().any(|other| !other.mutable && res.head(other.self_ty) == head) {
            diags.error(
                Code::TRAIT_NOT_IMPLEMENTED,
                Span::DUMMY,
                format!(
                    "the trait bound `{}: Deref` is not satisfied: `DerefMut` requires `Deref`",
                    res.ty_name(row.self_ty)
                ),
            );
        }
    }

    // `impl Copy` obliges every field to be `Copy` — rustc's E0204 on the field that
    // is not — and this runs after every impl exists, because the field's own type
    // may be a struct whose `Copy` impl is declared further down the file. A
    // derived `impl Copy` is the same impl and meets the same check.
    copy_impls_are_plain(store, &mut res, diags);

    // Two obligations an impl carries are answered only by the whole crate — the
    // bounds on the associated types it binds, and its trait's supertraits — so
    // both are checked here rather than where the impl was read. `impl Encode for
    // u8` above `impl Sealed for u8`, and a binding of a type whose `impl Show`
    // comes later, are rustc's ordinary layouts, and neither may depend on the
    // order the blocks were written in.
    for header in res.impls.clone() {
        let Some(trait_def) = header.trait_def else { continue };
        let Some(decl) = res.trait_of(trait_def).cloned() else { continue };
        for supertrait in header.super_bounds() {
            let Some(args) = &supertrait.args else { continue };
            let shown = &args[..supertrait.written.min(args.len())];
            let bound = res.bound_name(supertrait.def, shown, &header.params());
            if !obligation_holds_args(store, &res, header.self_ty, supertrait.def, args, &header.params()) {
                // A missing `PartialEq` under `Eq` or `PartialOrd` is rustc's
                // "can't compare `X` with `X`", in its words and at its code: the
                // empty promise `PartialEq` makes is that two values of the type
                // can be compared at all, and that is what the sentence says. It
                // is the same sentence whether the impl above was written by hand
                // or by `#[derive]`, because it is the same impl.
                let subject = obligation_name(store, &res, header.self_ty, &header.params());
                let message = match res.trait_of(supertrait.def).map(|super_decl| super_decl.name.as_str()) {
                    Some("PartialEq") => format!("can't compare `{subject}` with `{subject}`"),
                    _ => format!("the trait bound `{subject}: {bound}` is not satisfied: `{}` requires it", decl.name),
                };
                diags.error(Code::TRAIT_NOT_IMPLEMENTED, header.span, message);
                continue;
            }
            // What the bound asks of the supertrait's associated types
            // (`trait UInt: Add<i64, Output = i64>`): the impl of the supertrait
            // *at the arguments the bound named* has to bind the name to the type
            // the bound wrote, which is rustc's E0271. Asked by the same key as the
            // obligation — trait and arguments — because `impl Add2<u8> for N` and
            // `impl Add2<i64> for N` are two rows that bind the same name to two
            // types, and a pooled answer accepts either.
            //
            // A binding this build cannot read is refused rather than accepted: the
            // obligation is an identity (trait, arguments, bindings), and answering
            // part of it silently is how a wrong `Output` ships.
            for (name, wanted) in &supertrait.bindings {
                let answered = res
                    .assoc_binding_for(store, header.self_ty, supertrait.def, args, name)
                    .or_else(|| header_binding(&header, supertrait.def, args, name));
                match answered {
                    Some(binding) if binding == *wanted => {}
                    Some(binding) => diags.error(
                        Code::ASSOC_TYPE_MISMATCH,
                        header.span,
                        format!(
                            "type mismatch resolving `<{} as {}>::{} == {}`",
                            obligation_name(store, &res, header.self_ty, &header.params()),
                            bound,
                            name,
                            res.ty_name(*wanted)
                        ),
                    ),
                    // No impl row of the supertrait exists in this crate: the trait
                    // is one the build answers itself (`Iterator`, `Into`,
                    // `Display`), and there is no row to disagree with.
                    None if !res.impls.iter().any(|other| other.trait_def == Some(supertrait.def)) => {}
                    // Nothing in the crate says what the instantiation binds `name`
                    // to, so the promise is not kept — rustc's E0277 on the bound
                    // rather than a refusal of the surface: the surface is read, the
                    // answer is that there is none.
                    None => diags.error(
                        Code::TRAIT_NOT_IMPLEMENTED,
                        header.span,
                        format!(
                            "the trait bound `{}: {}` is not satisfied: nothing binds `{}` for this instantiation",
                            obligation_name(store, &res, header.self_ty, &header.params()),
                            bound,
                            name
                        ),
                    ),
                }
            }
        }
        // The declaration's bounds are written in *its* parameter scope — `Self` at
        // index 0, its own type parameters after — so the impl supplies the
        // substitution: its self type stands for `Self` and its trait arguments for
        // the declaration's parameters.
        let mut decl_args: Vec<Ty> = Vec::with_capacity(1 + header.trait_args().len());
        decl_args.push(header.self_ty);
        decl_args.extend(header.trait_args().iter().copied());
        for (name, binding) in header.assoc() {
            let Some(declared) = decl.assoc_types.iter().find(|declared| &declared.name == name) else { continue };
            for bound in &declared.bounds {
                let Some(args) = &bound.args else { continue };
                let args: Option<Vec<Ty>> = args.iter().map(|arg| res.subst_ty(store, *arg, &decl_args)).collect();
                // A bound whose arguments this build cannot settle names no
                // instantiation to ask about. It is skipped rather than failing
                // every impl of the trait, as a supertrait bound with unread
                // arguments already is.
                let Some(args) = args else { continue };
                let shown = &args[..bound.written.min(args.len())];
                let asked = res.bound_name(bound.def, shown, &header.params());
                // A bound written with no argument list asks the same obligation a
                // bare bound does, and `obligation_holds` is the one that reads the
                // promise a *declaration* makes about such a subject: serde's
                // `where A: SeqAccess<'de>` owes `A::Error: Error` because
                // `trait SeqAccess<'de>` puts that bound on its `Error`.
                // A binding a candidate impl writes on its own parameter is a
                // promise about the argument, and the trait bounds alone do not read
                // it: `where I: Iterator<Item = T>` also denies `T` to be anything
                // but `I`'s item, which is the only place left to disagree when the
                // subject pinned `T` itself.
                if let Some(disagreement) = pins_disagree(store, &mut res, *binding, bound.def) {
                    diags.error(Code::ASSOC_TYPE_MISMATCH, header.span, disagreement);
                    continue;
                }
                let holds = if args.is_empty() {
                    obligation_holds(store, &res, *binding, bound.def, &header.params())
                } else {
                    obligation_holds_args(store, &res, *binding, bound.def, &args, &header.params())
                };
                if !holds {
                    diags.error(
                        Code::TRAIT_NOT_IMPLEMENTED,
                        header.span,
                        format!(
                            "the trait bound `{}: {}` is not satisfied: the bound on `{}` requires it",
                            obligation_name(store, &res, *binding, &header.params()),
                            asked,
                            name
                        ),
                    );
                    continue;
                }
                for (assoc_name, wanted) in &bound.bindings {
                    let wanted = res.subst_ty(store, *wanted, &decl_args);
                    let answered = res
                        .assoc_binding_for(store, *binding, bound.def, &args, assoc_name)
                        .or_else(|| header_binding(&header, bound.def, &args, assoc_name));
                    match (answered, wanted) {
                        (Some(answer), Some(wanted)) if answer == wanted => {}
                        (Some(_), Some(wanted)) => diags.error(
                            Code::ASSOC_TYPE_MISMATCH,
                            header.span,
                            format!(
                                "type mismatch resolving `<{} as {}>::{} == {}`",
                                obligation_name(store, &res, *binding, &header.params()),
                                asked,
                                assoc_name,
                                res.ty_name(wanted)
                            ),
                        ),
                        // No impl row of the bound's trait exists in this crate: the
                        // trait is one the build answers itself, and there is no row
                        // to disagree with — the same tolerance the supertrait
                        // bindings get.
                        (None, _) if !res.impls.iter().any(|other| other.trait_def == Some(bound.def)) => {}
                        // A bound this build cannot read is refused rather than
                        // accepted: the obligation is an identity, and answering
                        // part of it silently is how a wrong binding ships.
                        _ => diags.error(
                            Code::TRAIT_NOT_IMPLEMENTED,
                            header.span,
                            format!(
                                "the trait bound `{}: {}` is not satisfied: nothing binds `{}` for this instantiation",
                                obligation_name(store, &res, *binding, &header.params()),
                                asked,
                                assoc_name
                            ),
                        ),
                    }
                }
            }
        }
    }

    // A derived builtin trait operates on every field, so a container field
    // obliges its *element* to implement the trait: rustc reports that obligation
    // as `E0277` from inside its own expansion, and this pass reports the same
    // bound for the impl a derive wrote here.
    derived_containers_are_plain(store, &res, diags);

    // Coherence, now that every impl exists. It cannot run inside `register_impl`:
    // whether the reading impl's bound can hold for the arguments it took is a fact
    // about the whole crate, and reading it as each impl arrived made the answer —
    // and whether a program was E0119 or accepted — a function of source order.
    check_coherence(store, &res, diags);

    // 7. A zero-sized struct has no LLVM storage, so a parameter or a field of one
    //    has no slot in the ABI or in the layout. Both are refused by name here,
    //    once every field type and every signature exists, rather than emitted as a
    //    `void` member LLVM would reject.
    zero_sized_uses_are_plain(store, &res, diags);
    locate_builtins(store, &mut res);
    // A union's field is read by copying it, so every field must be `Copy` (or
    // hold something that is, behind `ManuallyDrop`) — rustc's E0740. It runs
    // after `copy_impls_are_plain` because a field's own `Copy` impl may be
    // declared below the union, and after `locate_builtins` because
    // `ManuallyDrop` is the other half of the rule and is found there.
    union_fields_are_copy(store, &res, diags);
    sort_places(&mut res);
    res
}

/// Every field of an `impl Copy` is `Copy`, which is what makes the marker true.
///
/// rustc's E0204 names the field that is not; a copy of a value that owns a buffer
/// would be two owners of one allocation and a double free, so the impl is refused
/// rather than accepted as a promise nothing keeps.
fn copy_impls_are_plain(store: &Store, res: &mut Resolution, diags: &mut Diags) {
    // The instantiation an `impl Copy for W<u64>` names: its arguments are what a
    // parameter in the layout stands for, and a bare `impl<T> Copy for W<T>` has
    // none, so its parameters stay parameters.
    let args_of = |self_ty: Ty| match self_ty {
        Ty::App(app) => res.apps.get(app as usize).map(|(_, args)| args.to_vec()).unwrap_or_default(),
        _ => Vec::new(),
    };
    let clone_marker = res.builtin_trait_def("Clone");
    for header in &res.impls {
        let Some(trait_def) = header.trait_def else { continue };
        let Some(decl) = res.trait_of(trait_def) else { continue };
        if !decl.builtin || decl.name != "Copy" {
            continue;
        }
        let Ty::Adt(def) = res.head(header.self_ty) else { continue };
        // `Copy` requires `Clone`: rustc's E0277 on the `Copy` impl, which a
        // hand-written `impl Copy for S {}` beside no `Clone` impl meets here too.
        // A `#[derive(Copy)]` without `Clone` is refused at the derive first, so
        // this fires for the written impl alone. The question is asked by head,
        // like the field walk below: `impl Clone for W<u64>` answers for the
        // instantiation a `impl Copy for W<u64>` names.
        let has_clone = clone_marker.is_some_and(|marker| {
            res.impls.iter().any(|other| other.trait_def == Some(marker) && res.head(other.self_ty) == Ty::Adt(def))
        });
        if !has_clone {
            let name = res.adt_name(def).unwrap_or("this type").to_owned();
            diags.error(
                Code::TRAIT_NOT_IMPLEMENTED,
                header.span,
                format!("the trait bound `{name}: Clone` is not satisfied: `Copy` requires `Clone`, and nothing implements `Clone` for `{name}`"),
            );
            continue;
        }
        let args = args_of(header.self_ty);
        let Some(adt) = res.adt(def) else { continue };
        let Some(layout) = res.layout(def) else { continue };
        let mut refused = false;
        for (variant, laid) in layout.variants.iter().enumerate() {
            for (index, field_ty) in laid.fields.iter().enumerate() {
                let copy = copyable_field(store, res, def, *field_ty, &args, &header.params());
                if copy == FieldCopy::Copy {
                    continue;
                }
                let field = adt.field(variant as u32, index as u32);
                let what = match field.and_then(|field| field.name.clone()) {
                    Some(name) => format!("field `{name}`"),
                    None => format!("field `{index}`"),
                };
                // An instantiation this pass cannot read — `impl Copy for W<u64>`,
                // whose arguments registration does not carry — is refused by name
                // rather than answered with a code rustc does not give it.
                let unread = match &copy {
                    FieldCopy::Unreadable(param) => Some(param.clone()),
                    _ => None,
                };
                let shown = match *field_ty {
                    Ty::Param(which) => match header.params().get(which as usize) {
                        Some(param) => param.name.clone(),
                        None => "a generic parameter".to_owned(),
                    },
                    Ty::GenVar(_) => "a generic parameter".to_owned(),
                    other => res.ty_name(other),
                };
                match unread {
                    Some(param) => diags.error(
                        Code::UNSUPPORTED,
                        field.map_or(header.span, |field| field.span),
                        format!(
                            "an `impl Copy` for `{}` whose {what} has type `{param}`: this build checks a `Copy` impl against the type's declared layout, and does not read the argument an instantiation like `{}<…>` names",
                            adt.name, adt.name
                        ),
                    ),
                    None => diags.error(
                        Code::COPY_NOT_IMPLEMENTED,
                        field.map_or(header.span, |field| field.span),
                        format!(
                            "the trait `Copy` cannot be implemented for this type: {what} of `{}` has type `{shown}`, which is not `Copy` (a `String`, a `Vec` and a `Box` own what they point at, and a `&mut` or an unbounded generic parameter is not `Copy`)",
                            adt.name
                        ),
                    ),
                }
                refused = true;
                break;
            }
            if refused {
                break;
            }
        }
        // Only an impl whose every field checked out makes the type copyable: a
        // refused one is a diagnostic the phase carries, not a marker a later pass
        // may read.
        if !refused {
            res.copies.insert(def);
        }
    }
}

/// Every union field must be `Copy` or wrapped in `ManuallyDrop`, which is what
/// makes a field read a copy rather than a move out of bytes nobody owns. rustc's
/// E0740, reported on the field that breaks the rule.
fn union_fields_are_copy(store: &Store, res: &Resolution, diags: &mut Diags) {
    for (def, adt) in res.adts.iter() {
        if adt.kind != AdtKind::Union {
            continue;
        }
        let params = res.params(*def);
        for variant in &adt.variants {
            for field in &variant.fields {
                if copyable_field(store, res, *def, field.ty, &[], params) == FieldCopy::Copy {
                    continue;
                }
                // `ManuallyDrop<T>` is the other half of the rule: it promises the
                // end of a scope releases the value, so the union may hold one
                // whatever it wraps.
                if let Ty::Adt(head) = res.head(field.ty) {
                    if matches!(res.builtin_kind(head), Some((busty_store::BuiltinKind::ManuallyDrop, _))) {
                        continue;
                    }
                }
                diags.error(
                    Code::UNION_FIELD_NOT_COPY,
                    field.span,
                    format!(
                        "field must implement `Copy` or be wrapped in `ManuallyDrop<...>` to be used in a union: `{}` is not `Copy`, and a union field with drop side-effects that nobody runs would leak what it holds",
                        res.ty_name(field.ty)
                    ),
                );
            }
        }
    }
}

/// Whether the item's origin says a builtin `#[derive(…)]` wrote it.
///
/// A proc-macro derive's items carry ``… from crate `name` `` — a different
/// origin — because what a linked crate's expander emits is that crate's business.
/// A builtin derive is this compiler writing rustc's own expansion, so the
/// obligations rustc's expansion carries are this impl's too.
fn written_by_a_builtin_derive(origin: Option<&str>) -> bool {
    origin.is_some_and(|origin| origin.starts_with("`#[derive(") && !origin.contains(" from crate "))
}

/// The traits a builtin derive writes, which are the ones whose derived impl
/// operates on every field.
fn derived_trait(name: &str) -> bool {
    matches!(name, "Clone" | "Debug" | "PartialEq" | "Eq" | "Ord" | "PartialOrd" | "Hash")
}

/// A container field of a **derived** impl obliges its element to implement the
/// trait, which is rustc's `E0277` from inside its own expansion: `#[derive(Clone)]
/// struct S { v: Vec<NotClone> }` clones every element, so `NotClone: Clone` is
/// what the program needs and does not have.
///
/// The check is here rather than at the derive because the derive runs before any
/// impl is registered and cannot answer whether the element has one; it runs after
/// every impl exists, like the `Copy` walk above, and reads the instantiation the
/// field's type was checked to rather than its spelling.
fn derived_containers_are_plain(store: &Store, res: &Resolution, diags: &mut Diags) {
    for header in &res.impls {
        if !header.derived {
            continue;
        }
        let Some(trait_def) = header.trait_def else { continue };
        let Some(name) = res.trait_of(trait_def).map(|declared| declared.name.clone()) else { continue };
        if !derived_trait(&name) {
            continue;
        }
        let Ty::Adt(def) = res.head(header.self_ty) else { continue };
        let Some(adt) = res.adt(def) else { continue };
        let Some(layout) = res.layout(def) else { continue };
        let mut refused = false;
        for (variant, laid) in layout.variants.iter().enumerate() {
            for (index, field_ty) in laid.fields.iter().enumerate() {
                let Some((inner, what)) = container_element(store, *field_ty) else { continue };
                // The trait this impl names is the one the element is obliged by:
                // no lookup by name, so a crate's own `trait Clone` cannot be
                // mistaken for the prelude's builtin one.
                if res.implements(store, inner, trait_def) {
                    continue;
                }
                let field = adt.field(variant as u32, index as u32);
                let named = match field.and_then(|field| field.name.clone()) {
                    Some(name) => format!("`{name}`"),
                    None => format!("`{index}`"),
                };
                diags.error(
                    Code::TRAIT_NOT_IMPLEMENTED,
                    field.map_or(header.span, |field| field.span),
                    format!(
                        "the trait bound `{}: {name}` is not satisfied: the `#[derive({name})]` on `{}` operates on every {what} of field {named}, and `{}` has no `{name}` impl",
                        res.ty_name(inner),
                        adt.name,
                        res.ty_name(inner)
                    ),
                );
                refused = true;
                break;
            }
            if refused {
                break;
            }
        }
    }
}

/// A container field's element, when it is a type a bound can be stated about. A
/// number, a `bool` and a `char` implement every trait a derive writes here.
fn container_element(store: &Store, ty: Ty) -> Option<(Ty, &'static str)> {
    match ty {
        Ty::Vec { elem } | Ty::Array { elem, .. } => match elem {
            ElemTy::Adt(def) => Some((Ty::Adt(def), "element")),
            _ => None,
        },
        Ty::Option { elem } => match elem {
            ElemTy::Adt(def) => Some((Ty::Adt(def), "payload")),
            _ => None,
        },
        Ty::Box(pointee) => match store.pointee_of(pointee) {
            Some(Ty::Adt(def)) => Some((Ty::Adt(def), "pointee")),
            _ => None,
        },
        _ => None,
    }
}

/// Whether a field of an `impl Copy` is itself copyable. A parameter is what the
/// impl's own bound says it is, and a named type is copyable when a `Copy` impl of
/// it exists in this crate.
#[derive(PartialEq)]
enum FieldCopy {
    /// The field is `Copy` in this build.
    Copy,
    /// rustc refuses the impl too, with `E0204`.
    NotCopy,
    /// A parameter this build cannot resolve: the impl names an instantiation whose
    /// arguments registration does not carry, so there is no `E0204` to answer.
    Unreadable(String),
}

fn copyable_field(store: &Store, res: &Resolution, def: DefId, ty: Ty, args: &[Ty], params: &[GenericParam]) -> FieldCopy {
    match ty {
        Ty::Bool | Ty::Char | Ty::Int(_) | Ty::Float(_) | Ty::Unit | Ty::Never | Ty::Str => FieldCopy::Copy,
        // `&mut str` is a mutable borrow and `str` has no size to copy: rustc's
        // marker bounds agree, and a `?Sized` field is refused before this.
        // `str` and `dyn Trait` are unsized: neither has a size to copy, and a
        // field of either is refused before this question is asked.
        Ty::StrMut | Ty::StrPointee | Ty::DynPointee { .. } => FieldCopy::NotCopy,
        Ty::Opaque(_) => FieldCopy::Unreadable("an opaque `impl Trait` type".to_owned()),
        Ty::Assoc(_) | Ty::AssocRef { .. } => FieldCopy::NotCopy,
        // A shared borrow is a value with no owner; a mutable one is not `Copy` in
        // rustc either, and two `&mut` to one place is the aliasing rule the marker
        // exists to keep.
        Ty::Ref { mutable: true, .. }
        | Ty::PrimRef { mutable: true, .. }
        | Ty::OptRef { mutable: true, .. }
        | Ty::RefTo { mutable: true, .. } => FieldCopy::NotCopy,
        Ty::Ref { .. } | Ty::PrimRef { .. } | Ty::OptRef { .. } | Ty::RefTo { .. } => FieldCopy::Copy,
        Ty::Slice { .. } | Ty::RawPtr { .. } | Ty::FnPtr(_) | Ty::FnItem(_) => FieldCopy::Copy,
        // An owning block is never `Copy`, and `Box<str>` owns one exactly as
        // `Box<[T]>` does.
        Ty::Box(_) | Ty::BoxUnsized(_) | Ty::BoxSlice { .. } | Ty::BoxStr => FieldCopy::NotCopy,
        // A parameter is `Copy` where the instantiation gave it a type, and
        // otherwise only where the impl's own bound says so: `impl<T: Copy> Copy
        // for W<T>` is rustc's accepted program, and `impl<T> Copy for W<T>` is its
        // E0204. An impl that declares no parameter but whose layout still holds one
        // names an instantiation this pass cannot read, and that is a refusal by
        // name rather than a code.
        Ty::Param(which) => match args.get(which as usize) {
            Some(arg) => copyable_field(store, res, def, *arg, &[], params),
            None => match params.get(which as usize) {
                Some(param) => match res.builtin_trait_def("Copy") {
                    Some(copy_marker) if param.bounds.contains(&copy_marker) => FieldCopy::Copy,
                    _ => FieldCopy::NotCopy,
                },
                None => {
                    // The name the type's own declaration gave the parameter.
                    let named = res.params(def).get(which as usize).map(|param| param.name.clone());
                    FieldCopy::Unreadable(named.unwrap_or_else(|| "a generic parameter".to_owned()))
                }
            },
        },
        Ty::ParamRef { .. } | Ty::GenVar(_) | Ty::GenRef { .. } | Ty::App(_) | Ty::AppRef { .. } => FieldCopy::NotCopy,
        // A constant is an argument, never a field: nothing that asks whether a
        // field is `Copy` can be holding one.
        Ty::Const(_) | Ty::ConstParam(_) => FieldCopy::NotCopy,
        Ty::IntVar(_) | Ty::FloatVar(_) => FieldCopy::Copy,
        Ty::Adt(def) => match res.implements_builtin(store, Ty::Adt(def), "Copy") {
            true => FieldCopy::Copy,
            false => FieldCopy::NotCopy,
        },
        Ty::Array { elem, .. } | Ty::ArrayParam { elem, .. } | Ty::Option { elem } => match elem {
            ElemTy::Adt(def) => match res.implements_builtin(store, Ty::Adt(def), "Copy") {
                true => FieldCopy::Copy,
                false => FieldCopy::NotCopy,
            },
            _ => FieldCopy::Copy,
        },
        // A trait object is unsized behind its pointer: an owning one is a box by
        // another name, and a borrow of one is a borrow.
        Ty::Dyn { owned: true, .. } => FieldCopy::NotCopy,
        Ty::Dyn { .. } => FieldCopy::Copy,
        Ty::String | Ty::Vec { .. } | Ty::Box(_) | Ty::BoxUnsized(_) | Ty::BoxSlice { .. } | Ty::Closure(_) | Ty::Ptr(_) => FieldCopy::NotCopy,
        // A tuple is `Copy` when each of its members is, which is rustc's builtin
        // impl for every tuple whose elements are `Copy`.
        Ty::Tuple(index) => match store.tuple_of(index) {
            Some(elements) if elements.iter().all(|member| copyable_field(store, res, def, *member, args, params) == FieldCopy::Copy) => {
                FieldCopy::Copy
            }
            _ => FieldCopy::NotCopy,
        },
    }
}

/// The answer to one bound, where "cannot be proved" and "re-asked itself" are
/// two different facts: rustc reports the second as E0275 rather than E0277.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BoundAnswer {
    Holds,
    No,
    Overflow,
}

/// How many obligations may nest inside one another before a question is called
/// a cycle. rustc's `recursion_limit` is 128 and the sentence at that depth is
/// E0275; each nested obligation costs this build a deeper Rust frame than it
/// costs rustc, so the number is smaller and the answer is the same one.
const OBLIGATION_DEPTH_LIMIT: u32 = 48;

thread_local! {
    /// The obligation depth of the question being answered on this thread. The
    /// compiler resolves one crate at a time, so a thread local is the whole of
    /// the state this needs; every frame that enters restores the depth it found.
    static ENTER: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// Whether the question in progress ran past that depth.
    static OVERFLOWED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// One item's shape before its field types are resolved.
enum PendingItem<'a> {
    Fn(&'a FnTree),
    Const(&'a ConstTree),
    Struct(&'a StructTree),
    Union(&'a StructTree),
    Enum(&'a EnumTree),
    Trait(&'a TraitTree),
    TypeAlias(&'a TypeAliasTree),
}

/// Whether a reference may point at this type: any type this build names and lays
/// out, except the ones that have a reference variant of their own (`Ty::Ref` for
/// an `Adt`, `Ty::PrimRef`, `Ty::ParamRef`, `Ty::AssocRef`, `Ty::Slice`,
/// `Ty::Str`, `Ty::Dyn`) and except a type still holding an inference variable,
/// whose size nothing has settled.
/// Whether this build can form a reference to `ty` at all. A `&U` parameter of a
/// generic item is instantiated at `U = arg` only when this answers `true`: a
/// `String`, a `Vec<T>` or a tuple is the `RefTo` row a written `&String` already
/// resolves to, a number is its own `PrimRef`, and a `str` is the value this build
/// already spells for it.
fn referenced_shape(ty: Ty) -> bool {
    // A container is answered by `reference_pointee`: its reference is the `RefTo`
    // row, so this never has to intern a `Vec<T>` element to answer yes.
    matches!(ty, Ty::Adt(_) | Ty::App(_) | Ty::Param(_) | Ty::Str)
        || ElemTy::inline_of(ty).is_some()
        || reference_pointee(ty)
}

fn reference_pointee(ty: Ty) -> bool {
    !matches!(
        ty,
        // `()` is the one sized type here whose name is not an item: the
        // reference to it is the same `RefTo` row a container's is, and a
        // `&self` receiver on an `impl … for ()` is that row, so it is not
        // excluded.
        Ty::Never
            | Ty::IntVar(_)
            | Ty::FloatVar(_)
            | Ty::GenVar(_)
            | Ty::Param(_)
            | Ty::Assoc(_)
            | Ty::Ref { .. }
            | Ty::PrimRef { .. }
            | Ty::RawPtr { .. }
            | Ty::RefTo { .. }
            | Ty::Slice { .. }
            | Ty::Str
            | Ty::StrMut
            // `str` is unsized, and the reference to it is the fat pair `Ty::Str`
            // names — never a one-word `RefTo` row.
            | Ty::StrPointee
            | Ty::Dyn { .. }
    )
}

/// Whether this type is a container the header cannot key a call against even
/// though its element is one of the enclosing item's parameters: an array whose
/// length is that parameter (`[A; N]`, which would need one impl to answer for
/// every length, and nothing here keys a call on a const).
///
/// Nothing else is one any more. A vector, an option or a slice of the parameter
/// has a template arm in [`Resolution::match_template_in`], so a call settles
/// which impl it means — `impl<T> Serialize for Option<T>` and `impl<T>
/// Serialize for [T]` are serde's own headers. The slice needed its receiver
/// spelled as well as its template arm, because a slice's `&self` is the
/// two-word view (`Ty::Slice`) rather than a reference to a settled self type. A
/// box never was one: its pointee is a `Ty` row rather than an element, so
/// `Box<A>` is keyed by `candidate_fits` like any other pointer.
fn open_container_element(ty: Ty) -> bool {
    matches!(ty, Ty::ArrayParam { .. })
}

/// Whether a reference type names a type parameter anywhere inside it: `S<T>` does,
/// `S<i32>` does not. It is the structural half of the elision rule — the lifetime a
/// returned borrow has is the one of the reference whose pointee mentions it.
fn mentions_param(store: &Store, res: &Resolution, ty: Ty, index: u32, depth: usize) -> bool {
    if depth > 8 {
        return false;
    }
    match ty {
        Ty::Param(own) => own == index,
        Ty::App(id) => res
            .apps
            .get(id as usize)
            .map(|(_, args)| args.iter().any(|arg| mentions_param(store, res, *arg, index, depth + 1)))
            .unwrap_or(false),
        Ty::Adt(def) => res
            .instance(def)
            .map(|row| row.args.iter().any(|arg| mentions_param(store, res, *arg, index, depth + 1)))
            .unwrap_or(false),
        Ty::RefTo { pointee, .. } | Ty::Ptr(pointee) | Ty::Box(pointee) => {
            store.pointee_of(pointee).is_some_and(|row| mentions_param(store, res, row, index, depth + 1))
        }
        Ty::Tuple(id) => store
            .tuple_of(id)
            .map(|elements| elements.iter().any(|element| mentions_param(store, res, *element, index, depth + 1)))
            .unwrap_or(false),
        Ty::Array { elem: ElemTy::Tuple(id), .. } => store
            .tuple_of(id)
            .map(|elements| elements.iter().any(|element| mentions_param(store, res, *element, index, depth + 1)))
            .unwrap_or(false),
        _ => false,
    }
}

/// The refusals every struct and enum shares: a parameter kind this build does
/// not implement, and an attribute. A derive is not one of them: the expansion
/// phase runs the macro and refuses what it cannot host. Each changes what the
/// declaration means — a derive writes an `impl`, a `cfg` decides whether the
/// item exists at all — so each is a refusal by name rather than a dropped fact.
///
/// A `where` clause is not one either: it is folded into the parameter rows at
/// pass 2 by [`where_bounds`], the way a function's is, so `struct S<T> where T:
/// Show` constrains `T` exactly as `struct S<T: Show>` does. A clause whose
/// subject is not a parameter is refused there, by name.
fn structure_is_plain(generics: &busty_syntax::GenericsTree, span: Span, diags: &mut Diags) -> bool {
    if let Some(text) = &generics.unsupported {
        refusal(diags, span, text);
        return false;
    }
    true
}

/// The alias parameter list this build implements: plain type parameters, and a
/// default on the trailing ones (`type Result<T, E = Error> = …`). A bound or a
/// `where` clause would change what the alias means, so a shape that writes one
/// is refused by name rather than accepted and then ignored. A default that is
/// not in the trailing run is refused in rustc's own words: an omitted argument
/// fills positions from the end, so a position with no default after one with a
/// default is a use this build would have to read out of order.
fn alias_generics_plain(generics: &busty_syntax::GenericsTree, span: Span, diags: &mut Diags) -> bool {
    if let Some(text) = &generics.unsupported {
        refusal(diags, span, text);
        return false;
    }
    if generics.where_clause {
        refusal(diags, span, "a `where` clause on a type alias");
        return false;
    }
    let mut defaulted = false;
    for param in &generics.params {
        if param.is_const {
            refusal(diags, span, &format!("the const parameter `{}` on a type alias", param.name));
            return false;
        }
        if !param.bounds.is_empty() {
            refusal(diags, span, &format!("a bound on the type alias parameter `{}`", param.name));
            return false;
        }
        match (param.default.is_some(), defaulted) {
            (true, _) => defaulted = true,
            (false, true) => {
                diags.error(
                    Code::UNSUPPORTED,
                    param.span,
                    "generic parameters with a default must be trailing".to_owned(),
                );
                return false;
            }
            (false, false) => {}
        }
    }
    true
}

/// One generic parameter list, with each bound resolved to the trait it names. A
/// bound on a trait this crate does not declare is rustc's E0405.
/// A trait bound this build accepts and does not check: `Copy`, `Send`, `Sync`,
/// `Sized` and `Unpin` are markers rustc's own compiler decides from a type's
/// shape, and this build has no `Copy` trait to implement. The bound is honoured
/// as "no restriction" rather than refused, because refusing it refuses every
/// generic item a published crate writes — and what it promises is enforced where
/// it can be: a body that copies a value which owns something is refused by the
/// move rules at the instantiation, which is the one place the promise is testable
/// here. `compiler/corpus/README.md` names the divergence.
fn marker_bound(name: &str) -> bool {
    // A bare name, or the path the standard library declares it at: `Copy` and
    // friends are `std::marker`/`core::marker` traits, and any other qualifier is a
    // module of the reader's — a path that does not resolve is a missing trait
    // rather than a marker this build lets by.
    let (qualifier, bare) = match name.rsplit_once("::") {
        Some((qualifier, bare)) => (Some(qualifier), bare),
        None => (None, name),
    };
    matches!(bare, "Copy" | "Send" | "Sync" | "Sized" | "Unpin")
        && qualifier.is_none_or(|head| head == "std::marker" || head == "core::marker")
}

/// Whether this build can answer a marker bound's obligation for a concrete
/// argument: `Copy` alone, whose builtin rule is a scalar or an implementation.
/// `Sized` is settled where a type is declared, and the auto traits are not
/// modelled at all, so neither is judged at a call.
fn enforced_marker(name: &str) -> bool {
    name == "Copy"
}

/// The marker's own name, without a module path in front of it.
fn marker_name(name: &str) -> &str {
    name.rsplit_once("::").map(|(_, bare)| bare).unwrap_or(name)
}

/// The names `marker_bound` lets by, in one place: a bound that resolved to the row
/// the build materialises for one of them is the same marker bound as one that
/// resolved to nothing.
const MARKER_NAMES: [&str; 5] = ["Copy", "Send", "Sync", "Sized", "Unpin"];

/// The marker a resolved bound *is*, when its trait is the row this build
/// materialised for a marker.
fn resolved_marker_name(res: &Resolution, def: DefId) -> Option<&'static str> {
    MARKER_NAMES.into_iter().find(|name| res.builtin_trait_def(name) == Some(def))
}

/// Record a bound that resolved to a trait, and the marker name it stands for when
/// that trait is one this build materialises a row for. `T: Copy` written before
/// `Copy`'s row exists takes the marker-name path and records both the name and the
/// row; the same bound written after it resolves here. Recording the name in both
/// cases is what keeps the two registrations one thing — `Copy` is read by name
/// where a body's copyability is decided, and a parameter that carries the
/// obligation in `bounds` alone answers that its type copies nothing.
fn push_resolved_bound(res: &Resolution, def: DefId, bounds: &mut Vec<DefId>, markers: &mut Vec<String>) {
    bounds.push(def);
    if let Some(name) = resolved_marker_name(res, def) {
        markers.push(name.to_owned());
    }
}

/// How many type parameters a trait declares, `Self` not counted: `trait Show`
/// takes none and `trait Carrier<K>` takes one. `Self` is registered at position 0
/// of every trait's parameter list, so the count is one less than the list's.
fn trait_param_count(res: &Resolution, def: DefId) -> usize {
    res.params(def).len().saturating_sub(1)
}

/// The positions of a trait's parameters a use has to write: every one before the
/// first that declares a default. rustc's E0107 is about this number rather than
/// about defaults in general — `trait Add<Rhs = Self>` may be written bare, and
/// `trait Foo<A, B = u8>` has to write `A` while `B` may be left out — so a rule
/// that counted parameters would refuse `impl Add for S` and one that asked for a
/// default in every omitted position would accept `T: Foo`.
fn trait_required(res: &Resolution, def: DefId) -> usize {
    let params = res.params(def);
    params
        .iter()
        .skip(1)
        .position(|param| param.default.is_some())
        .unwrap_or_else(|| params.len().saturating_sub(1))
}

/// Check the arguments a trait path wrote against the arity its declaration
/// requires, in rustc's sentence for the mistake. Every position that names a
/// trait comes through here — a parameter list, a `where` clause, the bound on an
/// associated type, a supertrait list and an `impl` header — so the five agree on
/// what `T: core::ops::RangeBounds` means, and no position reads the path as the
/// bare trait.
///
/// `supplied` counts the written type arguments only; the associated-type
/// bindings beside them (`T: Iterator<Item = u8>`) are not arguments. A path that
/// wrote none where the declaration requires some is "missing generics for trait
/// `X`", and a wrong count either way is the takes/supplied sentence. `None`
/// after reporting, so the caller stops at the first complaint.
fn trait_arity(res: &Resolution, def: DefId, supplied: usize, span: Span, diags: &mut Diags) -> Option<()> {
    let total = trait_param_count(res, def);
    let required = trait_required(res, def);
    if supplied >= required && supplied <= total {
        return Some(());
    }
    if supplied == 0 {
        diags.error(Code::GENERIC_ARGS, span, format!("missing generics for trait `{}`", res.trait_name_of(def)));
        return None;
    }
    let noun = |count: usize| if count == 1 { "argument" } else { "arguments" };
    let verb = if supplied == 1 { "was" } else { "were" };
    diags.error(
        Code::GENERIC_ARGS,
        span,
        format!(
            "trait takes {total} generic {} but {supplied} generic {} {verb} supplied",
            noun(total),
            noun(supplied)
        ),
    );
    None
}

/// Whether a trait declaration promises `Sized` of its own `Self`: the one
/// promise that makes a supertrait applied to `Self` by value well formed.
///
/// `Sized` is not the only name that keeps that promise: `Copy` has `Sized` as
/// its own supertrait, so `trait UInt: Copy + Add<Output = Self>` is rustc-valid —
/// `Add`'s implicit `Sized` is discharged by the `Copy` bound beside it. Reading
/// the promise from the name alone refused that declaration while `Sized` written
/// out was accepted, which is a difference rustc does not have.
fn declared_sized(tree: &TraitTree) -> bool {
    let promises = |name: &str| {
        marker_bound(name) && matches!(marker_name(name), "Sized" | "Copy")
    };
    tree.supertraits.iter().any(|bound| match bound {
        BoundTree::Trait(name) => promises(name),
        BoundTree::Applied { name, .. } | BoundTree::HigherRanked { name, .. } => promises(name),
        _ => false,
    })
}

/// Where a parameter list's defaults are read: a trait's are types the trait's
/// own parameters name (`trait Add<Rhs = Self>` fills `Rhs` with `Ty::Param(0)`),
/// while an alias's are substituted at a use site that has no parameter scope at
/// all, so a default that names a parameter is a shape this build refuses.
#[derive(Clone, Copy, PartialEq)]
enum DefaultSite {
    Trait,
    Alias,
    /// A struct's or an enum's list. Like a trait's it is read in the parameter
    /// scope, and unlike an alias's a default that names another parameter is
    /// allowed: the use site substitutes the arguments it did write into it.
    Adt,
}

/// Fold every default a parameter list writes into the row it was declared on:
/// `trait Add<Rhs = Self>` gives `Rhs`'s row `Ty::Param(0)`, the `Self` the trait
/// is implemented for. `params` is the finished list — a trait's holds `Self`
/// first — so the written parameters are its tail, in declaration order.
fn param_defaults(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    generics: &busty_syntax::GenericsTree,
    params: &mut [GenericParam],
    site: DefaultSite,
    diags: &mut Diags,
) {
    let offset = params.len().saturating_sub(generics.params.len());
    for (index, written) in generics.params.iter().enumerate() {
        let Some(src) = &written.default else { continue };
        let slot = offset + index;
        if slot >= params.len() {
            continue;
        }
        if site == DefaultSite::Alias {
            // A use that omits the position writes no parameter scope, so a
            // default naming one (`type Pair<T, U = T>`) would need the earlier
            // argument substituted into it — a shape this build refuses by name
            // rather than filling with a type it cannot spell at the use site.
            if ty_src_names_param(src, params) {
                refusal(
                    diags,
                    written.span,
                    &format!("a default on the type parameter `{}` that names another parameter of the same item", written.name),
                );
                continue;
            }
            // `type R<T, E = Wrap<T>>` where `Wrap` is itself an alias with a
            // default: expanding one alias inside another's default nests a
            // substitution this build does not compose, so it is refused here.
            if default_applies_generic_alias(store, res, module, src) {
                refusal(
                    diags,
                    written.span,
                    &format!("a default on the type parameter `{}` that applies a generic type alias", written.name),
                );
                continue;
            }
        }
        let self_ty = params.first().filter(|param| param.name == "Self").map(|_| Ty::Param(0));
        let resolved = {
            let scope = Scope::plain(&params[..], self_ty);
            ty_of(
                store,
                res,
                module,
                src,
                &scope,
                "the default type of a generic parameter",
                written.span,
                diags,
            )
        };
        if let Some(ty) = resolved {
            params[slot].default = Some(ty);
        }
    }
}

/// Whether a written type mentions a parameter in `params`: the question a
/// type-alias default has to answer, because it is substituted at a use site
/// where those parameters are not in scope.
fn ty_src_names_param(src: &busty_syntax::TySrc, params: &[GenericParam]) -> bool {
    fn walk(src: &busty_syntax::TySrc, params: &[GenericParam]) -> bool {
        use busty_syntax::TySrc as S;
        let named = |name: &str| params.iter().any(|param| param.name == name);
        match src {
            S::Named(name) => named(name),
            S::App { name, args } => named(name) || args.iter().any(|arg| walk(arg, params)),
            S::Ref { of, .. } | S::Slice { of, .. } | S::Ptr { of, .. } => walk(of, params),
            S::Array { elem, .. } => walk(elem, params),
            S::Fn { params: args, ret, .. } => args.iter().any(|arg| walk(arg, params)) || walk(ret, params),
            S::Tuple(items) => items.iter().any(|item| walk(item, params)),
            S::Qualified { self_ty, .. } => walk(self_ty, params),
            _ => false,
        }
    }
    walk(src, params)
}

/// Whether a written default is an application of a type alias that declares
/// parameters of its own. A plain alias, a struct, an enum or a built-in is not.
fn default_applies_generic_alias(
    store: &Store,
    res: &Resolution,
    module: ModuleId,
    src: &busty_syntax::TySrc,
) -> bool {
    use busty_syntax::TySrc as S;
    let head: Vec<String> = match src {
        S::Named(name) => vec![name.clone()],
        S::Path(segments) => segments.clone(),
        S::App { name, .. } => name.split("::").map(str::to_owned).collect(),
        _ => return false,
    };
    let def = if head.len() == 1 {
        res.lookup_type(store, module, &head[0])
    } else {
        res.item_path(store, module, &head, false, Namespace::Type, Span::DUMMY).ok()
    };
    match def {
        Some(def) => {
            store.defs.get(def as usize).map(|row| row.kind) == Some(def_kind::ALIAS)
                && !res.params(def).is_empty()
        }
        None => false,
    }
}

/// The argument list a use of `def` supplies when it wrote `written`: the
/// positions it did not write take the trait's declared defaults, read in the
/// trait's own parameter scope with `subject` standing for `Self`
/// (`trait Add<Rhs = Self>` makes a bare `Add` mean `Add<Self>`). `None` when the
/// use wrote more arguments than the trait takes, or when a missing position
/// declares no default — rustc's E0107 in both directions.
fn fill_trait_args(res: &mut Resolution, store: &mut Store, def: DefId, written: Vec<Ty>, subject: Ty) -> Option<Vec<Ty>> {
    let params = res.params(def).to_vec();
    let expected = params.len().saturating_sub(1);
    if written.len() > expected {
        return None;
    }
    let mut filled = written;
    while filled.len() < expected {
        let default = params.get(filled.len() + 1).and_then(|param| param.default)?;
        let mut subst = Vec::with_capacity(filled.len() + 1);
        subst.push(subject);
        subst.extend(filled.iter().copied());
        filled.push(res.subst_shape(store, default, &subst));
    }
    Some(filled)
}

fn generic_params(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    generics: &busty_syntax::GenericsTree,
    self_ty: Option<Ty>,
    // The trait whose declaration or `impl` block this list belongs to, when it
    // has one: a call-trait bound resolves its signature in the item's scope, and
    // `F: FnMut(B, Self::Item) -> B` is a projection over that trait's `Self`.
    self_trait: Option<DefId>,
    // The parameters of the item this list is nested in, in their final order —
    // a method's are its trait's or its `impl` block's. A method-generic's bound
    // may name one (`fn extend<T: IntoIterator<Item = A>>` under `trait
    // Extend<A>`), and it resolves to the position that parameter holds in the
    // *call's* list, which is this prefix followed by the written ones. Empty for
    // a top-level item.
    outer: &[GenericParam],
    // Whether the finished list begins with `Self`: a trait's does, and every
    // parameter's position — and so every `Ty::Param` a bound resolves to — is
    // the one it holds there, not the one it holds in the written list alone.
    self_first: bool,
    diags: &mut Diags,
) -> Option<Vec<GenericParam>> {
    if let Some(text) = &generics.unsupported {
        let span = generics.params.first().map(|param| param.span).unwrap_or(Span::DUMMY);
        refusal(diags, span, text);
        return None;
    }
    // Every parameter is in scope in every bound, the way rustc has it: `fn
    // run<F: FnOnce() -> T, T>` names `T` before `T` is written, and resolving the
    // bounds in the order they appear refused it with `cannot find type T`.
    let mut all: Vec<GenericParam> = Vec::with_capacity(outer.len() + generics.params.len() + 1);
    all.extend_from_slice(outer);
    if self_first {
        all.push(GenericParam {
            name: "Self".to_owned(),
            bounds: Vec::new(),
            markers: Vec::new(),
            call: None,
            assoc: Vec::new(),
            applied: Vec::new(),
            higher_ranked: Vec::new(),
            subject: Vec::new(),
            is_const: false,
            const_ty: None,
            default: None,
            span: Span::DUMMY,
        });
    }
    all.extend(generics.params.iter().map(|param| GenericParam {
        name: param.name.clone(),
        bounds: Vec::new(),
        markers: Vec::new(),
        call: None,
        assoc: Vec::new(),
        applied: Vec::new(),
        higher_ranked: Vec::new(),
        subject: Vec::new(),
        is_const: param.is_const,
        const_ty: None,
        default: None,
        span: param.span,
    }));
    // `Self` holds position 0 of a trait's list, so the n-th written parameter
    // holds position n+1 there: a bound written on it names that position, and the
    // registered row has to agree or the argument shifts onto `Self`. A nested
    // item's list starts after the enclosing parameters for the same reason.
    let offset = (outer.len() + usize::from(self_first)) as u32;
    let mut params: Vec<GenericParam> = Vec::with_capacity(generics.params.len());
    for (index, param) in generics.params.iter().enumerate() {
        let mut bounds = Vec::new();
        let mut markers = Vec::new();
        let mut call = None;
        let mut assoc = Vec::new();
        let mut applied = Vec::new();
        let mut higher_ranked = Vec::new();
        for bound in &param.bounds {
            apply_bound(
                store,
                res,
                module,
                &all,
                self_ty,
                self_trait,
                Some(Ty::Param(index as u32 + offset)),
                param.span,
                bound,
                &mut bounds,
                &mut markers,
                &mut call,
                &mut assoc,
                &mut applied,
                &mut higher_ranked,
                diags,
            )?;
        }
        params.push(GenericParam {
            name: param.name.clone(),
            bounds,
            markers,
            call,
            assoc,
            applied,
            higher_ranked,
            subject: Vec::new(),
            default: None,
            is_const: param.is_const,
            const_ty: param.const_ty.as_ref().and_then(|written| match written {
                busty_syntax::TySrc::Int(int) => Some(Ty::Int(*int)),
                busty_syntax::TySrc::Bool => Some(Ty::Bool),
                busty_syntax::TySrc::Char => Some(Ty::Char),
                _ => None,
            }),
            span: param.span,
        });
    }
    Some(params)
}

/// A higher-ranked bound with its binder dropped: `for<'de> Deserialize<'de>` is
/// `Deserialize` once the lifetimes are erased. The shape is chosen exactly as the
/// parser chooses between the same three, so the arms that read a plain bound read
/// this one without knowing the binder was there.
fn strip_binder(bound: &BoundTree) -> Option<BoundTree> {
    let BoundTree::HigherRanked { name, args, bindings } = bound else { return None };
    Some(if !args.is_empty() {
        BoundTree::Applied { name: name.clone(), args: args.clone(), bindings: bindings.clone() }
    } else if !bindings.is_empty() {
        BoundTree::Assoc { name: name.clone(), bindings: bindings.clone() }
    } else {
        BoundTree::Trait(name.clone())
    })
}

/// Fold one written bound into the parameter it constrains. A parameter list and a
/// `where` clause write the same bound set — `fn f<T: Clone>` and
/// `fn f<T>() where T: Clone` are the same function — so both come through here.
/// The trait a bound names: the ordinary path lookup first, then the traits this
/// build materialises on first use. `core::ops::Add` has no row in the floor — an
/// operator trait is synthesised at its first use — and until now the only use that
/// materialised it was an impl head, so `impl<T: core::ops::Add> Add for W<T>`
/// refused its own bound with `E0405` while the identical path resolved in the `for`
/// that follows it. rustc lets a generic wrapper promise `T: Add<Output = T>` (every
/// arithmetic wrapper in the ecosystem does), so both positions have to reach the
/// same row.
fn bound_trait(store: &mut Store, res: &mut Resolution, module: ModuleId, name: &str) -> Option<DefId> {
    match res.trait_path(store, module, name) {
        Some(def) => Some(def),
        None => match prelude_trait(store, res, name) {
            Some(def) => Some(def),
            // `T: ops::Add<Output = T>` under `use core::ops;`: the qualifier is
            // the module alias, not the shipped path, so the name is the trait
            // `core::ops::Add` after the module the alias resolves to is read.
            None => {
                let segments: Vec<String> = name.split("::").map(str::to_owned).collect();
                aliased_ops_trait(store, res, module, &segments)
            }
        },
    }
}

fn apply_bound(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    all: &[GenericParam],
    self_ty: Option<Ty>,
    self_trait: Option<DefId>,
    // The type the bound constrains (`Ty::Param` of the parameter it was written
    // on), which is what a bare bound's parameter defaults stand `Self` for.
    // `None` where a written bound is not about one type (`-> impl Trait`).
    subject: Option<Ty>,
    span: Span,
    bound: &BoundTree,
    bounds: &mut Vec<DefId>,
    markers: &mut Vec<String>,
    call: &mut Option<CallBound>,
    assoc: &mut Vec<AssocBound>,
    applied: &mut Vec<(DefId, Vec<Ty>)>,
    higher_ranked: &mut Vec<DefId>,
    diags: &mut Diags,
) -> Option<()> {
    match bound {
        // `T: for<'de> Deserialize<'de>`: the binder is erased with every other
        // lifetime, so the bound is the trait at the arguments that are left. It is
        // read by the arms below — one obligation, the same one a plain
        // `T: Deserialize` writes — and the trait is recorded beside it, because
        // the binder promises something the plain bound does not: that the impl
        // answering it holds for *every* lifetime. A call asks that at the
        // instantiation, where the impl is known.
        BoundTree::HigherRanked { .. } => {
            let Some(plain) = strip_binder(bound) else { return None };
            let before = bounds.len();
            apply_bound(
                store, res, module, all, self_ty, self_trait, subject, span, &plain, bounds, markers, call, assoc, applied, higher_ranked, diags,
            )?;
            if let Some(def) = bounds.get(before) {
                higher_ranked.push(*def);
            }
        }
        BoundTree::Trait(name) => match bound_trait(store, res, module, name) {
            Some(def) => {
                // A bare path to a trait whose declaration needs arguments is
                // rustc's E0107 here as in every other position: `T: Foo` under
                // `trait Foo<A>` asks for `Foo<A>`, not for the trait itself. The
                // parameter is still registered without this bound, so the mistake
                // is one complaint rather than a second about a type the source
                // did declare.
                if trait_arity(res, def, 0, span, diags).is_some() {
                    push_resolved_bound(res, def, bounds, markers);
                    // `T: Add` where the trait writes `trait Add<Rhs = Self>` is
                    // `T: Add<T>`: a bare name takes the parameter defaults, with the
                    // bounded type standing for `Self`. A trait whose parameters have
                    // no default is left bare, as before.
                    if trait_param_count(res, def) > 0 {
                        if let Some(args) = subject.and_then(|subject| fill_trait_args(res, store, def, Vec::new(), subject)) {
                            if !args.is_empty() {
                                applied.push((def, args));
                            }
                        }
                    }
                }
            }
            // A marker bound the build can decide is also an obligation: `Copy`
            // owns a builtin trait row and a rule this crate answers (a scalar, or
            // an implementation some `derive` wrote), so `fn g<T: Copy>` refuses a
            // `String` the way rustc does instead of compiling it. `Send`, `Sync`
            // and `Unpin` are auto traits whose rules this build does not have, and
            // a bound on them stays a name coherence sees and no call is judged by.
            None if marker_bound(name) => {
                markers.push(marker_name(name).to_owned());
                if enforced_marker(marker_name(name)) {
                    let bare = marker_name(name).to_owned();
                    bounds.push(ensure_builtin_trait(store, res, &bare));
                }
            }
            // A prelude trait no `impl` or import has materialised yet gets
            // its row here, at the bound that names it — bounds are resolved
            // before impls are, and a bare `T: Clone` is rustc's prelude name,
            // not a missing trait.
            None if materialisable_builtin_bound(name) => {
                let bare = name.rsplit("::").next().unwrap_or(name.as_str());
                bounds.push(ensure_builtin_trait(store, res, bare));
            }
            None => {
                // The parameter is still registered, with the bounds that
                // resolved: losing it would turn one mistake into a second
                // complaint about a type the source did declare, and the
                // error above is the one that names the cause.
                diags.error(Code::TRAIT_NOT_FOUND, span, format!("cannot find trait `{name}` in this scope"));
            }
        },
        // `F: Fn(i64) -> i64`: the trait name is one of the three call
        // traits and the signature is resolved in a scope holding every
        // parameter of the item, so a bound may name one written after it.
        BoundTree::Call { name, params: inputs, ret } => {
            let kind = match name.as_str() {
                "Fn" => CallKind::Fn,
                "FnMut" => CallKind::FnMut,
                _ => CallKind::FnOnce,
            };
            let scope = Scope { params: all, self_ty, self_trait, bindings: &[], owner: None, blocks: Vec::new() };
            let mut sig = FnSig { unsafety: false, params: Vec::with_capacity(inputs.len()), ret: Ty::Unit };
            let mut resolved = true;
            for input in inputs {
                match ty_of(store, res, module, input, &scope, "a call-trait bound", span, diags) {
                    Some(ty) => sig.params.push(ty),
                    None => resolved = false,
                }
            }
            match ty_of(store, res, module, ret, &scope, "a call-trait bound", span, diags) {
                Some(ty) => sig.ret = ty,
                None => resolved = false,
            }
            if resolved {
                *call = Some(CallBound { kind, sig });
            }
        }
        // `I: IntoIterator<Item = Comparator>`: the trait bound is the ordinary one,
        // and each written argument is a fact about the instantiation's associated
        // type, resolved here in the scope that holds every parameter of the item.
        BoundTree::Assoc { name, bindings } => match bound_trait(store, res, module, name) {
            // As in the bare-trait arm: a prelude trait named with a binding
            // (`T: Iterator<Item = u8>` shape) materialises its row first.
            None if materialisable_builtin_bound(name) => {
                let bare = name.rsplit("::").next().unwrap_or(name.as_str());
                ensure_builtin_trait(store, res, bare);
                return apply_bound(store, res, module, all, self_ty, self_trait, subject, span, bound, bounds, markers, call, assoc, applied, higher_ranked, diags);
            }
            Some(def) => {
                // `T: Foo<Item = u8>` under `trait Foo<A>` binds an associated type
                // of an instantiation the bound never picked: rustc's E0107, from
                // the same arity rule the bare and applied arms read.
                if trait_arity(res, def, 0, span, diags).is_some() {
                    push_resolved_bound(res, def, bounds, markers);
                    // `T: Add<Output = Self>` names no positional argument, so the
                    // trait's default supplies one: the bound is `Add<Self, Output = Self>`.
                    if trait_param_count(res, def) > 0 {
                        if let Some(args) = subject.and_then(|subject| fill_trait_args(res, store, def, Vec::new(), subject)) {
                            if !args.is_empty() {
                                applied.push((def, args));
                            }
                        }
                    }
                    let scope = Scope::plain(all, self_ty);
                    for (assoc_name, src) in bindings {
                        // As in the applied arm: a bare `str` binding names the
                        // `&str` view type.
                        let Some(ty) = (if matches!(src, TySrc::Str) {
                            Some(Ty::Str)
                        } else {
                            ty_of(store, res, module, src, &scope, "an associated-type binding in a bound", span, diags)
                        }) else {
                            return None;
                        };
                        assoc.push(AssocBound { trait_def: def, name: assoc_name.clone(), ty });
                    }
                }
            }
            None => {
                diags.error(Code::TRAIT_NOT_FOUND, span, format!("cannot find trait `{name}` in this scope"));
            }
        },
        // `C: Carrier<K>`: a bound on a trait that takes type arguments. The
        // arguments are half of what the bound asks — `Carrier<u8>` and
        // `Carrier<i64>` are different promises — so they are resolved here in the
        // scope of the whole parameter list and carried beside the trait.
        BoundTree::Applied { name, args, bindings } => match bound_trait(store, res, module, name) {
            // A prelude trait applied to its argument (`T: Into<U>`,
            // `T: AsRef<str>`) is read exactly as a declared trait's applied
            // bound is: the materialised row carries the parameters, the
            // arguments are resolved below, and `bounds_hold` asks the
            // question with them.
            None if materialisable_builtin_bound(name) => {
                let bare = name.rsplit("::").next().unwrap_or(name.as_str());
                ensure_builtin_trait(store, res, bare);
                return apply_bound(store, res, module, all, self_ty, self_trait, subject, span, bound, bounds, markers, call, assoc, applied, higher_ranked, diags);
            }
            Some(def) => {
                // `T: Foo<u8>` under `trait Foo<A, B>` wrote one argument where two
                // are required: rustc's E0107. Registration continues without this
                // bound, so the parameter the bound was written on keeps its row and
                // the mistake is reported once.
                if trait_arity(res, def, args.len(), span, diags).is_none() {
                    return Some(());
                }
                let expected = trait_param_count(res, def);
                let scope = Scope::plain(all, self_ty);
                let mut concrete = Vec::with_capacity(args.len().max(expected));
                let mut read = true;
                for arg in args {
                    // A bare `str` as a bound argument (`T: AsRef<str>`) is the
                    // `&str` view this build spells `Ty::Str`: unsized as a
                    // value, nameable as an argument, exactly as rustc allows
                    // the type argument.
                    if matches!(arg, TySrc::Str) {
                        concrete.push(Ty::Str);
                        continue;
                    }
                    let what = format!("a type argument of the bound `{name}`");
                    match ty_of(store, res, module, arg, &scope, &what, span, diags) {
                        Some(ty) => concrete.push(ty),
                        None => read = false,
                    }
                }
                // `I: Add<I, Output = I>`: the positional list may also bind the
                // trait's associated types, and both halves are what the bound
                // promises — the arguments pick the instantiation and the bindings
                // say what its associated types are.
                for (assoc_name, src) in bindings {
                    let resolved = if matches!(src, TySrc::Str) {
                        Some(Ty::Str)
                    } else {
                        ty_of(store, res, module, src, &scope, "an associated-type binding in a bound", span, diags)
                    };
                    match resolved {
                        Some(ty) => assoc.push(AssocBound { trait_def: def, name: assoc_name.clone(), ty }),
                        None => read = false,
                    }
                }
                let concrete = if read && concrete.len() < expected {
                    // The positions the use did not write take the trait's
                    // defaults (`Add<i64>` under `trait Add<Rhs = Self, Out = …>`).
                    // A default the declaration wrote but this build cannot read
                    // into a type is refused by name rather than filled.
                    match subject.and_then(|subject| fill_trait_args(res, store, def, concrete, subject)) {
                        Some(filled) => filled,
                        None => {
                            diags.error(
                                Code::GENERIC_ARGS,
                                span,
                                format!(
                                    "the default for a parameter of the trait `{name}` names no type this build can fill"
                                ),
                            );
                            return None;
                        }
                    }
                } else {
                    concrete
                };
                if !read {
                    return None;
                }
                bounds.push(def);
                applied.push((def, concrete));
            }
            None if marker_bound(name) => {
                diags.error(
                    Code::GENERIC_ARGS,
                    span,
                    format!("trait `{}` takes no generic arguments", marker_name(name)),
                );
                return None;
            }
            None => {
                diags.error(Code::TRAIT_NOT_FOUND, span, format!("cannot find trait `{name}` in this scope"));
            }
        },
        // `T: 'static` and `T: 'a` are promises about what an instantiation
        // may borrow, and this build tracks no lifetimes to check them against: the
        // bound is erased, like the parameter or the reference that carried it. On
        // an associated type `'static` is still walked (`is_static_ty`), because
        // there the promise is about a concrete binding rather than a parameter.
        BoundTree::Static | BoundTree::Lifetime(_) => {}
        // `T: ?Sized`: a parameter is `Sized` unless this is written, and the one
        // unsized type this build names is `str` — so the relaxation is recorded
        // and the call that binds `T = str` reads it.
        BoundTree::Maybe(name) => markers.push(format!("?{name}")),
        BoundTree::Unsupported(text) => {
            refusal(diags, span, text);
            return None;
        }
    }
    Some(())
}

/// Fold a `where` clause into the parameter set it constrains: `where T: Clone,
/// U: Iterator` and `<T: Clone, U: Iterator>` are one bound set in rustc, so they
/// are one here too. A subject that is not a parameter — `Self::Item`, `&'a T`,
/// `u8` — is a type of its own and is judged as one: settled here when it names
/// no parameter, carried on the parameter it is built from when it does.
fn where_bounds(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    generics: &busty_syntax::GenericsTree,
    params: &mut [GenericParam],
    self_ty: Option<Ty>,
    // The trait an `impl` block implements and the bindings it writes: `where
    // Self::Item: Clone` on one of its methods reads both, the way the method's
    // signature does.
    self_trait: Option<DefId>,
    bindings: &[(String, Ty)],
    diags: &mut Diags,
) -> Option<()> {
    use busty_syntax::{WherePredTree, WhereTarget};
    for predicate in &generics.where_preds {
        let WherePredTree { target, bounds, span, .. } = predicate;
        let index = match target {
            // A bare name the clause constrains: one of the item's parameters is
            // the shape this build folds. A name that is not one is a type written
            // outright (`where u8: Show`), and is read as the type it names below.
            WhereTarget::Param(name) => params.iter().position(|param| &param.name == name),
            // `where Self: Sized` is a predicate about the implementing type, and
            // an impl's bound on its own `Self` is not a parameter of this build.
            WhereTarget::SelfType => {
                refusal(diags, *span, "a `where` clause on `Self` (`where Self: …`)");
                return None;
            }
            WhereTarget::Other(_) => None,
        };
        let Some(index) = index else {
            where_subject_bound(store, res, module, predicate, params, self_ty, self_trait, bindings, diags)?;
            continue;
        };
        let all: Vec<GenericParam> = params.to_vec();
        let mut bound_ids = std::mem::take(&mut params[index].bounds);
        let mut markers = std::mem::take(&mut params[index].markers);
        let mut call = params[index].call.take();
        let mut assoc = std::mem::take(&mut params[index].assoc);
        let mut applied = std::mem::take(&mut params[index].applied);
        let mut higher_ranked = std::mem::take(&mut params[index].higher_ranked);
        for bound in bounds {
            apply_bound(
                store,
                res,
                module,
                &all,
                self_ty,
                self_trait,
                Some(Ty::Param(index as u32)),
                *span,
                bound,
                &mut bound_ids,
                &mut markers,
                &mut call,
                &mut assoc,
                &mut applied,
                &mut higher_ranked,
                diags,
            )?;
        }
        params[index].bounds = bound_ids;
        params[index].markers = markers;
        params[index].call = call;
        params[index].assoc = assoc;
        params[index].applied = applied;
        params[index].higher_ranked = higher_ranked;
    }
    Some(())
}

/// One `where` predicate whose subject is a type rather than a parameter:
/// `where Self::Item: Clone`, `where &'a T: IntoIterator`, `where u8: Show`.
///
/// rustc decides these where the type is known, and the two halves of that are
/// two different questions. A subject that names no parameter is as settled here
/// as it is at the end of the crate — `u8: Show` either holds or the declaration
/// is ill-formed — so it is carried to the end of registration, where the impls
/// it asks about exist, and refused there with the E0277 rustc reports at the
/// clause. A subject built from a parameter (`&'a T`, `I::Item`) is a promise
/// about each instantiation, so it is carried on that parameter and judged where
/// the parameter's own bounds are judged: at the call.
fn where_subject_bound(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    predicate: &busty_syntax::WherePredTree,
    params: &mut [GenericParam],
    self_ty: Option<Ty>,
    self_trait: Option<DefId>,
    bindings: &[(String, Ty)],
    diags: &mut Diags,
) -> Option<()> {
    let span = predicate.span;
    let text = match &predicate.target {
        busty_syntax::WhereTarget::Param(name) => name.clone(),
        busty_syntax::WhereTarget::Other(text) => text.clone(),
        busty_syntax::WhereTarget::SelfType => return None,
    };
    let Some(subject_src) = &predicate.subject else {
        // The one subject shape carried without a type: a reference whose lifetime
        // was elided, which rustc answers with E0637 at the same span.
        refusal(
            diags,
            span,
            &format!("a `where` clause on `{text}`, whose reference has no lifetime (write `where &'a T: …`)"),
        );
        return None;
    };
    // A subject this build cannot read as a type at all is refused by name, with
    // the spelling the source wrote: nothing here can judge a bound on a type no
    // phase reads.
    let mark = diags.checkpoint();
    let subject = {
        let scope = Scope { params, self_ty, self_trait, bindings, owner: None, blocks: Vec::new() };
        ty_of(store, res, module, subject_src, &scope, "a `where` clause's subject", span, diags)
    };
    let Some(subject) = subject else {
        diags.rewind(mark);
        refusal(diags, span, &format!("a `where` clause on a type that is not a parameter of the item (`{text}`)"));
        return None;
    };
    // A projection over a self type the crate settles is the binding its `impl`
    // wrote: `<W as Items>::Item` is that impl's `type Item = u8`. The `impl` that
    // answers it is registered after the clause is folded, so the projection is
    // carried and settled with the predicate at the end of registration.
    // The traits the clause asks of it, read by the machinery a parameter's
    // bounds go through, so `Copy` and a trait written at arguments mean here
    // what they mean there.
    let all: Vec<GenericParam> = params.to_vec();
    let mut bound_ids = Vec::new();
    // `Send`, `Sync`, `Sized` and `Unpin` land here and nowhere else: no call is
    // judged by them on a parameter either, and `Copy` — the one marker this build
    // does enforce — also lands in `bound_ids`, which is what is read.
    let mut markers = Vec::new();
    let mut call = None;
    let mut assoc = Vec::new();
    let mut applied = Vec::new();
    let mut higher_ranked = Vec::new();
    for bound in &predicate.bounds {
        apply_bound(
            store,
            res,
            module,
            &all,
            self_ty,
            self_trait,
            Some(subject),
            span,
            bound,
            &mut bound_ids,
            &mut markers,
            &mut call,
            &mut assoc,
            &mut applied,
            &mut higher_ranked,
            diags,
        )?;
    }
    // A call signature on a subject that is not a parameter asks something this
    // build has no row to judge per instantiation: `where &'a T: Fn(i64)` is
    // refused by name rather than accepted and never checked. So is a lifetime
    // binder: the record `for<'de> Deserialize<'de>` leaves is asked at a call
    // against the parameter it was written on, and a subject that is not one has no
    // slot. An associated binding is different — it is a promise about a type the
    // impls bind, which `broken_assoc_bounds` already judges for a parameter's own
    // clauses, so it is carried on the subject and read by that same arm.
    if call.is_some() || !higher_ranked.is_empty() {
        refusal(diags, span, &format!("a `where` clause on `{text}` whose bound asks a call signature or a lifetime binder"));
        return None;
    }
    let mut roots = Vec::new();
    subject_roots(store, res, subject, &mut roots);
    match roots.as_slice() {
        // Nothing of the item's to substitute: the predicate is either true or the
        // declaration is wrong, and rustc says which at the clause — once the
        // crate's impls are registered, which is why it is carried to the end of
        // registration rather than judged here.
        [] => {
            res.closed_subjects.push(SubjectBound { ty: subject, bounds: bound_ids, applied, assoc, span });
            Some(())
        }
        // One parameter to carry it: the predicate is judged again under each
        // instantiation's arguments.
        [index] => {
            let index = *index as usize;
            params.get_mut(index)?.subject.push(SubjectBound { ty: subject, bounds: bound_ids, applied, assoc, span });
            Some(())
        }
        // `where Result<T, E>: Show`: a subject over two parameters has no one
        // parameter to carry it, and dropping the promise would accept a call
        // rustc refuses.
        _ => {
            refusal(diags, span, &format!("a `where` clause on `{text}`, whose subject names more than one parameter"));
            None
        }
    }
}

/// The positions of the parameters a subject is built from, in order and without
/// repeats: `&'a T` names 0, `I::Item` names whichever position `I` holds, and
/// `Self::Item` in an `impl` names none at all because `Self` is settled there.
fn subject_roots(store: &Store, res: &Resolution, ty: Ty, out: &mut Vec<u32>) {
    let mut push = |index: u32, out: &mut Vec<u32>| {
        if !out.contains(&index) {
            out.push(index);
        }
    };
    match ty {
        Ty::Param(index) => push(index, out),
        Ty::ParamRef { index, .. } => push(index, out),
        Ty::GenVar(_) | Ty::GenRef { .. } | Ty::IntVar(_) | Ty::FloatVar(_) | Ty::ConstParam(_) => {}
        Ty::App(app) => {
            if let Some((_, args)) = res.apps.get(app as usize) {
                for arg in args {
                    subject_roots(store, res, *arg, out);
                }
            }
        }
        Ty::AppRef { app, .. } => {
            if let Some((_, args)) = res.apps.get(app as usize) {
                for arg in args {
                    subject_roots(store, res, *arg, out);
                }
            }
        }
        Ty::Adt(def) => {
            if let Some(row) = res.instance(def) {
                for arg in &row.args {
                    subject_roots(store, res, *arg, out);
                }
            }
        }
        Ty::Ref { def, .. } => subject_roots(store, res, Ty::Adt(def), out),
        // `&Self::Buffer`, `&mut T::Item`: the projection's self type is what the
        // reference is built from, and the projection itself is settled by the
        // instantiation that names it.
        Ty::Assoc(id) => {
            if let Some(row) = res.projection_row(id) {
                subject_roots(store, res, row.self_ty, out);
            }
        }
        Ty::AssocRef { assoc, .. } => {
            if let Some(row) = res.projection_row(assoc) {
                subject_roots(store, res, row.self_ty, out);
            }
        }
        Ty::RefTo { pointee, .. } | Ty::Ptr(pointee) | Ty::Box(pointee) => {
            if let Some(row) = store.pointee_of(pointee) {
                subject_roots(store, res, row, out);
            }
        }
        Ty::OptRef { elem, .. } => subject_roots(store, res, elem.ty(store), out),
        Ty::Tuple(id) => {
            if let Some(elements) = store.tuple_of(id) {
                for element in elements {
                    subject_roots(store, res, *element, out);
                }
            }
        }
        Ty::Array { elem, .. } | Ty::Vec { elem } | Ty::Option { elem } => subject_roots(store, res, elem.ty(store), out),
        Ty::ArrayParam { elem, param } => {
            push(param, out);
            subject_roots(store, res, elem.ty(store), out);
        }
        Ty::Slice { elem, .. } => subject_roots(store, res, elem.ty(store), out),
        _ => {}
    }
}

/// Whether a subject is worth judging as it stands. A reference to a scalar or
/// to `str` is — a bound on it is answered by what it points at — and so is
/// everything `is_closed` settles; a variable, a parameter or an unsettled
/// projection is not, and a predicate about one is left unjudged rather than
/// refused on a guess.
fn subject_settled(res: &Resolution, ty: Ty) -> bool {
    matches!(ty, Ty::PrimRef { .. } | Ty::Str) || res.is_closed(ty)
}

/// A struct's or an enum's parameter list, with its `where` clause folded in.
/// The folded bound lives in the parameter row, which is what every later
/// question about the type reads: a field's type, a body's instantiation, and
/// the check an instantiation runs against these bounds, so `struct S<T> where
/// T: Show` is judged exactly as `struct S<T: Show>` is. A clause this build
/// cannot fold has already been refused by name; the parameters stay registered
/// so the fields below name one mistake rather than a second one about them.
fn adt_params(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    generics: &busty_syntax::GenericsTree,
    diags: &mut Diags,
) -> Option<Vec<GenericParam>> {
    let mut params = generic_params(store, res, module, generics, None, None, &[], false, diags)?;
    where_bounds(store, res, module, generics, &mut params, None, None, &[], diags);
    // `struct Set<T, S = Mark>`: the default is a type the declaration names, read
    // in the parameter scope the list just built. A default that names an *earlier*
    // parameter of the same item is filled at the use site with the argument that
    // position was given, which is a substitution `subst_shape` already composes.
    param_defaults(store, res, module, generics, &mut params, DefaultSite::Adt, diags);
    Some(params)
}

/// Key one value name, refusing a second definition of it in the crate (E0428).
fn register_name(
    store: &Store,
    res: &mut Resolution,
    module: ModuleId,
    def: DefId,
    name: &str,
    vis: &Vis,
    span: Span,
    diags: &mut Diags,
) {
    if name.is_empty() {
        return;
    }
    // A name a block declares collides only with a name the same body declares:
    // two functions may each write `fn helper`, and rustc makes the second one
    // ordinary rather than a duplicate definition.
    let owner = res.nested.get(&def).copied();
    // Only a value of the same name collides: a module lives in the type
    // namespace, so `mod x {} fn x() {}` is legal Rust. An anonymous item
    // (`const _: () = …`) is the exception rustc makes: it binds no name a
    // path can spell, so any number of them coexist (`itoa` expands one per
    // integer type).
    let taken = match owner {
        Some(owner) => res.nested_taken(store, module, name, Namespace::Value, owner, res.block_scoped.get(&def).copied()),
        None => name != "_" && res.binding(store, module, name, Namespace::Value).is_some(),
    };
    if taken {
        diags.error(
            Code::DUPLICATE_DEFINITION,
            span,
            format!("the name `{name}` is defined multiple times in this crate"),
        );
        return;
    }
    if !visibility_is_plain(res, vis, module, span, diags) {
        return;
    }
    if let Some(row) = store.defs.get(def as usize) {
        res.modules.modules[module as usize].values.push(Name {
            name: row.name,
            def,
            vis: vis.clone(),
            imported: false,
            owner,
        });
    }
}

/// Key one type name. A struct's name is a type and a unit struct's name is also a
/// value, so the two namespaces are separate; a name that is both a type and a
/// function is legal Rust and stays legal here.
fn register_type_name(
    store: &Store,
    res: &mut Resolution,
    module: ModuleId,
    def: DefId,
    name: &str,
    vis: &Vis,
    span: Span,
    diags: &mut Diags,
) {
    if name.is_empty() {
        return;
    }
    let owner = res.nested.get(&def).copied();
    let taken = match owner {
        Some(owner) => res.nested_taken(store, module, name, Namespace::Type, owner, res.block_scoped.get(&def).copied()),
        None => res.binding(store, module, name, Namespace::Type).is_some(),
    };
    if taken {
        diags.error(
            Code::DUPLICATE_DEFINITION,
            span,
            format!("the name `{name}` is defined multiple times in this crate"),
        );
        return;
    }
    if !visibility_is_plain(res, vis, module, span, diags) {
        return;
    }
    if let Some(row) = store.defs.get(def as usize) {
        res.modules.modules[module as usize].types.push(Name {
            name: row.name,
            def,
            vis: vis.clone(),
            imported: false,
            owner,
        });
    }
}

/// A field's visibility, in the shape the store keeps: a field is readable from
/// another module only when it is written `pub`, and the three modifiers a `use`
/// understands each reach what they say.
fn field_vis(vis: &Vis) -> FieldVis {
    match vis {
        Vis::Public => FieldVis::Public,
        Vis::Crate => FieldVis::Crate,
        Vis::Super => FieldVis::Super,
        Vis::Private | Vis::SelfOnly | Vis::In(_) => FieldVis::Private,
    }
}

/// One `TySrc` as this compiler's type, or a coded refusal naming it. A `Named`
/// that no item declares is rustc's E0425, and a name that is a generic parameter
/// of the enclosing item is that parameter.
#[allow(clippy::too_many_arguments)]
/// Whether the first segment of a two-segment path puts the path in associated
/// type position: `Self`, or a type parameter of the item being resolved.
fn is_assoc_base(base: &str, scope: &Scope<'_>) -> bool {
    base == "Self" || scope.params.iter().any(|param| param.name == base)
}

/// The type a `Self::Buffer` or `T::Item` path names.
///
/// Inside an `impl` the block's own binding is the answer, so the signature reads
/// the type the block gave. Inside a trait declaration it is a projection over
/// `Self`, which no impl has answered yet. Under a bounded parameter it is a
/// projection over the parameter, and ant instantiation is what normalises it.
fn assoc_type_of(
    store: &mut Store,
    res: &mut Resolution,
    segments: &[String],
    scope: &Scope<'_>,
    what: &str,
    span: Span,
    diags: &mut Diags,
) -> Option<Ty> {
    let (base, name) = (&segments[0], &segments[1]);
    if base == "Self" {
        if let Some((_, ty)) = scope.bindings.iter().find(|(declared, _)| declared == name) {
            return Some(*ty);
        }
        let Some(self_ty) = scope.self_ty else {
            diags.error(Code::SELF_OUTSIDE_IMPL, span, format!("can't use `Self` outside of an impl or trait: {what}"));
            return None;
        };
        // In an `impl`, the binding may belong to another block of the same type:
        // `impl Encode for u8` binds nothing, and its `Self::Buffer` is the one
        // `impl Sealed for u8` gave. The impl that answers is the answer, and two
        // that answer differently are rustc's `E0223` — unless the block's own trait
        // (or a supertrait of it) declares the name, and then that is the one to
        // read: a type that also implements an unrelated trait declaring the same
        // name is not ambiguous, and rustc resolves through the block's trait here.
        if res.is_closed(self_ty) {
            let mut found = res.assoc_bindings(store, self_ty, None, name);
            match found.len() {
                1 => return found.pop(),
                0 => {
                    // The block that binds it is written below this one, or there
                    // is none. Refused by name rather than left as a projection no
                    // instantiation can settle: this build resolves an impl's
                    // associated types where the block is read.
                    refusal(
                        diags,
                        span,
                        &format!("an associated type `{name}` of `Self`, whose binding `impl` this build has not read yet: {what}"),
                    );
                    return None;
                }
                _ => {
                    // The block's own trait decides between them, and only when it
                    // declares one of them: `Self::Buffer` in `impl Enc for A` is the
                    // binding `Enc` or a supertrait of it wrote.
                    if let Some(trait_def) = scope.self_trait {
                        if let Some(declaring) = res.assoc_declaring(trait_def, name) {
                            return Some(res.projection(store, self_ty, declaring, name));
                        }
                    }
                    diags.error(
                        Code::ASSOC_TYPE_AMBIGUOUS,
                        span,
                        format!("ambiguous associated type `{name}` for `Self`: more than one trait binds it"),
                    );
                    return None;
                }
            }
        }
        let Some(trait_def) = scope.self_trait else {
            diags.error(
                Code::ASSOC_TYPE_NOT_FOUND,
                span,
                format!("associated type `{name}` not found for `Self`: {what}"),
            );
            return None;
        };
        let Some(declaring) = res.assoc_declaring(trait_def, name) else {
            diags.error(
                Code::ASSOC_TYPE_NOT_FOUND,
                span,
                format!("associated type `{name}` not found for the trait `{}`: {what}", res.trait_name(store, trait_def)),
            );
            return None;
        };
        return Some(res.projection(store, self_ty, declaring, name));
    }
    let Some(index) = scope.params.iter().position(|param| &param.name == base) else {
        diags.error(Code::TYPE_NOT_FOUND, span, format!("cannot find type `{base}` in this scope: {what}"));
        return None;
    };
    let mut declaring: Vec<DefId> = Vec::new();
    for bound in &scope.params[index].bounds {
        if let Some(def) = res.assoc_declaring(*bound, name) {
            if !declaring.contains(&def) {
                declaring.push(def);
            }
        }
    }
    match declaring.as_slice() {
        [] => {
            diags.error(
                Code::ASSOC_TYPE_NOT_FOUND,
                span,
                format!("associated type `{name}` not found for `{base}`: {what}"),
            );
            None
        }
        [trait_def] => Some(res.projection(store, Ty::Param(index as u32), *trait_def, name)),
        _ => {
            let mut names: Vec<String> = declaring.iter().map(|def| res.trait_name(store, *def)).collect();
            names.sort();
            diags.error(
                Code::ASSOC_TYPE_AMBIGUOUS,
                span,
                format!("ambiguous associated type `{name}` for `{base}`: declared by {}", names.join(", ")),
            );
            None
        }
    }
}

/// One written argument at the slot the template declared for it: a type where the
/// parameter is a type, and a value where it is a const parameter. The two slots
/// are not interchangeable — `Cell<T, 3>` reads `3` as a length and `Cell<3, T>`
/// as rustc's `E0747` — so a spelling in the wrong slot is refused by name here
/// rather than carried to a phase that would read it as the other kind.
#[allow(clippy::too_many_arguments)]
fn arg_of(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    arg: &TySrc,
    slot: &GenericParam,
    owner: &str,
    scope: &Scope<'_>,
    what: &str,
    span: Span,
    diags: &mut Diags,
) -> Option<Ty> {
    if slot.is_const {
        return match arg {
            TySrc::Const(value) => Some(Ty::Const(*value)),
            // A constant expression (`enc::<{ u128::MAX_STR_LEN - 16 }>`)
            // folds against the constants this crate declared, exactly as an
            // array length does; a miss waits for the pass that reads them.
            TySrc::ConstExpr(expr) => match array_len_value(store, res, module, &expr.expr_tree()) {
                LenFold::Value(value) => Some(Ty::Const(value)),
                LenFold::Waiting => None,
                LenFold::Refused(reason) => {
                    refusal(
                        diags,
                        span,
                        &format!(
                            "{} written where the const parameter `{}` of `{owner}` expects a value that is an integer this build folds ({reason}; {what})",
                            arg.describe(),
                            slot.name
                        ),
                    );
                    None
                }
            },
            // `Cell<T, N>` inside `impl<…, const N: usize>`: the value the
            // instantiation supplies reaches the argument position it stood in.
            // `Cell<T, N>` inside `impl<…, const N: usize>`: the value the
            // instantiation supplies reaches the argument position it stood in. A
            // bare name reaches here as a `Named` type, because which of the two
            // it is is a fact about the scope.
            TySrc::ConstParam(name) | TySrc::Named(name) => {
                match scope.params.iter().position(|param| &param.name == name) {
                    Some(index) if scope.params[index].is_const => Some(Ty::ConstParam(index as u32)),
                    _ => {
                        refusal(
                            diags,
                            span,
                            &format!(
                                "`{name}` is not a const parameter of this item, and the `{}` of `{owner}` is one: {what}",
                                slot.name
                            ),
                        );
                        None
                    }
                }
            }
            other => {
                refusal(
                    diags,
                    span,
                    &format!(
                        "`{}` written where the const parameter `{}` of `{owner}` expects a value: {what}",
                        other.describe(),
                        slot.name
                    ),
                );
                None
            }
        };
    }
    match arg {
        TySrc::Const(value) => {
            refusal(
                diags,
                span,
                &format!("the constant `{value}` written where the type parameter `{}` of `{owner}` expects a type: {what}", slot.name),
            );
            None
        }
        TySrc::ConstExpr(_) => {
            refusal(
                diags,
                span,
                &format!("{} written where the type parameter `{}` of `{owner}` expects a type: {what}", arg.describe(), slot.name),
            );
            None
        }
        TySrc::ConstParam(name) => {
            refusal(
                diags,
                span,
                &format!("the const parameter `{name}` written where the type parameter `{}` of `{owner}` expects a type: {what}", slot.name),
            );
            None
        }
        // `str` is a type without a size. A type parameter promises `Sized` unless
        // it relaxes the bound to `?Sized`, so `str` is a legal argument exactly at
        // a relaxed slot — `Cow<'a, str>`, `Wrapper<str>`, `Box<str>`'s pointee —
        // and rustc's `E0277` at every other. This is the one place the answer is
        // decided: `ty_of` refuses a bare `str` wherever a *value* would have to
        // sit, and a `?Sized` slot is the one place no sized value sits. `str`
        // reaches here only as an argument, so its own type — `Ty::StrPointee` —
        // is what the relaxed slot carries, and the field that borrows it
        // (`borrowed: &B`) reads back as the two-word `&str`.
        TySrc::Str => {
            if slot.markers.iter().any(|marker| marker == "?Sized") {
                Some(Ty::StrPointee)
            } else {
                diags.error(
                    Code::TRAIT_NOT_IMPLEMENTED,
                    span,
                    format!(
                        "the size for values of type `str` cannot be known at compilation time: `{}` is `Sized` unless it is written `?Sized`, and `str` is not",
                        slot.name
                    ),
                );
                None
            }
        }
        other => ty_of(store, res, module, other, scope, what, span, diags),
    }
}

/// The length an array type gave.
///
/// A `Value` is the number a literal or a folded constant produced. A `Param` is a
/// const parameter of the enclosing item: `[u64; N]` in a template is an array
/// whose length the instantiation supplies, so no number exists until then.
enum ArrayLength {
    Value(u64),
    Param(u32),
}

/// The length an array type wrote, as a number: a literal, an associated
/// constant the impl that provides it folded (`[u8; Self::N]`, `[u8; Prim::N]`,
/// `[u8; <T as Trait>::N]`), or a const parameter of the enclosing item.
///
/// `None` with no diagnostic is a constant whose impl this pass has not read yet —
/// a field written above the `impl` it reads from — so the field waits for the pass
/// after every impl is registered, and only then is a missing constant an error.
fn array_len(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    scope: &Scope<'_>,
    len: &busty_syntax::ArrayLen,
    what: &str,
    span: Span,
    diags: &mut Diags,
) -> Option<ArrayLength> {
    use busty_syntax::ArrayLen;
    let (self_src, trait_path, name) = match len {
        ArrayLen::Lit(value) => return Some(ArrayLength::Value(*value)),
        // `[u64; N]`: the length names a const parameter of this item, which is a
        // value its instantiation supplies. A name that is a *type* parameter is
        // not a length, and one that is neither is a constant this build has not
        // found, so each says which by name.
        ArrayLen::Param(name) => {
            return match scope.params.iter().position(|param| &param.name == name) {
                Some(index) if scope.params[index].is_const => Some(ArrayLength::Param(index as u32)),
                Some(_) => {
                    refusal(diags, span, &format!("an array length that is the type parameter `{name}` (`[T; {name}]` needs a const parameter"));
                    None
                }
                // Not a parameter of this item: a bare name here is a
                // module-level constant, folded the way a written expression over
                // the same name is.
                None => {
                    return match array_len_segments(store, res, module, std::slice::from_ref(name)) {
                        LenFold::Value(value) => Some(ArrayLength::Value(value)),
                        LenFold::Waiting => None,
                        LenFold::Refused(reason) => {
                            refusal(
                                diags,
                                span,
                                &format!("an array length that is not an integer this build folds (`{name}`; {reason})"),
                            );
                            None
                        }
                    };
                }
            };
        }
        // A constant expression folds against the constants this crate declared;
        // a value it cannot fold is refused here, with the reason, so the refusal
        // names the length rather than the expression's innermost node.
        ArrayLen::Expr(expr) => {
            return match array_len_value(store, res, module, expr) {
                LenFold::Value(value) => Some(ArrayLength::Value(value)),
                // No diagnostic: the field is retried once the constants are read.
                LenFold::Waiting => None,
                LenFold::Refused(reason) => {
                    refusal(
                        diags,
                        span,
                        &format!("an array length that is not an integer this build folds (`{}`; {reason})", len.describe()),
                    );
                    None
                }
            };
        }
        ArrayLen::Assoc { self_ty, trait_path, name } => {
            // `limits::MAX` with `limits` a module names a module-level constant,
            // not an associated one: the head is looked up as a module first,
            // because a type of that name would have to be a type this build
            // resolves, and a length that named one would be `Prim::N` or `Self::N`.
            if trait_path.is_none() {
                if let TySrc::Named(head) = self_ty.as_ref() {
                    if head != "Self" && res.lookup_module(store, module, head).is_some() {
                        let segments = vec![head.clone(), name.clone()];
                        return match array_len_segments(store, res, module, &segments) {
                            LenFold::Value(value) => Some(ArrayLength::Value(value)),
                            LenFold::Waiting => None,
                            LenFold::Refused(reason) => {
                                refusal(
                                    diags,
                                    span,
                                    &format!(
                                        "an array length that is not an integer this build folds (`{}`; {reason})",
                                        len.describe()
                                    ),
                                );
                                None
                            }
                        };
                    }
                }
            }
            (self_ty.as_ref(), trait_path.as_deref(), name)
        }
    };
    let self_ty = match self_src {
        TySrc::Named(head) if head == "Self" => match scope.self_ty {
            Some(ty) => ty,
            None => {
                diags.error(Code::SELF_OUTSIDE_IMPL, span, format!("can't use `Self` outside of an impl or trait: {what}"));
                return None;
            }
        },
        other => match ty_of(store, res, module, other, scope, what, span, diags) {
            Some(ty) => ty,
            None => return None,
        },
    };
    // An associated constant of a generic parameter is not a value registration
    // can name, and rustc refuses the shape too ("generic parameters may not be
    // used in const operations"): the length is refused by name rather than
    // guessed at.
    if let Ty::Param(index) = self_ty {
        let param = scope.params.get(index as usize).map(|param| param.name.clone()).unwrap_or_else(|| "a type parameter".to_owned());
        refusal(
            diags,
            span,
            &format!("an array length that reads the associated constant `{name}` of a generic parameter (`[_; {param}::{name}]`): a generic parameter may not be used in a const operation"),
        );
        return None;
    }
    // A primitive's own constant (`[T; <u8>::MAX]`, `[T; <u16>::BITS]`): no impl
    // declares it, and the value is the one the store's table gives the same
    // spelling in a body.
    if trait_path.is_none() {
        if let Some(value) =
            busty_store::primitive_const(under_alias(res, self_ty), name).and_then(busty_store::PrimConst::int_value)
        {
            return Some(ArrayLength::Value(value.max(0) as u64));
        }
    }
    let candidates = match trait_path {
        Some(path) => {
            let Some(trait_def) = res.trait_path(store, module, &path.join("::")) else {
                diags.error(Code::TRAIT_NOT_FOUND, span, format!("cannot find trait `{}` in this scope", path.join("::")));
                return None;
            };
            res.const_in_trait(store, self_ty, trait_def, name)
        }
        None => res.const_candidates(store, self_ty, name),
    };
    let mut owners: Vec<Option<DefId>> = candidates.iter().map(|constant| constant.trait_def).collect();
    owners.sort_unstable();
    owners.dedup();
    if candidates.is_empty() {
        // No impl provides it. Before every impl is read that means one may still
        // be coming; after, it is rustc's E0599.
        if res.consts_settled {
            diags.error(
                Code::NO_METHOD,
                span,
                format!(
                    "no associated function or constant named `{name}` found for type `{}` in the current scope",
                    res.ty_name(self_ty)
                ),
            );
        }
        return None;
    }
    if candidates.len() > 1 && owners.len() > 1 {
        diags.error(
            Code::MULTIPLE_APPLICABLE,
            span,
            format!("multiple applicable items in scope: `{}::{name}` is defined by more than one trait", res.ty_name(self_ty)),
        );
        return None;
    }
    if candidates.len() > 1 {
        diags.error(
            Code::AMBIGUOUS_SELF_TYPE,
            span,
            format!("type annotations needed: `{}::{name}` is defined by more than one impl", res.ty_name(self_ty)),
        );
        return None;
    }
    let constant = candidates[0];
    let value = match &constant.init {
        ConstInit::Scalar(value) => *value,
        // An aggregate has nothing to fold, and a length is a number known before
        // anything is built: a constant of another type is rustc's mismatch here.
        ConstInit::Inlined(_) => {
            // An integer constant whose initialiser does not fold to a scalar
            // is a fold this build does not do, not a type mismatch — the
            // declared type is the `usize` a length wants, and saying otherwise
            // (the old wording) reported `usize` against `usize`.
            if matches!(constant.ty, Ty::Int(_)) {
                diags.error(
                    Code::UNSUPPORTED,
                    span,
                    format!(
                        "an array length from `{}::{name}`, whose initialiser does not fold to a number in this build",
                        res.ty_name(self_ty)
                    ),
                );
            } else {
                diags.error(
                    Code::TYPE_MISMATCH,
                    span,
                    format!(
                        "mismatched types: an array length is a `usize`, and `{}::{name}` is `{}`",
                        res.ty_name(self_ty),
                        res.ty_name(constant.ty)
                    ),
                );
            }
            return None;
        }
    };
    match value {
        // A length is a `usize`; a constant of another type is rustc's mismatch.
        ConstVal::Int(value) if value >= 0 => Some(ArrayLength::Value(value as u64)),
        ConstVal::Int(_) => {
            diags.error(
                Code::LITERAL_OUT_OF_RANGE,
                span,
                format!("a negative array length (`{}::{name}` is the value of an integer constant)", res.ty_name(self_ty)),
            );
            None
        }
        ConstVal::Bool(_) | ConstVal::Float(_) => {
            let found = match value {
                ConstVal::Bool(_) => "bool",
                _ => "a float",
            };
            diags.error(
                Code::TYPE_MISMATCH,
                span,
                format!("mismatched types: an array length is a `usize`, and `{name}` is `{found}`"),
            );
            None
        }
    }
}

/// A value a length expression folded to: an integer, or the `bool` a comparison
/// produced, which `(PTR_BYTES < 8) as usize` turns into 0 or 1.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum LenVal {
    Int(i128),
    Bool(bool),
    /// `()` — and a block with no tail — so a statement-shaped constant
    /// (`const _: () = { assert!(…); }`) folds to the unit it declares rather
    /// than refusing at its first statement.
    Unit,
}

/// What a constant expression folds to, as a length asks for it.
#[derive(Clone, Debug)]
pub enum LenFold {
    Value(u64),
    /// A `const` this pass has not registered yet: module-level constants are read
    /// after the impls (a constant's declared type may be sized by an associated
    /// one), so a field sized by one waits for that pass rather than being refused.
    Waiting,
    /// Not foldable, with the reason a refusal quotes.
    Refused(String),
}

/// The number a length path names, from its segments: the reading an array length
/// needs when the path's head is a *module* (`limits::MAX`, `crate::limits::MAX`)
/// rather than a type, which is what the associated-constant spelling assumes.
pub fn array_len_segments(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    segments: &[String],
) -> LenFold {
    array_len_segments_of(store, res, module, segments, None)
}

/// The same fold with the enclosing item's own type in hand: a body writes
/// `[0; if Self::COMPRESS { … } else { Self::N * 2 }]`, and `Self` there is the
/// impl's type, which the declaration pass knows as `res.building` and a checked
/// body does not.
pub fn array_len_segments_of(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    segments: &[String],
    self_ty: Option<Ty>,
) -> LenFold {
    let saved = res.len_self_ty;
    if self_ty.is_some() {
        res.len_self_ty = self_ty;
    }
    let out = match len_path_value(store, res, module, segments, &mut Vec::new()) {
        Ok(LenVal::Int(value)) if value >= 0 => LenFold::Value(value as u64),
        Ok(LenVal::Int(_)) => LenFold::Refused("a negative length".to_owned()),
        Ok(LenVal::Bool(_)) => LenFold::Refused("a `bool`, where a length is a `usize`".to_owned()),
        Ok(LenVal::Unit) => LenFold::Refused("a `()`, where a length is a `usize`".to_owned()),
        Err(LenMiss::Waiting) => LenFold::Waiting,
        Err(LenMiss::Refused(reason)) => LenFold::Refused(reason),
    };
    res.len_self_ty = saved;
    out
}

/// A scalar a constant's initialiser folds to when a read site asks for the value
/// rather than a length: `const PTR_BYTES: usize = mem::size_of::<u64>();` is a
/// call the checker would otherwise refuse to run at the top of every body.
#[derive(Clone, Debug)]
pub enum ScalarFold {
    Int(i128),
    Bool(bool),
    Unit,
    /// A constant registration has not read yet.
    Waiting,
    Refused(String),
}

/// The value a constant expression names, for a read site that wants a scalar.
pub fn const_scalar_value(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    expr: &busty_syntax::ExprTree,
) -> ScalarFold {
    match len_value(store, res, module, expr, &mut Vec::new()) {
        Ok(LenVal::Int(value)) => ScalarFold::Int(value),
        Ok(LenVal::Bool(value)) => ScalarFold::Bool(value),
        Ok(LenVal::Unit) => ScalarFold::Unit,
        Err(LenMiss::Waiting) => ScalarFold::Waiting,
        Err(LenMiss::Refused(reason)) => ScalarFold::Refused(reason),
    }
}

/// Why a fold stopped short.
enum LenMiss {
    Waiting,
    Refused(String),
}

impl From<String> for LenMiss {
    fn from(reason: String) -> Self {
        LenMiss::Refused(reason)
    }
}

/// The number an array length written as a constant expression folds to.
///
/// The expression is folded against the constants registration has read: a path
/// is a module-level `const` (its own initialiser folded, in the module that
/// declared it, with a cycle guard) and integer arithmetic, comparisons, `!`,
/// unary `-`, `as` casts and `size_of::<T>()`/`align_of::<T>()` over those values.
/// A refusal carries why the length is not an integer — a call, a `static`, a
/// division by zero, a value that does not fit — and each caller quotes it in a
/// refusal that names the length.
pub fn array_len_value(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    expr: &busty_syntax::ExprTree,
) -> LenFold {
    let folded = match len_value(store, res, module, expr, &mut Vec::new()) {
        Ok(value) => value,
        Err(LenMiss::Waiting) => return LenFold::Waiting,
        Err(LenMiss::Refused(reason)) => return LenFold::Refused(reason),
    };
    match folded {
        LenVal::Int(value) if value < 0 => LenFold::Refused("a negative length".to_owned()),
        LenVal::Int(value) => match u64::try_from(value) {
            Ok(value) => LenFold::Value(value),
            Err(_) => LenFold::Refused("a value that does not fit a `usize`".to_owned()),
        },
        LenVal::Bool(_) => LenFold::Refused("a `bool`, where a length is a `usize`".to_owned()),
        LenVal::Unit => LenFold::Refused("a `()`, where a length is a `usize`".to_owned()),
    }
}

/// The same fold with the enclosing item's own type in hand.
///
/// A length written inside a body is read by [`len_path_value`] like any other, and
/// its head is a *path*: `[0u8; if Self::ENABLE { … } else { 0 }]` in a `const fn`
/// of an `impl` names `Self`, which no module holds. The declaration pass knows the
/// type as `res.building`; a body being folded out of its own item does not, so the
/// caller carries it — the same binding [`array_len_segments_of`] makes for a
/// length that is a bare path.
pub fn array_len_value_of(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    expr: &busty_syntax::ExprTree,
    self_ty: Option<Ty>,
) -> LenFold {
    let saved = res.len_self_ty;
    if self_ty.is_some() {
        res.len_self_ty = self_ty;
    }
    let out = array_len_value(store, res, module, expr);
    res.len_self_ty = saved;
    out
}

/// How deep the length folder is inside an associated constant's initialiser.
/// A cycle is a refusal at the bound, not a stack.
thread_local! {
    static FOLD_DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Every `const fn` body of a crate, keyed by name.
///
/// The caller takes this **before lowering**, because that is the last moment a
/// body is still in the parsed tree: `lower` moves each one into the body table it
/// is checked from, and the folders run after the syntax tree is gone.
pub fn const_fns(items: &[busty_syntax::ItemTree]) -> ConstFns {
    let mut into = ConstFns::default();
    collect_const_fns(items, &mut into);
    into
}

/// Collect the crate's `const fn` bodies, recursing through modules. A name two
/// functions share is not collected: `ConstFns::insert` drops it, because evaluating
/// the wrong body would answer a wrong number rather than refuse.
fn collect_const_fns(items: &[busty_syntax::ItemTree], into: &mut ConstFns) {
    for item in items {
        match &item.data {
            busty_syntax::ItemData::Fn(function) if function.constness => {
                into.insert_at(
                    function.name.clone(),
                    function.name_span.file.0,
                    function.name_span.lo,
                    ConstFn { params: function.params.iter().map(|p| p.name.clone()).collect(), body: function.body.clone() },
                );
            }
            // A constructor written in an `impl` block is a `const fn` like any
            // other: `AtomicUsize::new` is what a `static` atomics counter is
            // initialised with, and its body is only reachable through here.
            busty_syntax::ItemData::Impl(tree) => {
                for method in &tree.methods {
                    if method.constness {
                        into.insert_at(
                            method.name.clone(),
                            method.name_span.file.0,
                            method.name_span.lo,
                            ConstFn { params: method.params.iter().map(|p| p.name.clone()).collect(), body: method.body.clone() },
                        );
                    }
                }
            }
            busty_syntax::ItemData::Mod(module) => {
                if let Some(nested) = &module.items {
                    collect_const_fns(nested, into);
                }
            }
            _ => {}
        }
    }
}

fn len_value(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    expr: &busty_syntax::ExprTree,
    seen: &mut Vec<DefId>,
) -> Result<LenVal, LenMiss> {
    len_value_env(store, res, module, expr, seen, &mut Vec::new())
}

/// One block as a constant: its `let` statements bind folded scalars the
/// later statements read, its expression statements must fold (an `assert!`
/// that holds), and its tail is the block's value — `()` when it has none.
/// A statement outside that shape refuses the block by name.
fn len_body_value(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    body: &busty_syntax::BodyTree,
    seen: &mut Vec<DefId>,
    env: &mut Vec<(String, LenVal)>,
) -> Result<LenVal, LenMiss> {
    use busty_syntax::StmtForm;
    let frame = env.len();
    let folded = len_body_inner(store, res, module, body, seen, env);
    env.truncate(frame);
    folded
}

fn len_body_inner(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    body: &busty_syntax::BodyTree,
    seen: &mut Vec<DefId>,
    env: &mut Vec<(String, LenVal)>,
) -> Result<LenVal, LenMiss> {
    use busty_syntax::StmtForm;
    for stmt in &body.stmts {
        match &stmt.form {
            StmtForm::Let(let_stmt) => {
                let Some(init) = &let_stmt.init else {
                    return Err(LenMiss::Refused(format!(
                        "a `let {}` with no initialiser in a constant block",
                        let_stmt.name
                    )));
                };
                let value = len_value_env(store, res, module, init, seen, env)?;
                env.push((let_stmt.name.clone(), value));
            }
            StmtForm::Expr(expr) => {
                len_value_env(store, res, module, expr, seen, env)?;
            }
            StmtForm::LetPat(_) => {
                return Err(LenMiss::Refused("a pattern binding in a constant block".to_owned()));
            }
            StmtForm::Use(_) => {
                return Err(LenMiss::Refused("a `use` in a constant block".to_owned()));
            }
            // A nested item computes nothing here: its definition was hoisted
            // to the module, and a name it declares is read through that
            // module-level item like any other.
            StmtForm::Item(_) => {}
            StmtForm::Unsupported(what) => {
                return Err(LenMiss::Refused(format!("{what} in a constant block")));
            }
        }
    }
    match &body.tail {
        Some(tail) => len_value_env(store, res, module, tail, seen, env),
        None => Ok(LenVal::Unit),
    }
}

/// `len_value` with the block locals in scope: a constant block
/// (`const _: () = { let n = 1; assert!(n < 2); }`) binds names a later
/// statement reads, and those names are the innermost frame here — a local
/// shadows a constant of the same name, exactly as it does in a body.
fn len_value_env(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    expr: &busty_syntax::ExprTree,
    seen: &mut Vec<DefId>,
    env: &mut Vec<(String, LenVal)>,
) -> Result<LenVal, LenMiss> {
    use busty_syntax::{BinOp, ExprKind as Ek, UnOp};
    match &expr.kind {
        Ek::Int { value, .. } => Ok(LenVal::Int(value.get())),
        Ek::Bool(value) => Ok(LenVal::Bool(*value)),
        Ek::Unit => Ok(LenVal::Unit),
        Ek::Block(body) => len_body_value(store, res, module, body, seen, env),
        Ek::If(if_expr) => match len_value_env(store, res, module, &if_expr.cond, seen, env)? {
            // Only the taken branch folds: `assert!(c)` is `if !c { panic!(…) }`,
            // and a constant that passes never evaluates the panic.
            LenVal::Bool(true) => len_body_value(store, res, module, &if_expr.then, seen, env),
            LenVal::Bool(false) => match &if_expr.otherwise {
                Some(otherwise) => len_value_env(store, res, module, otherwise, seen, env),
                None => Ok(LenVal::Unit),
            },
            _ => Err(LenMiss::Refused("an `if` whose condition is not a `bool` in a constant".to_owned())),
        },
        Ek::Path(path) => {
            if path.segments.len() == 1 {
                if let Some((_, value)) = env.iter().rev().find(|(bound, _)| bound == &path.segments[0]) {
                    return Ok(*value);
                }
            }
            len_path_value(store, res, module, &path.segments, seen)
        }
        Ek::Unary(UnOp::Neg, inner) => match len_value_env(store, res, module, inner, seen, env)? {
            LenVal::Int(value) => value.checked_neg().map(LenVal::Int).ok_or(LenMiss::Refused("its value overflows an `i128`".to_owned())),
            LenVal::Bool(_) => Err(LenMiss::Refused("this build does not negate a `bool` in a constant".to_owned())),
            LenVal::Unit => Err(LenMiss::Refused("a unit value negated in a constant".to_owned())),
        },
        Ek::Unary(UnOp::Not, inner) => match len_value_env(store, res, module, inner, seen, env)? {
            LenVal::Int(value) => Ok(LenVal::Int(!value)),
            LenVal::Bool(value) => Ok(LenVal::Bool(!value)),
            LenVal::Unit => Err(LenMiss::Refused("a unit value negated in a constant".to_owned())),
        },
        Ek::Unary(_, _) => Err(LenMiss::Refused("a dereference in a constant expression".to_owned())),
        Ek::Binary(op, left, right) => {
            let left = len_value_env(store, res, module, left, seen, env)?;
            let right = len_value_env(store, res, module, right, seen, env)?;
            len_binary(*op, left, right)
        }
        Ek::QualifiedPath(path) if path.trait_path.is_empty() => {
            // `<u8>::MAX` / `<Mask>::BITS`: a primitive's own constant, read from
            // the type the qualifier names — an alias to it included — so this
            // folds what the same name written as a path folds.
            let owner = const_owner_src(res, store, module, &path.self_ty, res.len_self_ty.unwrap_or(Ty::Unit));
            match owner.map(|ty| under_alias(res, ty)) {
                Some(ty) => match busty_store::primitive_const(ty, &path.name) {
                    Some(bound) => match bound.int_value() {
                        Some(value) => Ok(LenVal::Int(value)),
                        None => Err(LenMiss::Refused(format!(
                            "`{}` on `{}` is a float, which no length this build folds can be",
                            path.name,
                            res.ty_name(ty)
                        ))),
                    },
                    None => Err(LenMiss::Refused(format!(
                        "no associated constant named `{}` on `{}`",
                        path.name,
                        res.ty_name(ty)
                    ))),
                },
                None => Err(LenMiss::Refused(format!("a bound on `{}` in a constant", path.self_ty.describe()))),
            }
        }
        Ek::MethodCall(payload) if payload.name == "ilog10" && payload.args.is_empty() => {
            match len_value_env(store, res, module, &payload.receiver, seen, env)? {
                LenVal::Int(value) if value > 0 => {
                    let mut digits = 0i128;
                    let mut rest = value;
                    while rest >= 10 {
                        rest /= 10;
                        digits += 1;
                    }
                    Ok(LenVal::Int(digits))
                }
                _ => Err(LenMiss::Refused("`ilog10` of a value with no log10 in a constant".to_owned())),
            }
        }
        Ek::Cast(cast) => {
            let value = len_value_env(store, res, module, &cast.value, seen, env)?;
            len_cast(value, &cast.ty)
        }
        Ek::Call(call) => {
            // A call to a `const fn` of this crate is evaluated from its body: that
            // is what `const` promises, and the arguments are folded first so a call
            // to a call is the same question one level down.
            if call.args.is_empty() {
                return len_intrinsic(store, res, module, &call.callee, &call.type_args, expr.span);
            }
            if call.callee.len() == 1 {
                let mut values = Vec::with_capacity(call.args.len());
                for arg in &call.args {
                    values.push(len_value_env(store, res, module, arg, seen, env)?);
                }
                return const_fn::call(res, &call.callee[0], values, 0);
            }
            Err(LenMiss::Refused(format!("the call `{}` takes an argument", call.callee.join("::"))))
        }
        other => Err(LenMiss::Refused(format!("`{other:?}` is not a constant this build folds"))),
    }
}

/// One operator over two folded values. Every arithmetic arm is checked, so a
/// length that would wrap is refused rather than folded to a number the source
/// never wrote.
pub(crate) fn len_binary(op: busty_syntax::BinOp, left: LenVal, right: LenVal) -> Result<LenVal, LenMiss> {
    use busty_syntax::BinOp;
    let overflow = || LenMiss::Refused("its value overflows an `i128`".to_owned());
    match (op, left, right) {
        (BinOp::Add, LenVal::Int(a), LenVal::Int(b)) => a.checked_add(b).map(LenVal::Int).ok_or_else(overflow),
        (BinOp::Sub, LenVal::Int(a), LenVal::Int(b)) => a.checked_sub(b).map(LenVal::Int).ok_or_else(overflow),
        (BinOp::Mul, LenVal::Int(a), LenVal::Int(b)) => a.checked_mul(b).map(LenVal::Int).ok_or_else(overflow),
        (BinOp::Div, LenVal::Int(a), LenVal::Int(b)) => a.checked_div(b).map(LenVal::Int).ok_or(LenMiss::Refused("a division by zero".to_owned())),
        (BinOp::Rem, LenVal::Int(a), LenVal::Int(b)) => a.checked_rem(b).map(LenVal::Int).ok_or(LenMiss::Refused("a remainder by zero".to_owned())),
        (BinOp::BitAnd, LenVal::Int(a), LenVal::Int(b)) => Ok(LenVal::Int(a & b)),
        (BinOp::BitOr, LenVal::Int(a), LenVal::Int(b)) => Ok(LenVal::Int(a | b)),
        (BinOp::BitXor, LenVal::Int(a), LenVal::Int(b)) => Ok(LenVal::Int(a ^ b)),
        (BinOp::Shl, LenVal::Int(a), LenVal::Int(b)) => match u32::try_from(b) {
            Ok(shift) if shift < 128 => Ok(LenVal::Int(a << shift)),
            _ => Err(LenMiss::Refused(format!("a shift by `{b}` bits"))),
        },
        (BinOp::Shr, LenVal::Int(a), LenVal::Int(b)) => match u32::try_from(b) {
            Ok(shift) if shift < 128 => Ok(LenVal::Int(a >> shift)),
            _ => Err(LenMiss::Refused(format!("a shift by `{b}` bits"))),
        },
        (BinOp::Eq, a, b) => Ok(LenVal::Bool(a == b)),
        (BinOp::Ne, a, b) => Ok(LenVal::Bool(a != b)),
        (BinOp::Lt, LenVal::Int(a), LenVal::Int(b)) => Ok(LenVal::Bool(a < b)),
        (BinOp::Le, LenVal::Int(a), LenVal::Int(b)) => Ok(LenVal::Bool(a <= b)),
        (BinOp::Gt, LenVal::Int(a), LenVal::Int(b)) => Ok(LenVal::Bool(a > b)),
        (BinOp::Ge, LenVal::Int(a), LenVal::Int(b)) => Ok(LenVal::Bool(a >= b)),
        (BinOp::And, LenVal::Bool(a), LenVal::Bool(b)) => Ok(LenVal::Bool(a && b)),
        (BinOp::Or, LenVal::Bool(a), LenVal::Bool(b)) => Ok(LenVal::Bool(a || b)),
        (op, _, _) => Err(LenMiss::Refused(format!("the operator `{}` over these values", op.symbol()))),
    }
}

/// One `as` cast over a folded value: a `bool` is 0 or 1, and an integer keeps the
/// low bits of the type it is cast to, sign-extended when that type is signed —
/// which is what `as` means, so a cast to a narrow type can change the answer.
pub(crate) fn len_cast(value: LenVal, ty: &TySrc) -> Result<LenVal, LenMiss> {
    let int = match ty {
        TySrc::Int(int) => *int,
        TySrc::Bool => {
            return match value {
                LenVal::Bool(value) => Ok(LenVal::Bool(value)),
                LenVal::Int(value) => Err(LenMiss::Refused(format!("`{value} as bool`"))),
                LenVal::Unit => Err(LenMiss::Refused("a unit value cast in a constant".to_owned())),
            };
        }
        TySrc::Named(name) => match IntTy::from_name(name) {
            Some(int) => int,
            None => return Err(LenMiss::Refused(format!("a cast to `{name}`, which is not an integer type here"))),
        },
        other => return Err(LenMiss::Refused(format!("a cast to `{}`", other.spelling()))),
    };
    let bits = int.bits();
    let value = match value {
        LenVal::Bool(value) => i128::from(value),
        LenVal::Int(value) => value,
        LenVal::Unit => return Err(LenMiss::Refused("a unit value cast in a constant".to_owned())),
    };
    let bits_mask: u128 = if bits >= 128 { u128::MAX } else { (1u128 << bits) - 1 };
    let raw = (value as u128) & bits_mask;
    let folded = if int.signed() && bits < 128 && (raw >> (bits - 1)) & 1 == 1 {
        (raw | !bits_mask) as i128
    } else {
        raw as i128
    };
    Ok(LenVal::Int(folded))
}

/// `size_of::<T>()` and `align_of::<T>()`, which are the two calls a crate writes
/// to size a buffer: the value is the layout this build lays `T` out with, so the
/// length and the array it sizes cannot disagree.
fn len_intrinsic(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    callee: &[String],
    type_args: &[TySrc],
    span: Span,
) -> Result<LenVal, LenMiss> {
    // `size_of` is `core::mem::size_of`, reached through `use core::mem;`, through
    // `use core::mem::size_of;`, or by its full path. A call to a function the
    // crate declares under that name is not it.
    let folds = match callee {
        [only] => matches!(only.as_str(), "size_of" | "align_of"),
        [head, name] => head == "mem" && matches!(name.as_str(), "size_of" | "align_of"),
        [root, head, name] => matches!(root.as_str(), "core" | "std") && head == "mem" && matches!(name.as_str(), "size_of" | "align_of"),
        _ => false,
    };
    if !folds {
        return Err(LenMiss::Refused(format!("the call `{}`", callee.join("::"))));
    }
    let name = callee.last().map(String::as_str).unwrap_or("");
    let Some(ty_src) = type_args.first() else {
        return Err(LenMiss::Refused(format!("`{name}` with no type argument")));
    };
    let mut scratch = Diags::new();
    let scope = Scope::plain(&[], None);
    let Some(ty) = ty_of(store, res, module, ty_src, &scope, "a `size_of` in an array length", span, &mut scratch) else {
        return Err(LenMiss::Refused(format!("the size of `{}`, a type this build does not lay out here", ty_src.spelling())));
    };
    // A length folded here runs while the declarations are being read, and a
    // type's layout is laid out after them: a template and every instantiation of
    // it have no row yet, and `size_of` answers an absent row with zero. Refused
    // rather than folded, because `[u8; size_of::<Holder<u8>>()]` would then be a
    // zero-length array this build accepted and rustc sized at eight.
    if !layout_is_known(res, store, ty) {
        // The length is foldable exactly when the type's layout is: one that names
        // no projection can be laid out here, from its own fields, and one that
        // names one is refused below rather than folded from the zero an absent
        // row reads as.
        if !names_projection(store, res, ty) {
            let adts: Vec<(DefId, AdtDef)> = res.adts.iter().cloned().collect();
            let mut done: Vec<(DefId, AdtLayout)> = Vec::new();
            let mut state: HashMap<DefId, Visit> = HashMap::new();
            let mut scratch = Diags::new();
            if let Ty::Adt(def) = ty {
                let _ = layout_of(def, &adts, &mut done, &mut state, &mut scratch, &store.tuples, &store.pointees);
            }
            for (def, layout) in done {
                if res.layouts.get(def).is_none() {
                    res.layouts.push(def, layout);
                }
            }
        }
    }
    // Unreachable from a program, kept as a guard: the length is only folded for a
    // type whose layout is laid out on demand above, and that path is taken unless
    // the type names a projection — which needs either an impl that binds it (the
    // layout is then real) or a bound that fails first (`E0277`). A `phrase` row
    // has no program to assert it; the guard is what keeps the alternative from
    // being the width an open type reads as.
    if !layout_is_known(res, store, ty) {
        return Err(LenMiss::Refused(format!(
            "the size of `{}`, a type whose layout is not laid out before this length is folded",
            ty_src.spelling()
        )));
    }
    let folded = match name {
        "align_of" => busty_store::align_of(ty, &res.layouts, &store.tuples, &store.pointees),
        _ => busty_store::size_of(ty, &res.layouts, &store.tuples, &store.pointees),
    };
    Ok(LenVal::Int(folded as i128))
}

/// Whether `ty`'s layout is in the table, so that a fold of it is an answer
/// rather than the zero an absent row reads as. An open application has no row by
/// construction, and an aggregate is only as known as its members.
fn layout_is_known(res: &Resolution, store: &Store, ty: Ty) -> bool {
    match ty {
        Ty::Adt(def) => res.layouts.get(def).is_some(),
        Ty::App(_) | Ty::Assoc(_) | Ty::AssocRef { .. } | Ty::Param(_) | Ty::ParamRef { .. } => false,
        Ty::Array { elem, .. } => layout_is_known(res, store, elem.ty(store)),
        Ty::Option { elem } => layout_is_known(res, store, elem.ty(store)),
        Ty::Tuple(index) => match store.tuple_of(index) {
            Some(members) => members.iter().all(|member| layout_is_known(res, store, *member)),
            None => true,
        },
        _ => true,
    }
}

/// The type a name denotes with every alias in front of it taken off: with
/// `type Mask = u16;`, the `Ty::Adt` that `Mask::BITS` resolves its head to is
/// `u16` — the type whose own constants it reads.
///
/// A chain ends where the row is not an alias, and the count bounds a cycle
/// (refused separately, as `E0391`). A generic alias's right-hand side names its
/// own parameters, so it is answered as written and a constant read through it is
/// not a primitive's.
fn under_alias(res: &Resolution, ty: Ty) -> Ty {
    let mut ty = ty;
    for _ in 0..32 {
        let Ty::Adt(def) = ty else { break };
        let Some(row) = res.aliases.get(def) else { break };
        ty = row.rhs;
    }
    ty
}

/// A primitive's constant as the registration-time folders hold it: an integer as
/// its value, a float as its value, and a non-finite one as the number its own bit
/// pattern is — the same value rustc's constant is, which prints as `NaN` or `inf`.
fn prim_const_value(bound: busty_store::PrimConst) -> Option<ConstVal> {
    Some(match bound {
        busty_store::PrimConst::Int { value, .. } => ConstVal::Int(value),
        busty_store::PrimConst::Float { value, .. } => ConstVal::Float(value),
        busty_store::PrimConst::FloatBits { bits, ty } => ConstVal::Float(match ty {
            busty_store::FloatTy::F32 => f64::from(f32::from_bits(bits as u32)),
            busty_store::FloatTy::F64 => f64::from_bits(bits),
        }),
    })
}

/// A path in a length expression: a module-level `const` (`TAIL_BYTES`,
/// `self::LIMIT`, `crate::limits::MAX`, or a name a `use` brought in), folded from
/// its own initialiser in the module that declared it.
fn len_path_value(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    segments: &[String],
    seen: &mut Vec<DefId>,
) -> Result<LenVal, LenMiss> {
    let written = segments.join("::");
    let Some((name, _)) = segments.split_last() else { return Err(LenMiss::Refused("an empty path".to_owned())) };
    // A primitive's own bounds (`i8::MIN`, `u64::MAX`, `usize::BITS`): no item
    // declares them, and a constant block asserts over them
    // (`const _: () = { assert!(i8::MIN < 0); }` is `itoa`'s shape).
    if segments.len() == 2 {
        // `Self::NAME` inside an associated constant's own initialiser names the
        // *inherent* constant when the type has one — `impl Float for f64 { const
        // MANTISSA_DIGITS: u32 = Self::MANTISSA_DIGITS; }` is the primitive's own
        // count, not a recursion through the impl it is written in — so `Self` is
        // read as the type it was bound to here. Every other head is the type the
        // name denotes, an alias or a `use`d name included: `[u8; Mask::BITS]` with
        // `type Mask = u16;` reads the length `[u8; u16::BITS]` reads. A float's
        // counts are integers and fold, and a float's *value* — `f32::MAX` — has no
        // integer to be, so it is refused rather than read as one.
        let head = match segments[0].as_str() {
            "Self" => res.len_self_ty,
            other => const_owner(res, store, module, other, Ty::Unit),
        };
        if let Some(bound) = head.and_then(|ty| busty_store::primitive_const(under_alias(res, ty), &segments[1])) {
            return match bound.int_value() {
                Some(value) => Ok(LenVal::Int(value)),
                None => Err(LenMiss::Refused(format!(
                    "`{written}` is a float, which no length this build folds can be"
                ))),
            };
        }
    }
    let mut at = module;
    if segments.len() > 1 {
        at = match segments[0].as_str() {
            "crate" => res.root(),
            "self" => module,
            "super" => res.module(module).parent.unwrap_or(module),
            other => match res.lookup_module(store, module, other) {
                Some(child) => child,
                None if segments.len() == 2 => {
                    // An associated constant of a type in scope (`u128::MAX_STR_LEN`
                    // in a const argument's arithmetic): the head names the type,
                    // and the constant's folded value is the answer — the same
                    // reading `const_expr` gives an initialiser. `Self` has no
                    // type here, so it falls through to the refusal below.
                    // `Self::N` inside the type's own declaration is the type being
                    // read: `data: [u64; Self::NUM * 2]` is how a table states its
                    // own length, and the def being resolved is `Self` there.
                    {
                        let self_ty = res
                            .len_self_ty
                            .or_else(|| res.building.last().map(|def| Ty::Adt(*def)))
                            .unwrap_or(Ty::Unit);
                        if let Some(owner) = const_owner(res, store, module, other, self_ty) {
                            if let Some(constant) = res.const_by_name(owner, name) {
                                let constant = constant.clone();
                                return match &constant.init {
                                    ConstInit::Scalar(ConstVal::Int(value)) => Ok(LenVal::Int(*value)),
                                    ConstInit::Scalar(ConstVal::Bool(value)) => Ok(LenVal::Bool(*value)),
                                    ConstInit::Scalar(ConstVal::Float(_)) => {
                                        Err(LenMiss::Refused(format!("`{written}` has no integer value this build folds")))
                                    }
                                    // An initialiser this build kept as an expression —
                                    // a trait's default (`const EXP_MASK: i32 =
                                    // (1 << Self::NUM_EXP_BITS) - 1;`) or an impl's
                                    // (`const MIN_DEC_EXP: i32 = f64::MIN_10_EXP - 1;`)
                                    // — is folded here with `Self` bound to the
                                    // constant's own type, which is the binding the
                                    // expression was written against. Before this the
                                    // arm refused by name, which is why a table's own
                                    // length (`[u8; f64::EXP_MASK as usize + 1]`) could
                                    // not be laid out while the same constant printed
                                    // its value.
                                    ConstInit::Inlined(init) => {
                                        // A bound on the nesting rather than a set of
                                        // names: an initialiser that reaches itself
                                        // (`const A: i32 = Self::A;`) has nothing to
                                        // fold, and the answer is a refusal rather
                                        // than a stack. Sixteen is far past the four
                                        // levels a table's own constants need.
                                        if FOLD_DEPTH.with(|cell| cell.get()) >= 16 {
                                            return Err(LenMiss::Refused(format!(
                                                "`{written}`, whose initialiser folds back to itself"
                                            )));
                                        }
                                        let bound = res.len_self_ty;
                                        // `Self` in the initialiser is the type the
                                        // constant was asked *of*, not the row's own
                                        // `self_ty`: a trait's default const is filed
                                        // against the trait's `Self`, while the
                                        // question here is `f64::EXP_MASK`.
                                        res.len_self_ty = Some(owner);
                                        FOLD_DEPTH.with(|cell| cell.set(cell.get() + 1));
                                        let folded = len_value_env(store, res, module, &init.clone(), seen, &mut Vec::new());
                                        FOLD_DEPTH.with(|cell| cell.set(cell.get() - 1));
                                        res.len_self_ty = bound;
                                        folded
                                    }
                                };
                            }
                            // The owner is a type whose associated constants are
                            // read with its impls, after this pass: the field is
                            // reported by the retry that runs once they are, which
                            // is the same road a field naming a `const` below it
                            // takes. A `Self` with no type in hand is not that
                            // case — there is nothing to retry against, and
                            // waiting would leave the reader with an internal
                            // invariant instead of the refusal it can read.
                            if !matches!(owner, Ty::Unit) {
                                return Err(LenMiss::Waiting);
                            }
                        }
                    }
                    return Err(LenMiss::Refused(format!(
                        "`{written}` is an associated constant, and this build folds one only where the whole length is that path"
                    )));
                }
                None => return Err(LenMiss::Refused(format!("`{other}` is not a module in scope"))),
            },
        };
        for (position, step) in segments[1..segments.len() - 1].iter().enumerate() {
            match res.lookup_module(store, at, step) {
                Some(child) => at = child,
                None => {
                    // The step before the last names a *type* in the module the
                    // head resolved to — `dep::Tag::WIDTH`, `crate::shapes::Point::N`
                    // — so the constant is one the type carries rather than one a
                    // module declares. Its folded value is the answer, exactly as
                    // `u128::MAX_STR_LEN`'s is a few lines above.
                    if position + 3 == segments.len() {
                        let owner = res.modules.modules[at as usize]
                            .types
                            .iter()
                            .find(|entry| entry.name == store.intern_str(step))
                            .map(|entry| entry.def)
                            .filter(|def| res.adt(*def).is_some())
                            .map(Ty::Adt);
                        if let Some(owner) = owner {
                            if let Some(constant) = res.const_by_name(owner, name).cloned() {
                                return match constant.init {
                                    ConstInit::Scalar(ConstVal::Int(value)) => Ok(LenVal::Int(value)),
                                    ConstInit::Scalar(ConstVal::Bool(value)) => Ok(LenVal::Bool(value)),
                                    _ => Err(LenMiss::Refused(format!(
                                        "`{written}` is an associated constant this build does not fold into a length"
                                    ))),
                                };
                            }
                        }
                    }
                    return Err(LenMiss::Refused(format!("`{step}` is not a module in scope")));
                }
            }
        }
    }
    let Some(def) = res.lookup_value(store, at, name) else {
        return Err(LenMiss::Refused(format!("`{written}` is not a constant in scope")));
    };
    let Some(item) = res.value_item(def).cloned() else {
        // The name is bound, so the item exists; a module-level `const` gets its
        // value row in the pass after the impls, and a field that names one waits
        // for it. Anything else under that name is not a constant at all.
        let kind = store.defs.get(def as usize).map(|row| row.kind).unwrap_or(def_kind::OTHER);
        return if kind == def_kind::CONST {
            Err(LenMiss::Waiting)
        } else {
            Err(LenMiss::Refused(format!("`{written}` is not a constant")))
        };
    };
    if item.is_static {
        return Err(LenMiss::Refused(format!("`{written}` is a `static`, not a constant")));
    }
    if seen.contains(&def) {
        return Err(LenMiss::Refused(format!("`{written}` is a constant whose value depends on itself")));
    }
    seen.push(def);
    let folded = len_value(store, res, item.module, &item.value, seen);
    seen.pop();
    folded.map_err(|miss| match miss {
        LenMiss::Waiting => LenMiss::Waiting,
        LenMiss::Refused(reason) => LenMiss::Refused(format!("`{written}` is initialised with {reason}")),
    })
}

/// `Option<T>` written in a signature: the one type `Some`/`None` build, with
/// the payload a rejection by name when it is a shape an option cannot hold.
fn option_ty(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    args: &[TySrc],
    scope: &Scope<'_>,
    what: &str,
    span: Span,
    diags: &mut Diags,
) -> Option<Ty> {
    if args.len() != 1 {
        diags.error(
            Code::GENERIC_ARGS,
            span,
            format!("wrong number of type arguments for `Option`: expected 1, found {}", args.len()),
        );
        return None;
    }
    let inner = ty_of(store, res, module, &args[0], scope, what, span, diags)?;
    match option_payload(store, inner) {
        Some(ty) => Some(ty),
        None => {
            refusal(
                diags,
                span,
                &format!("an `Option` of `{}` (a payload here is {}, and `{}` is not)", res.ty_name(inner), PAYLOAD_ROWS, res.ty_name(inner)),
            );
            None
        }
    }
}

fn ty_of(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    ty: &TySrc,
    scope: &Scope<'_>,
    what: &str,
    span: Span,
    diags: &mut Diags,
) -> Option<Ty> {
    match ty {
        TySrc::Unit => Some(Ty::Unit),
        // `!` is a value no expression produces: a body ending in `process::exit`
        // has this type, and the block it ends is `!`, so an `if` whose other arm
        // answers a `String` still types.
        TySrc::Never => Some(Ty::Never),
        TySrc::Int(int) => Some(Ty::Int(*int)),
        TySrc::Float(float) => Some(Ty::Float(*float)),
        TySrc::Bool => Some(Ty::Bool),
        TySrc::Char => Some(Ty::Char),
        // `str` is unsized: it is only a type behind a reference, and `&str`
        // arrives here already spelled as the slice of bytes it is.
        TySrc::Str => {
            diags.error(
                Code::TRAIT_NOT_IMPLEMENTED,
                span,
                format!("the size for values of type `str` cannot be known at compilation time: {what}"),
            );
            None
        }
        // `(A, B)`: a tuple type. Its elements are resolved like any other type,
        // so a tuple of a generic parameter is one monomorphisation substitutes
        // through ([`Resolution::subst_ty`]).
        TySrc::Tuple(elements) => {
            let mut members = Vec::with_capacity(elements.len());
            for element in elements {
                members.push(ty_of(store, res, module, element, scope, what, span, diags)?);
            }
            Some(Ty::Tuple(store.intern_tuple(&members)))
        }
        // `Self` inside an `impl` or a `trait` is that block's type, exactly as
        // rustc resolves it.
        TySrc::Named(name) if name == "Self" => match scope.self_ty {
            Some(self_ty) => Some(self_ty),
            None => {
                diags.error(
                    Code::SELF_OUTSIDE_IMPL,
                    span,
                    format!("can't use `Self` outside of an impl or trait: {what}"),
                );
                None
            }
        },
        TySrc::Named(name) => {
            if let Some(index) = scope.params.iter().position(|param| &param.name == name) {
                if scope.params[index].is_const {
                    refusal(diags, span, &format!("the const parameter `{name}` used where a type is expected: {what}"));
                    return None;
                }
                return Some(Ty::Param(index as u32));
            }
            // A type the enclosing body declares answers first, as it does for a
            // path: `impl Point` written beside `struct Point` names that one.
            let declared = scope
                .owner
                .and_then(|owner| res.nested_name(store, module, name, Namespace::Type, owner, &scope.blocks));
            match declared.or_else(|| res.lookup_type(store, module, name)) {
                Some(def) => {
                    // An alias names a type like a struct does, but a bare use
                    // supplies no arguments: a plain alias expands here, a generic
                    // one is a missing-generics refusal (`expand_alias` reports it).
                    if store.defs.get(def as usize).map(|row| row.kind) == Some(def_kind::ALIAS) {
                        return expand_alias(store, res, def, &[], name, span, diags);
                    }
                    // A name written with no argument list takes the
                    // declaration's defaults when they complete it, and is
                    // `E0107` when they do not.
                    if !res.params(def).is_empty() {
                        let concrete = res.bare_defaults(store, def, name, span, diags)?;
                        return res.finish_application(store, def, &concrete, span, diags);
                    }
                    Some(Ty::Adt(def))
                }
                None if name == "Vec" => {
                    diags.error(
                        Code::GENERIC_ARGS,
                        span,
                        format!("missing generics for struct `Vec`: expected 1 generic argument, found 0: {what}"),
                    );
                    None
                }
                None if name == "Option" => {
                    diags.error(
                        Code::GENERIC_ARGS,
                        span,
                        format!("missing generics for enum `Option`: expected 1 generic argument, found 0: {what}"),
                    );
                    None
                }
                // `Result` is the prelude's enum: rustc puts the name in every
                // crate's scope, so a bare `Result` is a missing-generics error
                // rather than an unknown type. It is reached by the path the
                // shipped `std` declares, which is the same def
                // `use std::result::Result;` names.
                None if name == "Result" => {
                    diags.error(
                        Code::GENERIC_ARGS,
                        span,
                        format!("missing generics for enum `Result`: expected 2 generic arguments, found 0: {what}"),
                    );
                    None
                }
                // `String` is the prelude's own heap string: rustc's prelude puts
                // the name in every crate's scope, so a bare `String` in a
                // signature is this build's `String` rather than an unknown name.
                None if name == "String" => Some(Ty::String),
                None => {
                    // A name that is declared, but only in the value namespace —
                    // a constant, a static, a function — is rustc's E0573, not
                    // "cannot find a type": the name exists, in the wrong
                    // namespace.
                    if let Some(def) = res.lookup_value(store, module, name) {
                        let kind = res.value_kind_word(store, def);
                        diags.error(
                            Code::EXPECTED_TYPE_FOUND_VALUE,
                            span,
                            format!(
                                "cannot find type `{name}` in this scope: {what} (a {kind} named `{name}` exists in another namespace)"
                            ),
                        );
                        return None;
                    }
                    diags.error(Code::TYPE_NOT_FOUND, span, format!("cannot find type `{name}` in this scope: {what}"));
                    None
                }
            }
        }
        // `<T as Trait>::Item`: the trait is written, so it is not searched for.
        TySrc::Qualified { self_ty: inner, trait_path, trait_args, name } => {
            let Some(base) = ty_of(store, res, module, inner, scope, what, span, diags) else { return None };
            let written = trait_path.join("::");
            // A prelude trait named by path is a row this build synthesises on
            // first mention, so `<u8 as core::convert::TryFrom<i64>>::Error` in a
            // crate that never names `TryFrom` elsewhere meets a row that does not
            // exist yet. Materialising it here is the same answer `T: TryFrom<U>`
            // gets from a bound.
            let trait_def = match res.trait_path(store, module, &written) {
                Some(def) => def,
                None => match trait_path.last() {
                    Some(last)
                        if builtin_trait(last)
                            && (trait_path.len() == 1 || builtin_trait_module(&trait_path[..trait_path.len() - 1].join("::"))) =>
                    {
                        ensure_builtin_trait(store, res, last)
                    }
                    _ => {
                        diags.error(Code::TRAIT_NOT_FOUND, span, format!("cannot find trait `{written}` in this scope"));
                        return None;
                    }
                },
            };
            let Some(declaring) = res.assoc_declaring(trait_def, name) else {
                diags.error(
                    Code::ASSOC_TYPE_NOT_FOUND,
                    span,
                    format!("associated type `{name}` not found in trait `{}`: {what}", trait_path.join("::")),
                );
                return None;
            };
            // `<S as Tr<u8>>::Out` names one *instantiation* of the trait: the
            // impl row's own arguments select the binding, so `impl Tr<u8> for S`
            // and `impl Tr<u16> for S` answer different types rather than reading
            // as an ambiguous pair. A row that answers nothing — a bound still
            // open, or a trait whose impls have not been read yet — stays the
            // projection the unapplied form answers.
            let mut args = Vec::with_capacity(trait_args.len());
            for arg in trait_args {
                args.push(ty_of(store, res, module, arg, scope, what, span, diags)?);
            }
            let applied = match args.is_empty() {
                true => None,
                false => Some(res.app(declaring, args.clone())),
            };
            if !args.is_empty() {
                if let Some(ty) = res.assoc_binding_for(store, base, declaring, &args, name) {
                    return Some(ty);
                }
                // No impl row answers yet — a signature is resolved before the
                // impls are read — so the projection carries the application and
                // `normalise_assoc` reads it again when the rows exist.
                if res.is_closed(base) {
                    return Some(res.projection_applied(store, base, declaring, name, applied));
                }
            }
            return Some(res.assoc_of(store, base, declaring, name));
        }
        // `shapes::Point`: the module tree decides, in the type namespace only.
        TySrc::Path(segments) => {
            // `Self::Buffer` and `T::Item` before the module tree sees them: a
            // two-segment path whose first segment is `Self` or a parameter of the
            // enclosing item is an associated type, never a module and a name.
            if segments.len() == 2 && is_assoc_base(&segments[0], scope) {
                return assoc_type_of(store, res, segments, scope, what, span, diags);
            }
            if let Some(index) = segments
                .last()
                .and_then(|last| scope.params.iter().position(|param| &param.name == last))
            {
                if segments.len() == 1 || segments[..segments.len() - 1].iter().all(|s| s == "self") {
                    return Some(Ty::Param(index as u32));
                }
            }
            // A name the enclosing body declares answers first: `fn mk() -> P`
            // written beside `struct P` inside one function names that `P`, and no
            // other item's signature may.
            let nested = match (segments.len(), scope.owner) {
                (1, Some(owner)) => res.nested_name(store, module, &segments[0], Namespace::Type, owner, &scope.blocks),
                _ => None,
            };
            let found = match nested {
                Some(def) => Ok(def),
                None => res.item_path(store, module, segments, false, Namespace::Type, span),
            };
            match found {
                Ok(def) => {
                    if store.defs.get(def as usize).map(|row| row.kind) == Some(def_kind::ALIAS) {
                        return expand_alias(store, res, def, &[], &segments.join("::"), span, diags);
                    }
                    // The same rule at a path: `m::Proxy` written bare takes the
                    // declaration's defaults, and a position without one is
                    // `E0107` naming the path the crate wrote.
                    if !res.params(def).is_empty() {
                        let concrete = res.bare_defaults(store, def, &segments.join("::"), span, diags)?;
                        return res.finish_application(store, def, &concrete, span, diags);
                    }
                    Some(Ty::Adt(def))
                }
                Err(error) => {
                    diags.error(error.code, span, format!("{}: {what}", error.message));
                    None
                }
            }
        }
        // A builtin written as a path (`alloc::boxed::Box<u8>`, `std::vec::Vec<u8>`):
        // the same name the `use` spelling binds, so it is read as the bare one and
        // every arm below answers it exactly as it answers `Box<u8>`. The path is
        // read by module as well as by spelling, so `use alloc::vec;` and then
        // `vec::Vec<u8>` names the same type the absolute spelling does.
        TySrc::App { name, args } if builtin_type_spelling(res, store, module, name).is_some() => {
            let name = builtin_type_spelling(res, store, module, name).expect("guarded above").to_owned();
            let rewritten = TySrc::App { name, args: args.clone() };
            ty_of(store, res, module, &rewritten, scope, what, span, diags)
        }
        // `Box<dyn Trait>`: a trait object that owns its value. The object's two
        // words are the allocation's address and its vtable, so a box of one is
        // the same value shape a `&dyn Trait` is and differs only in who releases
        // it — the same distinction `Box<T>` and `&T` already have.
        TySrc::App { name, args } if name == "Box" && matches!(args.as_slice(), [TySrc::Dyn { .. }]) => {
            let [TySrc::Dyn { path, bounds }] = args.as_slice() else { unreachable!("guarded above") };
            let (def, markers) = dyn_object(store, res, module, path, bounds, what, span, diags)?;
            Some(Ty::Dyn { def, mutable: false, owned: true, markers })
        }
        // `Box<T>`: one heap address owning a `T`. It is a type of the language
        // rather than of a prelude module, so the name is recognised here before a
        // declaration lookup can miss it.
        TySrc::App { name, args } if name == "Box" => {
            match args.len() {
                1 => {}
                found => {
                    diags.error(
                        Code::GENERIC_ARGS,
                        span,
                        format!("wrong number of generic arguments for `Box`: expected 1, found {found}"),
                    );
                    return None;
                }
            }
            // `Box<str>`: rustc's boxed string, the block's address beside its
            // length in bytes. `str` is unsized and never a value of its own, so it
            // is read here rather than through `ty_of`, which refuses a bare `str`
            // wherever a value would have to sit — a `Box` is the one place it may.
            if matches!(args[0], TySrc::Str) {
                return Some(Ty::BoxStr);
            }
            let Some(pointee) = ty_of(store, res, module, &args[0], scope, what, span, diags) else {
                return None;
            };
            // A `Box` of a type with no size is rustc's box of an unsized type:
            // the block's address beside the pointee's length, which is its own
            // variant rather than a `Ty::Box` — every path that loads, stores or
            // releases one takes two words where the thin box takes one.
            if let Ty::Adt(def) = pointee {
                if is_box_of_unsized(store, res, def) {
                    return Some(store.intern_box_unsized(Ty::Adt(def)));
                }
            }
            // A `Box` of a slice is its own type rather than a `Box` of the two-word
            // `&[T]` value this build spells a written slice with: the box owns the
            // block and the slice borrows one, and rustc's `Box<[T]>` is the
            // block's address beside its length. `Ty::BoxSlice` carries the element
            // so that `size_of` answers 16 without a pointee-table lookup.
            if let Ty::Slice { elem, .. } = pointee {
                return Some(store.intern_box_slice(elem));
            }
            let pointee = match pointee {
                // A box of an *open application* — `Box<T::Buffer>`, a projection
                // this build cannot name a layout through — is refused by name.
                // A box of the bare parameter is not: `Box<T>` is one address
                // whatever `T` turns out to be, so the pointee row carries the
                // parameter and `subst_shape` rewrites it at each instantiation.
                Ty::App(_) | Ty::AppRef { .. } | Ty::ParamRef { .. } | Ty::GenRef { .. } => {
                    refusal(diags, span, "a `Box` whose pointee is a generic argument (`Box<T>`)");
                    return None;
                }
                // There is no storage for a pointer to nothing: `Box<()>` would
                // allocate zero bytes and deref to a value that has no bytes, and so
                // would a box of a zero-sized struct.
                Ty::Unit => {
                    refusal(diags, span, "a `Box` of `()`");
                    return None;
                }
                // A zero-sized struct is not `()`: its box is an aligned address
                // with nothing behind it, which the codegen emits without an
                // allocation (see `Rvalue::Heap`'s zero-sized arm).
                other => other,
            };
            Some(store.intern_box(pointee))
        }
        TySrc::App { name, args } => {
            // `__ptr<T>` is the storage a standard library smart pointer holds: the
            // address of a heap block. It is spelled only by the prelude this
            // compiler compiles into every crate (`busty_driver::prelude`), and it
            // exists because the language has no other way to name a pointer to a
            // scalar, which is what `Arc<u64>` needs.
            if name == "__ptr" {
                let [target] = args.as_slice() else {
                    diags.error(
                        Code::GENERIC_ARGS,
                        span,
                        format!("wrong number of type arguments for `__ptr`: expected 1, found {}", args.len()),
                    );
                    return None;
                };
                let target = ty_of(store, res, module, target, scope, what, span, diags)?;
                return Some(Ty::Ptr(store.intern_pointee(target)));
            }
            if scope.params.iter().any(|param| &param.name == name) {
                refusal(diags, span, &format!("applying a type parameter to arguments (`{name}<…>`)"));
                return None;
            }
            // `Result<T, E>` is the prelude's enum, which rustc's prelude brings
            // into every crate's scope. A crate that declares its own `Result`
            // shadows it, as it shadows any prelude name.
            if name == "Result" && res.lookup_type(store, module, name).is_none() {
                if args.len() != 2 {
                    diags.error(
                        Code::GENERIC_ARGS,
                        span,
                        format!("wrong number of type arguments for `Result`: expected 2, found {}", args.len()),
                    );
                    return None;
                }
                let def = shipped_result(store, res, module, span)?;
                let mut concrete = Vec::with_capacity(2);
                for arg in args {
                    concrete.push(ty_of(store, res, module, arg, scope, what, span, diags)?);
                }
                return Some(Ty::Adt(res.instantiate(store, def, &concrete)?));
            }
            // `Option<T>` is built in: the tag-and-payload shape `Vec::pop`
            // already returns, now nameable and constructible. A name the crate
            // bound with a `use` of the shipped enum is the same type (see the
            // resolved-def branch below): there is one `Option` here.
            if name == "Option" && res.lookup_type(store, module, name).is_none() {
                return option_ty(store, res, module, args, scope, what, span, diags);
            }
            // `Vec<T>` is built in, beside the array and the slice, and a crate
            // declaring its own `Vec` shadows it the way it shadows a prelude name.
            if name == "Vec" && res.lookup_type(store, module, name).is_none() {
                if args.len() != 1 {
                    diags.error(
                        Code::GENERIC_ARGS,
                        span,
                        format!("wrong number of type arguments for `Vec`: expected 1, found {}", args.len()),
                    );
                    return None;
                }
                let inner = ty_of(store, res, module, &args[0], scope, what, span, diags)?;
                return match ElemTy::of(store, inner) {
                    Some(elem) => Some(Ty::Vec { elem }),
                    None => {
                        refusal(
                            diags,
                            span,
                            &format!("a vector of `{}` (an element here is {}, and `{}` is not)", res.ty_name(inner), ELEMENT_ROWS, res.ty_name(inner)),
                        );
                        None
                    }
                };
            }
            // A qualified name applied to arguments (`std::io::Result<()>`) is
            // resolved by its path from the module the item is declared in; a bare
            // name from the module's own type namespace.
            let resolved = if name.contains("::") {
                let segments: Vec<String> = name.split("::").map(str::to_owned).collect();
                match res.item_path(store, module, &segments, false, Namespace::Type, span) {
                    Ok(def) => Some(def),
                    Err(error) => {
                        diags.error(error.code, span, format!("{}: {what}", error.message));
                        return None;
                    }
                }
            } else {
                res.lookup_type(store, module, name)
            };
            let Some(def) = resolved else {
                diags.error(Code::TYPE_NOT_FOUND, span, format!("cannot find type `{name}` in this scope: {what}"));
                return None;
            };
            if store.defs.get(def as usize).map(|row| row.kind) == Some(def_kind::ALIAS) {
                // `Alias<A, B>`: resolve the arguments in the caller's scope, then
                // substitute them into the alias's template.
                let mut concrete = Vec::with_capacity(args.len());
                for arg in args {
                    concrete.push(ty_of(store, res, module, arg, scope, what, span, diags)?);
                }
                return expand_alias(store, res, def, &concrete, name, span, diags);
            }
            // The name resolved to the shipped `Option` — an import of it, or a
            // qualified path such as `std::option::Option<T>`. The type it names
            // is the one `Some`/`None` build, not a second enum with the same
            // name.
            if res.is_option_def(def) {
                return option_ty(store, res, module, args, scope, what, span, diags);
            }
            if !matches!(store.defs.get(def as usize).map(|row| row.kind), Some(def_kind::STRUCT | def_kind::UNION | def_kind::ENUM)) {
                refusal(diags, span, &format!("`{name}` applied to type arguments (it is not a struct, a union or an enum)"));
                return None;
            }
            let expected = res.params(def).len();
            // A trailing parameter the declaration gives a default may be omitted:
            // `Set<u8>` names the `Set<u8, Mark>` the declaration's `S = Mark` does.
            // A position with no default is still `E0107`, so a type that declares
            // its parameters without one keeps refusing the short spelling.
            let slots = res.params(def).to_vec();
            let defaulted = res.defaulted_slots(def);
            if args.len() > expected || args.len() + defaulted < expected {
                diags.error(
                    Code::GENERIC_ARGS,
                    span,
                    format!(
                        "wrong number of type arguments for `{name}`: expected {expected}, found {}",
                        args.len()
                    ),
                );
                return None;
            }
            let mut concrete = Vec::with_capacity(expected);
            for (arg, slot) in args.iter().zip(&slots) {
                concrete.push(arg_of(store, res, module, arg, slot, name, scope, what, span, diags)?);
            }
            res.fill_defaults(store, def, &mut concrete);
            if concrete.len() != expected {
                diags.error(
                    Code::GENERIC_ARGS,
                    span,
                    format!(
                        "wrong number of type arguments for `{name}`: expected {expected}, found {}",
                        args.len()
                    ),
                );
                return None;
            }
            res.finish_application(store, def, &concrete, span, diags)
        }
        // `&str` is a value of two words — a pointer and a length — and not a
        // reference to a sized pointee, so it is its own type. A `&mut str` is
        // refused: nothing here can write one.
        // `&dyn Trait` / `&mut dyn Trait`: a trait object borrowed, which is the
        // only way an unsized type can be named. The pointee's size is the
        // vtable's business, so nothing here has to know it.
        TySrc::Ref { mutable, of } if matches!(of.as_ref(), TySrc::Dyn { .. }) => {
            let TySrc::Dyn { path, bounds } = of.as_ref() else { unreachable!("guarded above") };
            let (def, markers) = dyn_object(store, res, module, path, bounds, what, span, diags)?;
            Some(Ty::Dyn { def, mutable: *mutable, owned: false, markers })
        }
        TySrc::Ref { mutable: false, of } if matches!(of.as_ref(), TySrc::Str) => {
            Some(Ty::Str)
        }
        // `&mut str`: the two words `&str` is, with the right to write them. It is
        // the shape `DerefMut` on a `String` answers, so a program that changes a
        // string's bytes in place spells it here rather than being refused.
        TySrc::Ref { mutable: true, of } if matches!(of.as_ref(), TySrc::Str) => Some(Ty::StrMut),
        TySrc::Ref { mutable, of } => match ty_of(store, res, module, of, scope, what, span, diags) {
            Some(Ty::Adt(def)) => Some(Ty::Ref { def, mutable: *mutable }),
            Some(Ty::Param(index)) => Some(Ty::ParamRef { index, mutable: *mutable }),
            // `&mut Self::Buffer`: the reference its binding names is what the
            // instantiation makes of it, so the projection is carried, not refused.
            Some(Ty::Assoc(assoc)) => Some(Ty::AssocRef { assoc, mutable: *mutable }),
            // Every other pointee is the reference `referenced` names — the one
            // recursive answer a written `&T`, a place borrow and a `&T`
            // substitution share, so `&&str` is a thin pointer to the two-word pair
            // and not the pair itself. A scalar is a `PrimRef`, a container a
            // `RefTo`, and a pointee that is itself a reference is a pointer to the
            // value.
            Some(other) => match referenced(store, other, *mutable) {
                // An associated type bound to the unsized `str` (`impl Deref for
                // Name { type Target = str; }`) reads back as `Ty::Str`, this build's
                // two-word text value, so `&Self::Target` is that same `&str` and not
                // a pointer to it. The pointee is a written reference only when it
                // spells one (`&&str`), and then `referenced` has already made it a
                // thin pointer to the pair.
                Some(_) if other == Ty::Str && !matches!(of.as_ref(), TySrc::Ref { .. }) => Some(match *mutable {
                    true => Ty::StrMut,
                    false => Ty::Str,
                }),
                Some(reference) => Some(reference),
                None => {
                    refusal(
                        diags,
                        span,
                        &format!("a reference to `{}` (a reference here is to a struct, an enum, a number or a container)", res.ty_name(other)),
                    );
                    None
                }
            },
            None => None,
        },
        TySrc::Ptr { mutable, of } => match ty_of(store, res, module, of, scope, what, span, diags) {
            // A fat pointer: `*const [T]` is the slice's own pair of words and
            // `*const str` the string's — the pointee's type is the pointer's.
            Some(Ty::Slice { elem, .. }) => Some(Ty::Slice { elem, mutable: *mutable }),
            Some(Ty::Str) => Some(Ty::Str),
            // A pointer to an array is thin, its pointee the array itself.
            Some(array @ Ty::Array { .. }) => Some(Ty::Ptr(store.intern_pointee(array))),
            // A pointer to `()`: one word whose pointee has no byte to read. It is
            // the type a function's address is stored in (memchr's `type Fn =
            // *mut ();`), and every operation on it is a pointer's.
            Some(Ty::Unit) => Some(Ty::RawPtr { elem: ElemTy::Unit, mutable: *mutable }),
            // A declaration may name a parameter: `fn peek<T>(p: *const T)` is a
            // pointer whose pointee the instantiation supplies, and both
            // substitutions now walk an `ElemTy`, so what reaches a body at a call is
            // the settled pointee. An element inference has not settled is a
            // different question — nothing supplies it — and stays refused.
            Some(other) => match ElemTy::of(store, other) {
                Some(elem) if !matches!(elem, ElemTy::IntVar(_) | ElemTy::FloatVar(_)) && !elem.owns_a_block() => {
                    Some(Ty::RawPtr { elem, mutable: *mutable })
                }
                _ => {
                    refusal(
                        diags,
                        span,
                        &format!("a raw pointer to `{}` (a raw pointer here is to a number, a bool, a struct or an enum)", res.ty_name(other)),
                    );
                    None
                }
            },
            None => None,
        },
        // A constant is not a type: `let x: 3` is rustc's `E0573`, and the one
        // place a constant is written — an argument slot a const parameter named —
        // is read before this match, not here.
        TySrc::Const(value) => {
            refusal(diags, span, &format!("a constant written where a type is expected (`{value}`; {what})"));
            None
        }
        TySrc::ConstExpr(expr) => {
            refusal(diags, span, &format!("a constant written where a type is expected (`{}`; {what})", expr.spelling()));
            None
        }
        TySrc::ConstParam(name) => {
            refusal(diags, span, &format!("the const parameter `{name}` used where a type is expected: {what}"));
            None
        }
        TySrc::Array { elem, len } => {
            let inner = ty_of(store, res, module, elem, scope, what, span, diags)?;
            let Some(len) = array_len(store, res, module, scope, len, what, span, diags) else { return None };
            // A type that is not an element (an array of arrays, a reference, a
            // generic parameter) is refused by name: `Ty` carries an element
            // without indirection, and a shape it cannot hold is a shape this build
            // does not lay out.
            // A refusal here has to fail the type as well as name it: this pass
            // resolves a field with a scratch diagnostic list, and a diagnostic
            // that came with a type is dropped when the type itself resolved.
            // The length alone is not the measure: `[P; 2]` where `P` holds a
            // 40000-element array is 80000 elements to the backend, one node per
            // element of the type it lays out.
            let elements = match len {
                ArrayLength::Value(len) => len,
                // A length the instantiation supplies has no number to measure: the
                // bound is checked on each instantiation, where the value is known.
                ArrayLength::Param(_) => 0,
            };
            let elements = elements.saturating_mul(aggregate_elements(res, inner).max(1));
            if elements > busty_store::MAX_ARRAY_LEN {
                refusal(
                    diags,
                    span,
                    &format!(
                        "an array holding {} elements in total (more than the {} this backend lays out)",
                        elements,
                        busty_store::MAX_ARRAY_LEN
                    ),
                );
                return None;
            }
            match ElemTy::of(store, inner) {
                // A zero-sized element has no byte to lay out — `[3 x void]` is not
                // a type any backend accepts — so it is refused rather than reaching
                // codegen as one.
                Some(ElemTy::Adt(def)) if res.layout(def).is_some_and(|layout| layout.is_zst()) => {
                    refusal(diags, span, &format!("an array of the zero-sized type `{}`", res.ty_name(inner)));
                    None
                }
                Some(elem) => Some(match len {
                    ArrayLength::Value(len) => Ty::Array { elem, len },
                    ArrayLength::Param(param) => Ty::ArrayParam { elem, param },
                }),
                None => {
                    refusal(diags, span, &format!("an array of `{}` (an element here is {}, and `{}` is not)", res.ty_name(inner), ELEMENT_ROWS, res.ty_name(inner)));
                    None
                }
            }
        }
        // A bare `[T]` is read as the slice's pair here because the two are one
        // shape; the positions that need a size refuse it from the written type,
        // which is the only place that knows the `&` was left off.
        TySrc::Slice { mutable, of, .. } => {
            let inner = ty_of(store, res, module, of, scope, what, span, diags)?;
            match ElemTy::of(store, inner) {
                Some(ElemTy::Adt(def)) if res.layout(def).is_some_and(|layout| layout.is_zst()) => {
                    refusal(diags, span, &format!("a slice of the zero-sized type `{}`", res.ty_name(inner)));
                    None
                }
                Some(elem) => Some(Ty::Slice { elem, mutable: *mutable }),
                None => {
                    refusal(diags, span, &format!("a slice of `{}` (an element here is {}, and `{}` is not)", res.ty_name(inner), ELEMENT_ROWS, res.ty_name(inner)));
                    None
                }
            }
        }
        TySrc::Fn { unsafety, params, ret } => {
            let mut sig = FnSig { unsafety: *unsafety, params: Vec::with_capacity(params.len()), ret: Ty::Unit };
            for param in params {
                sig.params.push(ty_of(store, res, module, param, scope, what, span, diags)?);
            }
            sig.ret = ty_of(store, res, module, ret, scope, what, span, diags)?;
            Some(Ty::FnPtr(store.intern_fn_ptr(sig)))
        }
        // `dyn Trait` on a value of its own is unsized: there is no storage a value
        // could sit in, which is rustc's `E0277` for `fn f(x: dyn T)`. It is
        // nameable behind `&`, `&mut` or `Box` and as a type alias's right-hand
        // side — the alias is read by `register` below, which is the one place an
        // object type with no value behind it is allowed.
        TySrc::Dyn { path, bounds } => {
            diags.error(
                Code::TRAIT_NOT_IMPLEMENTED,
                span,
                format!(
                    "the size for values of type `{}` cannot be known at compilation time: {what} is a trait object by value, and one is only nameable behind `&`, `&mut` or `Box`",
                    dyn_spelling(path, bounds)
                ),
            );
            None
        }
        TySrc::Unsupported(text) => {
            diags.error(
                Code::UNSUPPORTED,
                span,
                format!("{what} is {text}, and that type is not implemented in this build"),
            );
            None
        }
        // `impl Trait` reaches here from every position but a function's
        // return type (registration reads that one itself, below): rustc
        // refuses it in a field, a `let` and an alias alike, by name.
        TySrc::ImplTrait { .. } => {
            diags.error(
                Code::UNSUPPORTED,
                span,
                format!("{what} is the type `impl Trait`, which only a function's return type may name in this build"),
            );
            None
        }
    }
}

/// The `Result` a crate's prelude brings into scope.
///
/// rustc's prelude re-exports `std::result::Result`, so a program writes `Result`
/// without importing it. This build has no re-export of a name, so the fallback is
/// made here instead: the name is resolved through the path the shipped `std`
/// declares, which is the same def `use std::result::Result;` names. A crate
/// compiled without that splice — a unit test building a tree by hand — has none,
/// and the walk fails through to the caller's own diagnostic.
fn shipped_result(store: &Store, res: &Resolution, module: ModuleId, span: Span) -> Option<DefId> {
    let path: Vec<String> = ["std", "result", "Result"].iter().map(|name| (*name).to_owned()).collect();
    res.item_path(store, module, &path, false, Namespace::Type, span).ok()
}

/// The type of `&arg` / `&mut arg` — the one answer every borrow spells, whether
/// it is a `&T` parameter instantiated at `T = arg`, a written annotation, or a
/// place borrow in a body.
///
/// It recurses over the *pointee*, because a reference to a reference is a
/// pointer to a value whose own type is a reference. `&(&str)` names a thin word
/// whose deref reads the two-word pair back whole, never the pair itself: the
/// old answer, `Ty::Str`, made `&&str` and `&str` the same type, so a generic
/// `&T` bound `T = &str` and passed a one-word borrow to a two-word parameter —
/// a length read out of the neighbouring stack word. `[T]`, `dyn Trait` and a
/// type parameter reach the same arm for the same reason. `()` is a *sized* type
/// with no bytes, so a reference to one is a word like any other thin reference:
/// it is never loaded from and never stored to, and the backend hands out the
/// type's own alignment as the dangling constant. That is the instantiation
/// `Ref<'_, ()>` reduces to. `None` is reserved for an argument with no value to
/// point at at all — `!`, which nothing inhabits.
pub fn referenced(store: &mut Store, arg: Ty, mutable: bool) -> Option<Ty> {
    Some(match arg {
        Ty::Adt(def) => Ty::Ref { def, mutable },
        Ty::App(id) => Ty::AppRef { app: id, mutable },
        Ty::Param(index) => Ty::ParamRef { index, mutable },
        Ty::Assoc(index) => Ty::AssocRef { assoc: index, mutable },
        // `str`, `[T]` and `dyn Trait` are unsized: the reference to one is the
        // fat pair that already stands for it. `str` is the one with a type of its
        // own to distinguish it (`Ty::StrPointee`), so `&str` is the pair and which
        // of the two it is comes from the `&` this parameter was written with.
        Ty::StrPointee => match mutable {
            true => Ty::StrMut,
            false => Ty::Str,
        },
        // A slice and a trait object have no unsized spelling of their own in this
        // build — `Ty::Slice` *is* `&[T]` and `Ty::Dyn` *is* `&dyn` — so `&T` at
        // one is that same fat pair, not a thin word over it. This is the reading
        // `impl Borrow<[u8]> for Vec<u8>` needs: its `&Borrowed` at
        // `Borrowed = [u8]` is the slice the body's `&self[..]` already is.
        Ty::Slice { elem, .. } => Ty::Slice { elem, mutable },
        Ty::Dyn { def, owned: false, markers, .. } => Ty::Dyn { def, mutable, owned: false, markers },
        // The object *type* itself — `type Target = dyn Trait;` — and the
        // reference to it is the same fat pair a written `&dyn Trait` is.
        Ty::DynPointee { def, markers } => Ty::Dyn { def, mutable, owned: false, markers },
        // A unit value is sized and has no bytes, which is the same shape a
        // zero-sized struct has: the reference is one word over a pointee row the
        // backend sizes as a pointer and never addresses. It is the answer a `&U`
        // parameter instantiated at `U = ()` reads back — `Ref<'_, ()>` is that
        // instantiation — and the answer a written `&()`, a place borrow of a
        // unit local and a `&()` temporary each ask for.
        Ty::Unit => Ty::RefTo { pointee: store.intern_pointee(Ty::Unit), mutable },
        Ty::Never => return None,
        // Everything here is a sized value that is *itself* a reference or an
        // address: `&str`, `&mut str`, a raw pointer, a `Box`, another `RefTo`, or
        // a `&T` at a type parameter. `&` of one is a thin word naming where that
        // value lives, and the `RefTo` row's pointee is the value's own type, so a
        // deref reads it back whole. `&(&str)` is a pointer to the two-word pair —
        // the bug this replaces read it as the pair.
        Ty::Str
        | Ty::StrMut
        | Ty::Ref { .. }
        | Ty::PrimRef { .. }
        | Ty::RefTo { .. }
        | Ty::OptRef { .. }
        | Ty::RawPtr { .. }
        | Ty::Ptr(_)
        | Ty::Box(_)
        | Ty::BoxSlice { .. }
        | Ty::Dyn { owned: true, .. }
        | Ty::FnPtr(_)
        | Ty::FnItem(_)
        | Ty::Closure(_) => Ty::RefTo { pointee: store.intern_pointee(arg), mutable },
        // A scalar, a tuple or any other value carried inline points at its own
        // storage: a `&(A, B)` dereferences the whole tuple back, so it is a
        // `PrimRef` as it always was. What is *not* one is an element that is
        // itself a reference (`str`, `[u8]` — two words whose first word is the
        // data pointer, not the value) or that owns a block (`String`, `Vec`):
        // those are a pointer to the value, the `RefTo` row below, so a deref
        // reads the value and not the word it happens to start with.
        other => match ElemTy::of(store, other) {
            Some(elem) if !elem.owns_a_block() && !matches!(elem, ElemTy::Str | ElemTy::Bytes) => {
                Ty::PrimRef { elem, mutable }
            }
            _ => Ty::RefTo { pointee: store.intern_pointee(other), mutable },
        },
    })
}

pub fn report_instantiation_failure(
    store: &Store,
    res: &mut Resolution,
    template: DefId,
    args: &[Ty],
    span: Span,
    diags: &mut Diags,
) {
    // One instantiation failure is one diagnostic: the same failing instantiation
    // is reached from a call and from the argument that made it, and both would
    // otherwise print the same recursion twice.
    if res.reported_instantiation == Some(template) {
        return;
    }
    res.reported_instantiation = Some(template);
    if let Some(stuck) = res.stuck_projection.take() {
// Unreachable from a program, and kept as a guard. Every route to a
// projection that survives substitution either fails the template's bound
// first — `Holder<u64>` with no `Sealed` impl is `E0277` at the
// instantiation — or has an impl that binds the name, which settles it.
// A corpus row asserting this sentence would need a program that satisfies
// the bound without binding the projection, and there is none; the guard is
// what makes that a refusal rather than a size read from an open type.
        let name = res.adt_name(stuck).map(str::to_owned).unwrap_or_else(|| "this type".to_owned());
        diags.error(
            Code::UNSUPPORTED,
            span,
            format!(
                "an instantiation of `{name}` whose field is an associated type nothing binds: its layout is only known once the projection is settled, and this build refuses rather than read an open type as its width"
            ),
        );
        return;
    }
    if let Some(inner) = res.infinite {
        let name = res.adt_name(inner).map(str::to_owned).unwrap_or_else(|| {
            store.get_str(store.defs.get(inner as usize).map(|row| row.name).unwrap_or(0)).unwrap_or("this type").to_owned()
        });
        diags.error(
            Code::RECURSIVE_TYPE,
            span,
            format!(
                "recursive type `{name}` has infinite size: it contains `{name}` by value, and this build has no indirection to size it"
            ),
        );
        return;
    }
    if res.recursion_limit && res.recursing.is_none() {
        diags.error(
            Code::INSTANTIATION_LIMIT,
            span,
            format!(
                "reached the instantiation depth limit: this body's chain is {INSTANTIATION_DEPTH_LIMIT} instantiations deep, and no program this build has seen nests that far"
            ),
        );
        return;
    }
    if res.recursion_limit {
        let repeating = res.recursing.unwrap_or(template);
        diags.error(
            Code::INSTANTIATION_LIMIT,
            span,
            format!(
                "reached the recursion limit while instantiating `{}`: a generic item that asks for a new instantiation of itself at every step has no last one (this build's limit is {INSTANTIATION_REPEAT_LIMIT} instantiations of one item in a chain)",
                store.get_str(store.defs.get(repeating as usize).map(|row| row.name).unwrap_or(0)).unwrap_or("a generic item")
            ),
        );
        return;
    }
    // Name the template. `adt_name` knows a struct or an enum the crate declares;
    // a prelude generic is a def like any other and carries its name in the store,
    // so a reader gets `MaybeUninit` rather than "a generic item".
    let named = match res.adt_name(template) {
        Some(name) => name.to_owned(),
        None => store
            .defs
            .get(template as usize)
            .and_then(|row| store.get_str(row.name))
            .map(str::to_owned)
            .unwrap_or_else(|| "a generic item".to_owned()),
    };
    // A declaration whose *field* names a type this build cannot form — `struct
    // Wrap<T> { inner: Vec<T> }` at `Wrap<&dyn E>`, or the shipped
    // `vec::IntoIter<&dyn E>` — is a construct missing from the language, not an
    // invariant this build broke, so it is answered under the code for a surface
    // this build does not have. The declaration's own field walk is the one caller
    // that can name the field the program wrote, and it says so itself; every
    // other position is refused here, at the type it wrote.
    //
    // The kind is read through the *origin* of the def: `instantiate` mints a clone
    // per argument list and the clone's own row is an instance rather than a
    // `struct`, which is what made the internal code below reachable for every
    // generic wrapper around a container of an element this build cannot lay out
    // (`struct Wrap<T> { inner: Vec<T> }` at `Wrap<&dyn E>`) — a shape any crate can
    // write, not only one this build ships.
    let origin = res.instance(template).map(|row| row.template).unwrap_or(template);
    let unlaid = res.unlaid_field.take().filter(|(unlaid, _)| *unlaid == template).is_some();
    let declared_without_layout = match store.defs.get(origin as usize).map(|row| row.kind) {
        Some(busty_store::def_kind::STRUCT)
        | Some(busty_store::def_kind::UNION)
        | Some(busty_store::def_kind::ENUM) => res.adt(template).is_none(),
        _ => false,
    };
    if std::env::var("BUSTY_DEBUG_INST").is_ok() {
        eprintln!("[dbg] template={template} origin={origin} kind={:?} adt={} isinst={} settled={}", store.defs.get(origin as usize).map(|r| r.kind), res.adt(template).is_some(), res.instance(template).is_some(), res.instantiation_settled);
    }
    if declared_without_layout || unlaid {
        // A type whose declaration has no layout is a construct this build does
        // not have, and the sentence is about the type the program wrote. Reporting
        // it as silence instead is what made a written type answer `BUSTY001` one
        // phase later: `ty_of` returned `None` with nothing said, so a signature
        // was never registered (`registration and lowering disagree`) and a body
        // was dropped with no diagnostic at all.
        //
        // Two callers keep this quiet, and neither is a defect. A declaration's own
        // field walk names the field the program wrote, which is the better
        // sentence. And before the field/alias fixpoint has settled, an
        // instantiation can be missing its layout because the alias it names is
        // read after the struct that uses it — `type Bytes = Bag<u8>` where `Bag`'s
        // field is another alias — which is ordering rather than a program this
        // build cannot form; `instantiation_settled` is exactly that line.
        if res.in_layout_walk || !res.instantiation_settled {
            return;
        }
        let written = match res.adt_name(origin) {
            Some(_) => res.adt_name_given(origin, args),
            None => named.clone(),
        };
        diags.error(
            Code::UNSUPPORTED,
            span,
            format!("`{written}` has no layout in this build: a field of its declaration names a type this build cannot lay out"),
        );
        return;
    }
    diags.error(
        Code::NOT_BUILT,
        span,
        format!("the instantiation of `{named}` could not be built: the definition is not a function or a type this build instantiates"),
    );
}

/// The elements an aggregate lays out: every array in its fields, and every array
/// in the fields of an aggregate it holds by value. `llc` builds one node per
/// element of the whole type, so the bound that keeps a single array walkable has
/// to be measured over the aggregate as well — two `[T; 40000]` fields are 80000
/// elements to the backend however separately they were written.
fn aggregate_elements(res: &Resolution, ty: Ty) -> u64 {
    match ty {
        Ty::Array { elem, len } => {
            let inline = elem.inline_ty().unwrap_or(Ty::Unit);
            len.saturating_mul(aggregate_elements(res, inline).max(1))
        }
        Ty::Adt(def) => res
            .adts
            .iter()
            .find(|(id, _)| *id == def)
            .map(|(_, adt)| {
                adt.variants
                    .iter()
                    .flat_map(|variant| variant.fields.iter())
                    .map(|field| aggregate_elements(res, field.ty))
                    .sum::<u64>()
            })
            .unwrap_or(0),
        _ => 0,
    }
}

/// The alignment `#[repr(align(N))]` asks for, or 0 for the natural one.
///
/// The argument arrives as token text (`C, align(16)`), the same spelling the
/// attribute check reads, and a struct with no `align` in its `repr` lays out
/// exactly as it did before: its fields decide the alignment.
/// Every `repr` attribute on the item is read, not the first: `#[repr(C)]` and
/// `#[repr(align(16))]` on separate lines is what `libc` writes, and `Attrs::get`
/// answers only the first of a path, so a lookup keyed on it would drop the
/// alignment without a word.
/// Whether a `#[repr(transparent)]` is even a candidate on this shape: rustc
/// accepts it on a struct and (for one variant) an enum, and refuses it elsewhere
/// before any layout question arises.
fn shape_may_be_transparent(shape: Shape) -> bool {
    matches!(shape, Shape::Struct { .. })
}

/// Whether `#[repr]` asks for transparency. Read from the same text `repr_align`
/// reads: one `repr` may carry both (`#[repr(C, transparent)]` is not legal, but
/// `#[repr(transparent)] #[repr(align(16))]` is, and libc writes it that way).
fn repr_transparent(attrs: &busty_syntax::Attrs) -> bool {
    attrs
        .list
        .iter()
        .filter(|attr| attr.path == "repr")
        .flat_map(|attr| attr.args.split(','))
        .any(|term| term.trim() == "transparent")
}

/// Whether `#[repr(C)]` asks for declaration order, read the same way
/// [`repr_transparent`] reads transparency.
fn repr_c(attrs: &busty_syntax::Attrs) -> bool {
    attrs
        .list
        .iter()
        .filter(|attr| attr.path == "repr")
        .flat_map(|attr| attr.args.split(','))
        .any(|term| term.trim() == "C")
}

fn repr_align(attrs: &busty_syntax::Attrs) -> u64 {
    let mut align = 0;
    for attr in &attrs.list {
        if attr.path != "repr" {
            continue;
        }
        for term in attr.args.split(',') {
            let Some(rest) = term.trim().strip_prefix("align") else { continue };
            let Some(inner) = rest.trim().strip_prefix('(').and_then(|rest| rest.strip_suffix(')')) else { continue };
            // rustc refuses an `align(0)` and a non-power-of-two; `classify`
            // refuses those by name, so a number that reaches here is a legal one.
            // The *last* one wins, which is rustc's rule for a repeated `align`:
            // `#[repr(align(16))] #[repr(align(32))]` is 32-aligned there.
            if let Ok(n) = inner.trim().parse::<u64>() {
                align = n;
            }
        }
    }
    align
}

/// Retry the structs whose fields were waiting, without reporting anything.
///
/// The two fixpoints wait on each other in both directions: `type A2 = Foo<u8>`
/// needs `Foo`'s fields substituted, and `Foo`'s field may name an alias that is
/// itself still waiting. This runs one round of each so the caller can alternate
/// them until neither moves; a field that still fails here is retried where the
/// diagnostics are owed (the deferred pass after the impls, and the one after the
/// constants).
fn retry_adt_fields<'a, 'p>(
    store: &mut Store,
    res: &mut Resolution,
    pending: Vec<(DefId, &'a PendingItem<'p>, ModuleId)>,
) -> (Vec<(DefId, &'a PendingItem<'p>, ModuleId)>, bool) {
    let mut left: Vec<(DefId, &'a PendingItem, ModuleId)> = Vec::new();
    let mut moved = false;
    for (def, item, module) in pending {
        let params = res.params(def).to_vec();
        let scope = Scope::plain(&params, None);
        let mut scratch = Diags::new();
        res.building.push(def);
        let resolved = resolve_adt(store, res, module, item, &scope, &mut scratch);
        res.building.pop();
        match resolved {
            Some(adt_def) if !scratch.has_errors() => {
                res.adts.push(def, adt_def);
                moved = true;
            }
            _ => left.push((def, item, module)),
        }
    }
    (left, moved)
}

/// Resolve a batch of type aliases to a fixpoint, returning the ones that never
/// settled.
///
/// A right-hand side that fails with a diagnostic of its own has failed for good
/// and is reported once. One that fails silently is waiting for a name this pass
/// has not built yet, and is returned rather than refused: an alias may name an
/// instantiation of a struct whose own *fields* name an alias, so the two
/// fixpoints wait on each other — `type A2 = Foo<u8>` needs `Foo`'s fields
/// substituted, and `Foo`'s field is `Alias<T>`. The caller runs the struct pass's
/// retry between two calls to this one, and what is still waiting then is a cycle.
fn resolve_alias_rows<'a>(
    store: &mut Store,
    res: &mut Resolution,
    alias_pending: Vec<(DefId, &'a TypeAliasTree, ModuleId)>,
    diags: &mut Diags,
) -> Vec<(DefId, &'a TypeAliasTree, ModuleId)> {
    let mut alias_pending = alias_pending;
    while !alias_pending.is_empty() {
        let mut next: Vec<(DefId, &'a TypeAliasTree, ModuleId)> = Vec::new();
        let mut resolved_any = false;
        for (def, tree, module) in alias_pending {
            let params = res.params(def).to_vec();
            let scope = Scope::plain(&params, None).owned(res.nested.get(&def).copied()).within(res.block_scoped.get(&def).copied());
            let span = store
                .defs
                .get(def as usize)
                .map(|row| Span::new(row.file, row.span_lo, 0))
                .unwrap_or(Span::DUMMY);
            // `type Target = dyn StdError + Send + Sync;` names the unsized object
            // type itself: one of the three positions an object may sit with no
            // value behind it.
            match object_type(store, res, module, &tree.rhs, "a type alias", span, diags) {
                Ok(Some(rhs)) => {
                    res.aliases.push(def, AliasDef { rhs });
                    resolved_any = true;
                    continue;
                }
                Ok(None) => {}
                Err(()) => continue,
            }
            let mut scratch = Diags::new();
            match ty_of(store, res, module, &tree.rhs, &scope, "a type alias", span, &mut scratch) {
                Some(rhs) => {
                    res.aliases.push(def, AliasDef { rhs });
                    resolved_any = true;
                }
                None if scratch.has_errors() => {
                    for diagnostic in scratch.items() {
                        diags.push(diagnostic.clone());
                    }
                }
                None => next.push((def, tree, module)),
            }
        }
        if next.is_empty() {
            return Vec::new();
        }
        if !resolved_any {
            return next;
        }
        alias_pending = next;
    }
    Vec::new()
}

/// Refuse the aliases a batch left waiting **that name one another** as a cycle.
///
/// A cycle is a definition that names itself, so the sentence is right only where
/// the right-hand side names another alias this batch could not build. An alias
/// whose right-hand side names an instantiation instead is the *second* report of
/// a refusal already given — `type A = Bad<u8>` over a struct whose field has no
/// type is `E0220` at the field, and a cycle claim there names a defect the
/// program does not have — so it stays silent: its own uses are refused by name,
/// exactly as an alias whose right-hand side was refused is.
fn report_alias_cycle(store: &Store, waiting: &[(DefId, &TypeAliasTree, ModuleId)], diags: &mut Diags) {
    for (def, tree, _) in waiting {
        let names_a_waiting_alias = match &tree.rhs {
            busty_syntax::TySrc::Named(name) => waiting.iter().any(|(_, other, _)| &other.name == name),
            busty_syntax::TySrc::Path(path) => path
                .last()
                .is_some_and(|last| waiting.iter().any(|(_, other, _)| &other.name == last)),
            _ => false,
        };
        if !names_a_waiting_alias {
            continue;
        }
        let span = store
            .defs
            .get(*def as usize)
            .map(|row| Span::new(row.file, row.span_lo, 0))
            .unwrap_or(Span::DUMMY);
        diags.error(
            Code::RECURSIVE_ALIAS,
            span,
            format!("cycle detected when expanding type alias `{}`: its definition names itself", tree.name),
        );
    }
}

/// The field groups of a declaration, each with the variant that owns it: `None`
/// for a struct or a union, whose fields belong to the type itself, and the
/// variant's name for an enum, because `ChainState::Buffered { rest }` is a field
/// no reader can find from the type alone.
fn adt_field_groups<'a>(item: &'a PendingItem<'a>) -> Vec<(Option<&'a str>, &'a [busty_syntax::FieldTree])> {
    match item {
        PendingItem::Struct(s) | PendingItem::Union(s) => vec![(None, s.fields.as_slice())],
        PendingItem::Enum(e) => e.variants.iter().map(|variant| (Some(variant.name.as_str()), variant.fields.as_slice())).collect(),
        _ => Vec::new(),
    }
}

/// One struct or enum, with its fields resolved.
fn resolve_adt(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    item: &PendingItem<'_>,
    scope: &Scope<'_>,
    diags: &mut Diags,
) -> Option<AdtDef> {
    match item {
        PendingItem::Fn(_) | PendingItem::Trait(_) | PendingItem::Const(_) | PendingItem::TypeAlias(_) => None,
        PendingItem::Struct(s) => {
            let fields = resolve_fields(store, res, module, &s.fields, scope, &format!("a field of `{}`", s.name), diags)?;
            let elements: u64 = fields.iter().map(|field| aggregate_elements(res, field.ty)).sum();
            if elements > busty_store::MAX_ARRAY_LEN {
                refusal(
                    diags,
                    s.name_span,
                    &format!(
                        "a struct whose arrays hold {} elements in total (more than the {} this backend lays out)",
                        elements,
                        busty_store::MAX_ARRAY_LEN
                    ),
                );
                return None;
            }
            Some(AdtDef {
                name: s.name.clone(),
                kind: AdtKind::Struct,
                transparent: repr_transparent(&s.attrs),
                // The one layout attribute this build already produced: `#[repr(C)]`
                // lays the fields out in declaration order, and rustc's default
                // representation, which reorders by alignment, must not touch it.
                c_order: repr_c(&s.attrs),
                variants: vec![VariantDef {
                    name: s.name.clone(),
                    fields,
                    tuple: s.style == FieldsStyle::Tuple,
                    named: s.style == FieldsStyle::Named,
                    value: 0,
                }],
                align: repr_align(&s.attrs),
            })
        }
        PendingItem::Union(s) => {
            let fields = resolve_fields(store, res, module, &s.fields, scope, &format!("a field of `{}`", s.name), diags)?;
            let elements: u64 = fields.iter().map(|field| aggregate_elements(res, field.ty)).sum();
            if elements > busty_store::MAX_ARRAY_LEN {
                refusal(
                    diags,
                    s.name_span,
                    &format!(
                        "a union whose arrays hold {} elements in total (more than the {} this backend lays out)",
                        elements,
                        busty_store::MAX_ARRAY_LEN
                    ),
                );
                return None;
            }
            Some(AdtDef {
                name: s.name.clone(),
                kind: AdtKind::Union,
                variants: vec![VariantDef {
                    name: s.name.clone(),
                    fields,
                    tuple: false,
                    named: true,
                    value: 0,
                }],
                // `#[repr(C)]` and `#[repr(transparent)]` say nothing a union
                // does not already mean — every field starts at offset 0 — and
                // no union is transparent: there is no "the one field with a
                // size" in a type whose fields are all at the same place.
                transparent: false,
                align: repr_align(&s.attrs),
                // `#[repr(C)]` on a union says nothing a union does not already
                // mean, and no union's layout is order-dependent.
                c_order: true,
            })
        }
        PendingItem::Enum(e) => {
            let mut variants: Vec<VariantDef> = Vec::with_capacity(e.variants.len());
            let mut duplicate = false;
            for variant in &e.variants {
                // The tag value is settled by `resolve_discriminants` once the
                // module's constants have their values — a discriminant may name
                // one, and this pass runs before they are read. Until then the
                // variant's position stands in, which is what an enum that writes
                // no discriminant gets anyway.
                let value = variants.len() as i128;
                if variants.iter().any(|seen: &VariantDef| seen.name == variant.name) {
                    diags.error(
                        Code::DUPLICATE_DEFINITION,
                        variant.name_span,
                        format!("the name `{}` is defined multiple times in enum `{}`", variant.name, e.name),
                    );
                    duplicate = true;
                    continue;
                }
                let mut fields = match resolve_fields(
                    store,
                    res,
                    module,
                    &variant.fields,
                    scope,
                    &format!("a field of `{}::{}`", e.name, variant.name),
                    diags,
                ) {
                    Some(fields) => fields,
                    None => return None,
                };
                // A variant's fields are public by construction: rustc forbids
                // visibility on them (`E0449`), so they are not private-by-default
                // the way a struct's fields are.
                for (field, tree) in fields.iter_mut().zip(variant.fields.iter()) {
                    if !matches!(tree.visibility, Vis::Private) {
                        diags.error(Code::VARIANT_FIELD_VIS, tree.span, "visibility qualifiers are not permitted here");
                        return None;
                    }
                    field.vis = FieldVis::Public;
                }
                variants.push(VariantDef {
                    name: variant.name.clone(),
                    fields,
                    tuple: variant.style == FieldsStyle::Tuple,
                    named: variant.style == FieldsStyle::Named,
                    value,
                });
            }
            if duplicate {
                return None;
            }
            // An enum's type is its tag beside every variant's payload, so the
            // aggregate's element count is the sum over all of them, not the
            // largest.
            let elements: u64 = variants
                .iter()
                .flat_map(|variant| variant.fields.iter())
                .map(|field| aggregate_elements(res, field.ty))
                .sum();
            if elements > busty_store::MAX_ARRAY_LEN {
                refusal(
                    diags,
                    e.name_span,
                    &format!(
                        "an enum whose arrays hold {} elements in total (more than the {} this backend lays out)",
                        elements,
                        busty_store::MAX_ARRAY_LEN
                    ),
                );
                return None;
            }
            Some(AdtDef {
                name: e.name.clone(),
                kind: AdtKind::Enum,
                variants,
                transparent: false,
                align: repr_align(&e.attrs),
                // A `#[repr(C)]` enum is refused where it is written, so every enum
                // that reaches here is rustc's default representation.
                c_order: false,
            })
        }
    }
}

fn resolve_fields(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    fields: &[busty_syntax::FieldTree],
    scope: &Scope<'_>,
    what: &str,
    diags: &mut Diags,
) -> Option<Vec<FieldDef>> {
    let mut resolved: Vec<FieldDef> = Vec::with_capacity(fields.len());
    for field in fields {
        // A visibility this build cannot express, and one that points outside the
        // crate, is refused where it is written — `pub(super)` at the crate root
        // has no parent to name.
        if !visibility_is_plain(res, &field.visibility, module, field.span, diags) {
            return None;
        }
        // A declaration's own field walk is the one caller that can name the
        // field the program wrote, so a type it cannot lay out is answered with
        // that field's sentence (`the type of field `b` of `W` has no layout in
        // this build`) rather than by the refusal for the type alone.
        let outer_walk = std::mem::replace(&mut res.in_layout_walk, true);
        let ty = ty_of(store, res, module, &field.ty, scope, &format!("{what} `{}`", field.describe()), field.span, diags);
        res.in_layout_walk = outer_walk;
        let Some(ty) = ty else { return None };
        // A field whose *written* type holds the shipped unsized type by value has
        // no place: rustc is `E0277` for `a: [CStr; 1]` and for `a: (CStr, u8)`,
        // and the same rule reaches one level down through a generic argument. A
        // field written as the unsized type itself is not this check's to answer:
        // `zero_sized_uses_are_plain` refuses it with the build's own message.
        if !matches!(field.ty, TySrc::Named(_) | TySrc::Path(_)) {
            if let Some(name) = written_type_holds_unsized(store, res, module, &field.ty, field.span) {
                diags.error(
                    Code::TRAIT_NOT_IMPLEMENTED,
                    field.span,
                    format!(
                        "the size for values of type `[i8]` cannot be known at compilation time: `{name}` is an unsized slice of `c_char`, and a field holds its value in place"
                    ),
                );
                return None;
            }
        }
        // A field whose type is an associated type has a layout only at an
        // instantiation, and this build reads a template's field types once:
        // `struct Holder<T: Sealed> { b: T::Buffer }` is a struct whose size depends
        // on the argument, which the layout computed here cannot express. Refused by
        // name, so a read of it is not an `E0609` on a program rustc accepts.
        // A reference field is accepted, and the lifetime that rustc wants written
        // there is erased with every other lifetime: `struct S<'a> { r: &'a T }` is
        // `struct S { r: &T }` here, and so is the un-annotated `struct S { r: &T }`
        // that rustc refuses with `E0106`. Nothing checks how long the referent
        // lives, which is the divergence the corpus README names: a reference field
        // is a borrowed pointer this build stores and reads like any other.
        //
        // A *slice* field is the same answer with one more word: `&'a [T]` is
        // `Ty::Slice`, a fat `{ptr, i64}` that `size_of` already measures at 16 and
        // whose length `sequence_parts` already reads from the second slot, exactly
        // as it does for the two-word `Ty::Str` a field has long accepted. It was
        // refused here with `E0106` on the claim that the length had nowhere to go;
        // `conformance/corpus/slice/field_slice.rs` is the shape that falsifies it
        // (`memchr`'s `enum Imp<'a> { Borrowed(&'a [u8]) }` is the same field).
        if field.name.is_some() && resolved.iter().any(|seen| seen.name == field.name) {
            diags.error(
                Code::DUPLICATE_FIELD_DECL,
                field.span,
                format!("field `{}` is already declared", field.describe()),
            );
            return None;
        }
        resolved.push(FieldDef { name: field.name.clone(), ty, span: field.span, vis: field_vis(&field.visibility) });
    }
    Some(resolved)
}

/// What a `Box` of a type with no size is refused with, wherever the shape is
/// written: the declaration of a field or a parameter (here) and a body's
/// annotation or `Box::new` (the checker). One string, because a wall is only a
/// wall where every path meets the same one.
pub const BOX_OF_UNSIZED: &str = "a `Box` of a type with no size (`Box<core::ffi::CStr>`): rustc's is a two-word pointer and this build's `Box<T>` is one word";

/// The element types a container here carries in a slot of its own row, spelled
/// for a refusal — one string, because a container's element list was restated in
/// a dozen messages and outgrew most of them: a `String`, a tuple, a `&str` and a
/// `Vec` are elements, and `Option<String>` is a payload, so a list naming four
/// kinds told a reader their working program was impossible.
pub const ELEMENT_ROWS: &str =
    "a number, a `bool`, a `char`, a `&str`, a `String`, a `&[u8]`, a tuple, a reference to a struct or an enum, a raw pointer, a struct, an enum, a `Vec` or an `Option`";

/// What an `Option`'s payload may be: the element rows above, plus the one-word
/// shapes an option carries beside its tag — a reference to a *sized* value (so
/// not to a slice or a `str`, which the payload holds whole), a raw pointer, and
/// a `Box<dyn Trait>`.
pub const PAYLOAD_ROWS: &str =
    "a number, a `bool`, a `char`, a `&str`, a `String`, a `&[u8]`, a tuple, a reference to a sized value, a raw pointer, a struct, an enum, a `Vec`, an `Option` or a `Box<dyn Trait>`";

/// Whether this ADT is the unsized type a `Box` of it cannot be laid out at one
/// word: the `core::ffi::CStr` this compiler ships, or any type the driver has
/// marked as having no size.
pub fn is_box_of_unsized(store: &Store, res: &Resolution, def: DefId) -> bool {
    res.layouts.get(def).is_some_and(|layout| layout.no_size) || shipped_cstr(store, res).is_some_and(|cstr| cstr == def)
}

/// The `core::ffi::CStr` this compiler ships, by def: the one type whose body rustc
/// declares unsized.
///
/// It is looked up rather than read from `AdtLayout::no_size`, because the driver
/// writes that mark in `prelude::classify`, which runs at the end of `register` —
/// after the types of this crate's own declarations have been lowered, so a
/// `Box<CStr>` field would be laid out before the mark could be read. The def
/// comparison is what keeps the refusal exact: a crate's own sized `CStr` is a
/// different def and a `Box` of it is the one word it really is. Both shipped roots
/// are searched because `core::ffi::CStr` and `std::ffi::CStr` are one type reached
/// by two paths.
pub fn shipped_cstr(store: &Store, res: &Resolution) -> Option<DefId> {
    ["core", "std"].iter().find_map(|root| {
        let (_, root) = res.floor_roots.iter().find(|(name, _)| name == root)?;
        let ffi = res.child_module(store, *root, "ffi")?;
        res.lookup_type(store, ffi, "CStr")
    })
}

/// An ADT's layout from its resolved fields: the tag first for an enum, then every
/// variant's payload in order. An instantiation's layout is this same walk over
/// substituted fields, which is why the two can never disagree about a position.
fn layout_from_adt(adt: &AdtDef) -> AdtLayout {
    let mut layout = AdtLayout {
        // An enum with one variant has nothing to tell apart, so rustc gives it no
        // discriminant: `enum One { A }` is a zero-sized type and `enum One { A(u8) }`
        // is its payload's width. The pattern side of this build already reads it
        // that way (`tagged` is `adt.variants.len() > 1` in the checker); the layout
        // was the half that said otherwise, and a tag nobody reads is four bytes and
        // an alignment floor that a struct holding such an enum inherits — `struct
        // Outer { a: u8, e: One, b: u8 }` is 2 bytes aligned 1 in rustc.
        has_tag: adt.kind == AdtKind::Enum && adt.variants.len() > 1,
        union: adt.kind == AdtKind::Union,
        variants: Vec::with_capacity(adt.variants.len()),
        // rustc's default representation reorders a struct's fields by alignment;
        // only `#[repr(C)]`, transparency and a union ask for something else, and
        // each of those is a layout this build already produces.
        //
        // An **enum's** payload stays in declaration order: a place names an enum
        // field by its member index plus the tag and cannot say which variant it is
        // inside, so the member order the checker writes and the order the backend
        // stores must be one order. The enum's own size already diverges from
        // rustc's — this build is a tag beside every variant's payload, not beside
        // the largest — so a reordered payload could not make that agree.
        reorder: !adt.c_order && !adt.transparent && adt.kind == AdtKind::Struct,
        align: adt.align,
        // Set by the driver for the one prelude type whose body rustc declares
        // unsized (`core::ffi::CStr`); a declaration cannot say it here.
        no_size: false,
    };
    let mut first = u32::from(layout.has_tag);
    for variant in &adt.variants {
        let fields: Vec<Ty> = variant.fields.iter().map(|field| field.ty).collect();
        // Every field occupies a slot, `()` included: it is carried as the
        // zero-sized member `{}` so a template's parameter and the instantiation
        // that binds it to `()` count the same width, and a later variant's payload
        // lands on the member the declaration gives it.
        let width = fields.len() as u32;
        layout.variants.push(VariantLayout { first, fields, tag: variant.value });
        first += width;
    }
    layout
}

/// The type a projection stands for, when an impl in this crate binds it: the row
/// written `<S as Tr<u8>>::Out` selects its impl by the arguments it recorded, and
/// an unapplied row answers when exactly one impl binds the name — the rule
/// [`Resolution::assoc_of`] already used, which is what makes `T::Item` resolve in
/// a body. A projection nothing settles is returned unchanged: this pass rewrites
/// only to a type an impl actually binds, and never invents one, because a guessed
/// width is the layout/use disagreement it exists to remove.
fn settle_ty(store: &mut Store, res: &mut Resolution, ty: Ty) -> Ty {
    match ty {
        Ty::Assoc(id) => {
            let Some(row) = res.projection_row(id) else { return ty };
            let name = store.get_str(row.name).unwrap_or_default().to_owned();
            if let Some(Ty::App(app)) = row.trait_app {
                let args = res.apps.get(app as usize).map(|(_, args)| args.to_vec()).unwrap_or_default();
                if let Some(found) = res.assoc_binding_for(store, row.self_ty, row.trait_def, &args, &name) {
                    return found;
                }
            }
            res.assoc_unique(store, row.self_ty, row.trait_def, &name).unwrap_or(ty)
        }
        // An *instantiation* of a declared type — `Result<u16, <S as Tr<u8>>::Out>`
        // is one — is a def of its own, keyed by the arguments it was made with, so a
        // settled argument is a different instantiation rather than an edit of this
        // one: `Result<u16, u16>` is the row a body names, and leaving the clone keyed
        // by the projection is the two-rows mismatch that reads `expected Result,
        // found Result`.
        Ty::Adt(def) => {
            let Some(row) = res.instance(def) else { return ty };
            let (template, args) = (row.template, row.args.clone());
            let mut settled = Vec::with_capacity(args.len());
            let mut changed = false;
            for arg in args.iter() {
                let new = settle_ty(store, res, *arg);
                changed |= new != *arg;
                settled.push(new);
            }
            match changed {
                true => res.instantiate(store, template, &settled).map(Ty::Adt).unwrap_or(ty),
                false => ty,
            }
        }
        // The arguments of an applied type are where `<T as Tr<U>>::Out` sits in
        // `Result<u8, <T as Tr<U>>::Out>`, and a settled argument is a new row.
        Ty::App(app) => {
            let Some((def, args)) = res.apps.get(app as usize).cloned() else { return ty };
            let mut settled = Vec::with_capacity(args.len());
            let mut changed = false;
            for arg in args.iter() {
                let new = settle_ty(store, res, *arg);
                changed |= new != *arg;
                settled.push(new);
            }
            if !changed {
                return ty;
            }
            // An application of an *instantiation* (`Result<u16, <…>::Out>` is one
            // whose template is the prelude's `Result`) is re-instantiated from the
            // template: applying the settled arguments to the clone would intern a
            // row keyed by the clone's def, which is a different type from the
            // `Result<u16, u16>` a body names — the mismatch that reads
            // `expected Result, found Result`.
            let template = res.instance(def).map(|row| row.template).unwrap_or(def);
            if template != def {
                if let Some(clone) = res.instantiate(store, template, &settled) {
                    return Ty::Adt(clone);
                }
            }
            res.app(def, settled)
        }
        Ty::Tuple(index) => {
            let Some(elems) = store.tuple_of(index).map(<[Ty]>::to_vec) else { return ty };
            let mut settled = Vec::with_capacity(elems.len());
            let mut changed = false;
            for elem in elems.iter() {
                let new = settle_ty(store, res, *elem);
                changed |= new != *elem;
                settled.push(new);
            }
            match changed {
                true => Ty::Tuple(store.intern_tuple(&settled)),
                false => ty,
            }
        }
        other => other,
    }
}

/// Settle every projection a signature, a declaration's field or a constant names.
///
/// Rows are cloned, edited and written back, so a settlement that asks the
/// resolution another question never holds a borrow of the table it is editing.
fn settle_projections(store: &mut Store, res: &mut Resolution, diags: &mut Diags) {
    let mut edited: Vec<(usize, busty_store::FnSig)> = Vec::new();
    // Cloned out of the table before the settlement asks it anything: a `Ty` is
    // `Copy` but a signature is not, and the questions below take the resolution
    // mutably.
    let sigs: Vec<(usize, busty_store::FnSig)> = res.sigs.rows.iter().enumerate().map(|(index, (_, sig))| (index, sig.clone())).collect();
    for (index, sig) in sigs {
        let mut settled = sig;
        let mut changed = false;
        for param in settled.params.iter_mut() {
            let new = settle_ty(store, res, *param);
            changed |= new != *param;
            *param = new;
        }
        let ret = settle_ty(store, res, settled.ret);
        changed |= ret != settled.ret;
        settled.ret = ret;
        if changed {
            edited.push((index, settled));
        }
    }
    for (index, sig) in edited {
        res.sigs.rows[index].1 = sig;
    }

    let mut edited: Vec<(usize, busty_store::AdtDef)> = Vec::new();
    let adts: Vec<(usize, busty_store::AdtDef)> = res.adts.rows.iter().enumerate().map(|(index, (_, adt))| (index, adt.clone())).collect();
    for (index, adt) in adts {
        let mut settled = adt;
        let mut changed = false;
        let mut unsatisfied: Option<(String, Ty)> = None;
        for variant in settled.variants.iter_mut() {
            for field in variant.fields.iter_mut() {
                let new = settle_ty(store, res, field.ty);
                // A field written `<S as Tr<u8>>::Out` whose self type is concrete
                // and whose arguments name no impl is a bound rustc reports as
                // unmet; left as a projection it is a width this build would read as
                // an open type, which is the failure the settle pass exists for.
                if new == field.ty {
                    if let Ty::Assoc(id) = field.ty {
                        if let Some(row) = res.projection_row(id) {
                            if row.trait_app.is_some() && res.is_closed(row.self_ty) {
                                unsatisfied = Some((settled.name.clone(), row.self_ty));
                            }
                        }
                    }
                }
                changed |= new != field.ty;
                field.ty = new;
            }
        }
        match unsatisfied {
            Some((name, subject)) => {
                diags.error(
                    Code::TRAIT_NOT_IMPLEMENTED,
                    Span::DUMMY,
                    format!(
                        "the field of `{name}` names an associated type that no impl binds for `{}`: the written arguments select no implementation",
                        res.ty_name(subject)
                    ),
                );
                continue;
            }
            None => {}
        }
        if changed {
            edited.push((index, settled));
        }
    }
    for (index, adt) in edited {
        res.adts.rows[index].1 = adt;
    }
}

/// Compute every ADT's layout, and refuse a type that contains itself with no
/// indirection (`E0072`) — the case a layout walk would otherwise never finish.
fn compute_layouts(
    adts: &[(DefId, AdtDef)],
    layouts: &mut Table<AdtLayout>,
    diags: &mut Diags,
    tuples: &[Box<[Ty]>],
    pointees: &[Ty],
) {
    let mut done: Vec<(DefId, AdtLayout)> = Vec::with_capacity(adts.len());
    let mut state: HashMap<DefId, Visit> = HashMap::new();
    for (def, _) in adts.iter() {
        if layout_of(*def, adts, &mut done, &mut state, diags, tuples, pointees).is_none() {
            return;
        }
    }
    for (def, layout) in done {
        // A row may already exist: an *instantiation* of a shipped type is laid
        // out when `instantiate` builds the clone, and that happened before the
        // settle pass rewrote the clone's fields. Pushing would leave the first,
        // unsettled row answering every read — a settled signature over a stale
        // layout, which is the store-into-a-narrower-slot failure — so a def that
        // already has a row has it rewritten from the fields it now holds.
        match layouts.get_mut(def) {
            Some(row) => *row = layout,
            None => layouts.push(def, layout),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Visit {
    InProgress,
    Done,
}

fn layout_of(
    def: DefId,
    adts: &[(DefId, AdtDef)],
    layouts: &mut Vec<(DefId, AdtLayout)>,
    state: &mut HashMap<DefId, Visit>,
    diags: &mut Diags,
    tuples: &[Box<[Ty]>],
    pointees: &[Ty],
) -> Option<()> {
    match state.get(&def) {
        Some(Visit::Done) => return Some(()),
        Some(Visit::InProgress) => return None,
        None => {}
    }
    let Some(adt) = adts.iter().find(|(id, _)| *id == def).map(|(_, adt)| adt) else { return Some(()) };
    state.insert(def, Visit::InProgress);
    for variant in &adt.variants {
        for field in &variant.fields {
            if let Ty::Adt(inner) = field.ty {
                if state.get(&inner) == Some(&Visit::InProgress) {
                    let inner_name = adts
                        .iter()
                        .find(|(id, _)| *id == inner)
                        .map(|(_, adt)| adt.name.clone())
                        .unwrap_or_else(|| "itself".to_owned());
                    diags.error(
                        Code::RECURSIVE_TYPE,
                        field.span,
                        format!(
                            "recursive type `{}` has infinite size: it contains `{inner_name}` by value, and this build has no indirection to size it",
                            adt.name
                        ),
                    );
                    return None;
                }
                if adts.iter().any(|(id, _)| *id == inner) {
                    layout_of(inner, adts, layouts, state, diags, tuples, pointees)?;
                }
            }
        }
    }
    state.insert(def, Visit::Done);
    let layout = match adt.transparent {
        true => transparent_layout(adt, layouts, tuples, pointees, diags)?,
        false => layout_from_adt(adt),
    };
    layouts.push((def, layout));
    Some(())
}

/// Whether a zero-sized `def` is a value this build can place.
///
/// A one-variant shape is: `layout_from_adt` gives every field a slot, `()` included,
/// and gives no tag to an enum with a single variant, so a marker is carried the way
/// the unit type is — `struct Zst;` and `enum One { A }` alike. A **variantless** enum
/// is placeable for the same reason and one more: it has no variant to tag, so
/// `layout_from_adt` gives it neither a tag nor a member, and no value of it can be
/// written — `enum Void {}` as a field is `Impossible`'s marker in serde, whose size
/// rustc reads as 0. What is not placeable is a *tagged* enum (which has no slot for a
/// marker in this model) or the shipped `CStr`, whose rustc body is an unsized slice:
/// a value of either is refused where a marker, which rustc accepts, is not.
fn zero_sized_is_placeable(store: &Store, res: &Resolution, def: DefId) -> bool {
    res.adt(def).is_some_and(|adt| adt.variants.len() <= 1) && shipped_cstr(store, res) != Some(def)
}

/// The name of the shipped unsized type a written type places by value, if any.
///
/// rustc's rule is recursive: `core::ffi::CStr` is an unsized slice of `c_char`,
/// so a type that puts one beside anything else — a tuple element, an array
/// element, a generic argument — has no size either and no place can hold it.
/// `Option<CStr>` is `E0277` in rustc for the same reason `(CStr, u8)` is. An
/// indirection stops the walk: `&CStr`, `Box<CStr>` and `*const CStr` are words
/// (wide ones), and the store sizes them by the `no_size` mark.
///
/// The head case — a field or a parameter written as the unsized type itself —
/// is not this function's to answer: `zero_sized_uses_are_plain` refuses it with
/// the build's own message, and a caller that wants both passes the written type
/// rather than its head.
pub fn written_type_holds_unsized(
    store: &Store,
    res: &Resolution,
    module: ModuleId,
    ty: &TySrc,
    span: Span,
) -> Option<String> {
    match ty {
        TySrc::Ref { .. } | TySrc::Ptr { .. } => None,
        TySrc::Tuple(items) => items.iter().find_map(|item| written_type_holds_unsized(store, res, module, item, span)),
        TySrc::Array { elem, .. } => written_type_holds_unsized(store, res, module, elem, span),
        TySrc::App { name, args } => {
            // `Box<T>` is one address whatever `T` is, and rustc declares its
            // parameter `?Sized` for exactly that.
            if name.rsplit("::").next().unwrap_or(name) == "Box" {
                return None;
            }
            match written_type_def(store, res, module, ty, span) {
                Some(def) if is_box_of_unsized(store, res, def) => {
                    return Some(res.adt_name(def).unwrap_or("that type").to_owned())
                }
                _ => {}
            }
            args.iter().find_map(|arg| written_type_holds_unsized(store, res, module, arg, span))
        }
        _ => match written_type_def(store, res, module, ty, span) {
            Some(def) if is_box_of_unsized(store, res, def) => {
                Some(res.adt_name(def).unwrap_or("that type").to_owned())
            }
            _ => None,
        },
    }
}

/// The def a written type names, when it names one this crate can resolve.
fn written_type_def(store: &Store, res: &Resolution, module: ModuleId, ty: &TySrc, span: Span) -> Option<DefId> {
    match ty {
        TySrc::Named(name) => res.lookup_type(store, module, name),
        TySrc::Path(segments) => res.item_path(store, module, segments, false, Namespace::Type, span).ok(),
        TySrc::App { name, .. } => match name.split("::").count() {
            1 => res.lookup_type(store, module, name),
            _ => {
                let segments: Vec<String> = name.split("::").map(str::to_owned).collect();
                res.item_path(store, module, &segments, false, Namespace::Type, span).ok()
            }
        },
        _ => None,
    }
}


/// The layout a `#[repr(transparent)]` struct promises: the one non-trivial field's
/// size and alignment, whatever else the declaration spells.
///
/// rustc's rule is "at most one non-trivial field" — every other field must be a
/// 1-ZST — and the promise is that the struct *is* that field: same size, same
/// alignment, same ABI when passed by value. This is where the count can be checked,
/// because a field's size needs the layouts the walk above has already computed; a
/// shape that breaks the rule is refused in rustc's own code (`E0690`) rather than
/// laid out from its fields and given a width the promise does not hold for.
///
/// **Every declared field stays in the layout's list**, including the 1-ZSTs, even
/// though only one of them can be non-trivial: a field projection indexes that list
/// with the *declared* index (`busty-typeck`'s `Field(..)` read), so dropping a
/// leading `()` would make the field after it unreachable. Keeping them costs
/// nothing — a 1-ZST is zero bytes at alignment 1, so the sized field still lands at
/// offset 0 and the size does not move.
///
/// `#[repr(align(N))]` never arrives here: rustc refuses it beside transparency
/// (`E0692`, checked in `judge_attrs`), so there is no alignment floor to fold in.
fn transparent_layout(
    adt: &AdtDef,
    layouts: &[(DefId, AdtLayout)],
    tuples: &[Box<[Ty]>],
    pointees: &[Ty],
    diags: &mut Diags,
) -> Option<AdtLayout> {
    let variant = adt.variants.first();
    let fields = variant.map(|variant| variant.fields.as_slice()).unwrap_or_default();
    // A field whose type is an ADT this walk has not laid out would be sized as 0,
    // which would read as "no size" and pick the wrong field: refused by name.
    for field in fields {
        if let Ty::Adt(inner) = field.ty {
            if !layouts.iter().any(|(id, _)| *id == inner) {
                refusal(
                    diags,
                    field.span,
                    "a `#[repr(transparent)]` struct whose field's type has no layout this pass can read",
                );
                return None;
            }
        }
    }
    // A field that changes nothing is a **1-ZST**: zero bytes and alignment 1.
    // rustc's count is of everything else, which is why `[u64; 0]` beside a sized
    // field is two non-trivial fields there even though it occupies no byte — its
    // alignment would still be a promise transparency has already made. Measured
    // against rustc 1.99 rather than guessed from "zero-sized".
    let sized: Vec<&busty_store::FieldDef> = fields
        .iter()
        .filter(|field| {
            busty_store::size_of(field.ty, layouts, tuples, pointees) != 0 || busty_store::align_of(field.ty, layouts, tuples, pointees) > 1
        })
        .collect();
    // rustc's own sentence, and rustc's own count: a fieldless transparent struct
    // is a zero-sized type there and is not an error, so 0 and 1 are both accepted.
    if sized.len() > 1 {
        let span = sized[1].span;
        diags.error(
            Code::TRANSPARENT_NEEDS_ONE_FIELD,
            span,
            format!(
                "transparent struct needs at most one non-trivial field, but has {}: `{}` promises the layout of a single field",
                sized.len(),
                adt.name
            ),
        );
        return None;
    }
    // The promise itself: the one field's layout, or nothing at all. `repr(align)`
    // cannot arrive here beside transparency (`E0692` refuses the pair), so there is
    // no alignment floor to fold in.
    Some(AdtLayout {
        has_tag: false,
        union: false,
        variants: vec![VariantLayout { first: 0, fields: fields.iter().map(|field| field.ty).collect(), tag: 0 }],
        // The promise is the one sized field's layout, so there is nothing to
        // reorder: every other field is a 1-ZST at alignment 1.
        reorder: false,
        // `fields` keeps every declared field for the projection's sake; the
        // alignment is still the one non-trivial field's, because a 1-ZST is
        // alignment 1 and would only drag it down.
        align: sized.first().map(|field| busty_store::align_of(field.ty, layouts, tuples, pointees)).unwrap_or(0),
        no_size: false,
    })
}

/// Refuse a zero-sized struct where it would need a slot the model cannot give it.
///
/// A field or a parameter of a zero-sized *struct* is legal Rust and is laid out
/// here the way `()` is: the layout gives every field a slot, `()` included, and a
/// zero-sized one is the `{}` member with no bytes (`layout_from_adt`). What is
/// refused is the rest — a zero-sized enum has a tag, so a caller writing one is
/// holding a shape this build cannot place, not a marker.
fn zero_sized_uses_are_plain(store: &Store, res: &Resolution, diags: &mut Diags) -> bool {
    let mut plain = true;
    for (_, adt) in &res.adts {
        // An enum's payload of a zero-sized type is a variant that carries nothing:
        // `Result<T, BorrowError>`, whose error is the unit struct rustc's really is.
        // The payload member is zero bytes wide and the tag is the whole of the
        // value, which is what the layout already says — a struct's *field* is a
        // different question (the struct type would carry the member), and that one
        // stays refused.
        if adt.kind == AdtKind::Enum {
            continue;
        }
        for variant in &adt.variants {
            for field in &variant.fields {
                if let Ty::Adt(def) = field.ty {
                    if res.layout(def).is_some_and(|layout| layout.is_zst())
                        && !zero_sized_is_placeable(store, res, def)
                    {
                        refusal(
                            diags,
                            field.span,
                            &format!(
                                "a field of the zero-sized type `{}` (`{}::{}`)",
                                res.adt_name(def).unwrap_or("this type"),
                                adt.name,
                                field.name.clone().unwrap_or_else(|| "?".to_owned())
                            ),
                        );
                        plain = false;
                    }
                }
            }
        }
    }
    for (def, sig) in &res.sigs {
        for param in &sig.params {
            if let Ty::Adt(inner) = param {
                if res.layout(*inner).is_some_and(|layout| layout.is_zst())
                    && !zero_sized_is_placeable(store, res, *inner)
                {
                    let span = store
                        .defs
                        .get(*def as usize)
                        .map(|row| Span::new(row.file, row.span_lo, 0))
                        .unwrap_or(Span::DUMMY);
                    refusal(
                        diags,
                        span,
                        &format!(
                            "a parameter of the zero-sized type `{}`",
                            res.adt_name(*inner).unwrap_or("this type")
                        ),
                    );
                    plain = false;
                }
            }
        }
    }
    plain
}

/// [`ty_of`] for a signature position: a type that fails to form with no
/// sentence of its own is a construct this build does not have, not an invariant
/// of the compiler. Without this, a parameter or return type whose *instantiation*
/// failed silently (`vec::IntoIter<Box<dyn E>>`: a container element this build
/// has no row for) left the item with no registered signature, and the body's
/// check answered `BUSTY001 registration and lowering disagree` — an internal code
/// on a program a user can write. The sentence is under the code for a surface
/// this build does not have.
fn ty_of_in_signature(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    src: &TySrc,
    scope: &Scope<'_>,
    what: &str,
    span: Span,
    diags: &mut Diags,
) -> Option<Ty> {
    let mut scratch = Diags::new();
    let built = ty_of(store, res, module, src, scope, what, span, &mut scratch);
    let reported = scratch.has_errors();
    for diagnostic in scratch.items() {
        diags.push(diagnostic.clone());
    }
    if built.is_none() && !reported {
        diags.error(
            Code::UNSUPPORTED,
            span,
            format!("{what} cannot be built in this build: a type it names was refused where it was declared"),
        );
    }
    built
}

fn signature_of(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    owner: DefId,
    f: &FnTree,
    receiver: Option<Ty>,
    scope: &Scope<'_>,
    item_span: Span,
    diags: &mut Diags,
) -> Option<FnSig> {
    let mut params = Vec::with_capacity(f.params.len() + usize::from(receiver.is_some()));
    if let Some(receiver) = receiver {
        params.push(receiver);
    }
    for param in &f.params {
        let what = format!("the type of parameter `{}` of `{}`", param.name, f.name);
        let ty = ty_of_in_signature(store, res, module, &param.ty, scope, &what, param.span, diags)?;
        params.push(ty);
        if !matches!(param.ty, TySrc::Named(_) | TySrc::Path(_)) {
            if let Some(name) = written_type_holds_unsized(store, res, module, &param.ty, param.span) {
                diags.error(
                    Code::TRAIT_NOT_IMPLEMENTED,
                    param.span,
                    format!(
                        "the size for values of type `[i8]` cannot be known at compilation time: `{name}` is an unsized slice of `c_char`, and a parameter is passed by value"
                    ),
                );
                return None;
            }
        }
    }
    // `-> impl Trait`: an opaque type the tail of this body's check settles.
    // The bounds are resolved here, in the item's own scope, exactly as a
    // generic parameter's are (the same `apply_bound` walk), and carried on
    // the opaque row for the settle check. A generic item's tail type
    // depends on its arguments, which one settled row cannot name, so it is
    // refused by name rather than settled to whichever instantiation was
    // checked first. Lifetimes are erased here as everywhere.
    let ret = match &f.ret {
        TySrc::ImplTrait { bounds } => {
            if scope.params.iter().any(|param| !param.name.starts_with('\'')) {
                refusal(diags, f.name_span, "an opaque `impl Trait` return type on a generic item");
                return None;
            }
            let mut resolved: Vec<OpaqueBound> = Vec::new();
            for bound in bounds {
                match bound {
                    BoundTree::Lifetime(_) | BoundTree::Static => {}
                    BoundTree::Call { .. } => {
                        let mut plain: Vec<DefId> = Vec::new();
                        let mut markers: Vec<String> = Vec::new();
                        let mut call: Option<CallBound> = None;
                        let mut assoc: Vec<AssocBound> = Vec::new();
                        let mut applied: Vec<(DefId, Vec<Ty>)> = Vec::new();
                        let mut higher_ranked: Vec<DefId> = Vec::new();
                        apply_bound(store, res, module, scope.params, scope.self_ty, scope.self_trait, None, f.name_span, bound, &mut plain, &mut markers, &mut call, &mut assoc, &mut applied, &mut higher_ranked, diags);
                        if let Some(call) = call {
                            resolved.push(OpaqueBound { trait_def: 0, assoc: Vec::new(), args: Vec::new(), call: Some(call) });
                        }
                    }
                    _ => {
                        let mut plain: Vec<DefId> = Vec::new();
                        let mut markers: Vec<String> = Vec::new();
                        let mut call: Option<CallBound> = None;
                        let mut assoc: Vec<AssocBound> = Vec::new();
                        let mut applied: Vec<(DefId, Vec<Ty>)> = Vec::new();
                        let mut higher_ranked: Vec<DefId> = Vec::new();
                        apply_bound(store, res, module, scope.params, scope.self_ty, scope.self_trait, None, f.name_span, bound, &mut plain, &mut markers, &mut call, &mut assoc, &mut applied, &mut higher_ranked, diags);
                        for def in plain {
                            resolved.push(OpaqueBound {
                                trait_def: def,
                                assoc: assoc.iter().filter(|entry| entry.trait_def == def).map(|entry| (entry.name.clone(), entry.ty)).collect(),
                                args: applied.iter().find(|(applied_def, _)| *applied_def == def).map(|(_, args)| args.clone()).unwrap_or_default(),
                                call: None,
                            });
                        }
                        for marker in markers {
                            if let Some(def) = res.builtin_trait_def(&marker) {
                                resolved.push(OpaqueBound { trait_def: def, assoc: Vec::new(), args: Vec::new(), call: None });
                            }
                        }
                    }
                }
            }
            let id = res.opaques.len() as u32;
            res.opaques.push(OpaqueInfo { owner, bounds: resolved, span: f.name_span, settled: None });
            Ty::Opaque(id)
        }
        _ => {
            let what = format!("the return type of `{}`", f.name);
            ty_of_in_signature(store, res, module, &f.ret, scope, &what, f.name_span, diags)?
        }
    };
    // A function returning a reference is a lifetime-annotated program, and this
    // build checks no lifetimes: a `&local` returned from a body would dangle, and
    // rustc's borrow checker is what refuses it. So the *source* of the returned
    // borrow is what decides here, and only two sources are accepted: the receiver
    // of a method, whose elided return borrow is the receiver's (`Deref`'s
    // `fn deref(&self) -> &Target` is the shape that needs it), and a parameter
    // that already is a reference to the returned pointee (`fn borrow<T>(&self) ->
    // &T` spelled as a free function: `fn id<T>(x: &T) -> &T`). Every other
    // reference return is refused by name.
    //
    // A `&mut` return needs a `&mut` source: handing one out through a `&self`
    // receiver or a shared `&T` parameter is a borrow rustc refuses (E0596), and
    // accepting it here would let a body write through a shared reference this
    // build cannot check.
    //
    // The same two sources are the whole of the rule for a slice, `-> &[u8]`
    // included: the returned value is the pair a `&str` is, so the question is
    // the reference question read over an element type.
    // An unsized written return (`-> [i8; 0]` standing in for `CStr`) has no size a
    // caller could hold; rustc's E0277, kept from master alongside the reference
    // sourcing below.
    if let Some(name) = written_type_holds_unsized(store, res, module, &f.ret, f.name_span) {
        diags.error(
            Code::TRAIT_NOT_IMPLEMENTED,
            f.name_span,
            format!(
                "the size for values of type `[i8]` cannot be known at compilation time: `{name}` is an unsized slice of `c_char`, and a function cannot return one by value"
            ),
        );
        return None;
    }
    // A slice return (`-> &[u8]`) is the same question one word longer: the value
    // is the pair a `&str` already is, so a view of a field, of a slice of a
    // field, of an argument or of the receiver lowers along the paths a `&str`
    // view takes. Its source rule is the reference one, read over the element
    // type; what a body may actually hand back is proved at the body, below.
    let ref_return = matches!(ret, Ty::Ref { .. } | Ty::ParamRef { .. } | Ty::Slice { .. });
    let mutable_return = matches!(
        ret,
        Ty::Ref { mutable: true, .. } | Ty::ParamRef { mutable: true, .. } | Ty::Slice { mutable: true, .. }
    );
    let sourced = match receiver {
        Some(Ty::Ref { mutable: false, .. }) => !mutable_return,
        Some(Ty::Ref { .. }) => true,
        _ => params.iter().any(|param| res.borrow_source(store, *param, ret)),
    };
    if ref_return && !sourced {
        // The sentence keeps the prefix the refusal table already names, and says
        // which of the two things was missing: a `&mut` return through a `&self`
        // receiver has a source, just not one that may hand out a write.
        let message = match mutable_return {
            true => format!(
                "a function that returns a reference (`{}`) that only a `&mut` parameter or `&mut` receiver can supply (rustc's E0596)",
                res.ty_name(ret)
            ),
            false => format!(
                "a function that returns a reference (`{}`) with no `&` parameter or receiver to borrow from",
                res.ty_name(ret)
            ),
        };
        refusal(diags, item_span, &message);
        return None;
    }
    Some(FnSig { unsafety: false, params, ret })
}

/// Register one `trait`: the methods and constants it promises.
/// A path that names one of this language's own traits — `Drop`, `Deref`,
/// `DerefMut` — written bare (`Drop` is in the prelude) or through the
/// `std::ops`/`core::ops` spelling a program uses for the other two.
///
/// The trait is materialised on first use, not at startup: a def row is a row in
/// the store the whole budget is priced in, and a program that never mentions one
/// of these traits should not carry it.
/// The operator traits this build can name, and the method an impl of each writes.
///
/// The rows carry what an `impl` header has to match: the binary operators take
/// a `Rhs` parameter defaulting to `Self` and promise an `Output` associated
/// type; the assignment forms take `Rhs` and promise nothing; the unary ones
/// (`Neg`, `Not`) take neither parameter and promise `Output`. Naming the trait
/// is a declaration, not a lowering: an operator *expression* over a user type
/// still refuses by name (see `E0369`), which is the only honest answer until
/// the operators are lowered.
const OPERATOR_TRAITS: &[(&str, &str)] = &[
    ("Add", "add"),
    ("Sub", "sub"),
    ("Mul", "mul"),
    ("Div", "div"),
    ("Rem", "rem"),
    ("BitAnd", "bitand"),
    ("BitOr", "bitor"),
    ("BitXor", "bitxor"),
    ("Shl", "shl"),
    ("Shr", "shr"),
];

const ASSIGN_TRAITS: &[(&str, &str)] = &[
    ("AddAssign", "add_assign"),
    ("SubAssign", "sub_assign"),
    ("MulAssign", "mul_assign"),
    ("DivAssign", "div_assign"),
    ("RemAssign", "rem_assign"),
    ("BitAndAssign", "bitand_assign"),
    ("BitOrAssign", "bitor_assign"),
    ("BitXorAssign", "bitxor_assign"),
    ("ShlAssign", "shl_assign"),
    ("ShrAssign", "shr_assign"),
];

const UNARY_TRAITS: &[(&str, &str)] = &[("Neg", "neg"), ("Not", "not")];

/// Whether a primitive type implements the operator `stem` intrinsically — the
/// impls rustc ships for `u8`…`i128`, `usize`, `isize`, `f32`, `f64` and `bool`,
/// which no crate writes and this build has no rows for.
///
/// The families differ and the difference is the point: the arithmetic traits are
/// the numbers', the three bit operators are the integers' and `bool`'s, shifts
/// are the integers', `Neg` is the signed numbers', and `Not` is the integers'
/// and `bool`'s — a `bool` has no `+` and a float has no `|`.
/// Whether rustc implements `Display` and `Debug` for `ty` and this build prints
/// it: the numeric primitives, `bool`, `char` and the two text shapes. A
/// reference to one of them is `T` here — `&str` is `Ty::Str`, the pointer and
/// the length — so the list is the whole of what a format argument can be that
/// has no impl row of its own.
fn builtin_format(ty: Ty) -> bool {
    matches!(ty, Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char | Ty::Str | Ty::String | Ty::StrPointee)
}

/// The marker bounds each spelling of the text family takes, since they all share
/// one head (`str`) and one `scalar` answer. `&str` is a `Sized`, `Copy`, `Send`
/// value. `&mut str` promises a size on the borrow itself and is neither `Copy` nor
/// `Clone`, as no `&mut T` is. The bare `str` is unsized and copyable by nothing:
/// `Sized` there is rustc's E0277 for `fn f<T>(x: &T)` given a `&str`.
fn marker_on_text(marker: &str, ty: Ty) -> bool {
    match ty {
        Ty::StrMut => !matches!(marker, "Copy" | "Clone"),
        Ty::StrPointee => !matches!(marker, "Copy" | "Clone" | "Sized"),
        _ => true,
    }
}

/// Whether rustc implements `From<from> for to` for two primitive types: the
/// conversion is one of the library's `impl From` pairs exactly when every value
/// of `from` is a value of `to`. Integers convert upward through their own
/// signedness and into any wider type of the other; `bool` converts only to `u8`;
/// `f32` widens to `f64`; nothing converts the other way, because a narrowing is
/// `TryFrom` and rustc refuses it here.
fn numeric_from(from: Ty, to: Ty) -> bool {
    match (from, to) {
        (Ty::Int(a), Ty::Int(b)) => {
            let fits = if a.signed() == b.signed() {
                a.bits() <= b.bits()
            } else if a.signed() {
                // A signed source needs one fewer value bit than the unsigned
                // destination has, or its negative half does not fit.
                false
            } else {
                a.bits() < b.bits()
            };
            fits
        }
        // rustc implements `From<bool>` for every primitive number, and the value
        // is `0` or `1`: `u32::from(true)` is `1`. The conversion is answered here
        // because no crate writes the impl; a *call* to it is still refused by name
        // (`E0599`), which is the whole difference between a bound holding and a
        // lowering existing.
        (Ty::Bool, Ty::Int(_)) | (Ty::Bool, Ty::Float(_)) => true,
        (Ty::Float(FloatTy::F32), Ty::Float(FloatTy::F64)) => true,
        _ => false,
    }
}

fn primitive_operator(stem: &str, ty: Ty) -> bool {
    let signed = match ty {
        Ty::Int(int) => int.signed(),
        Ty::Float(_) => true,
        _ => false,
    };
    let numeric = matches!(ty, Ty::Int(_) | Ty::Float(_));
    let integral = matches!(ty, Ty::Int(_));
    let flag = matches!(ty, Ty::Bool);
    match stem {
        "Add" | "Sub" | "Mul" | "Div" | "Rem" => numeric,
        "BitAnd" | "BitOr" | "BitXor" => integral || flag,
        "Shl" | "Shr" => integral,
        "Neg" => signed,
        "Not" => integral || flag,
        _ => false,
    }
}

/// Whether `name` is one of the operator traits a row is declared for: the one
/// kind of synthesised row whose method list is exactly what an impl owes, so an
/// `impl Add for S { type Output = S; }` that forgets `add` is `E0046`.
fn is_operator_trait(name: &str) -> bool {
    OPERATOR_TRAITS.iter().any(|(trait_name, _)| *trait_name == name)
        || ASSIGN_TRAITS.iter().any(|(trait_name, _)| *trait_name == name)
        || UNARY_TRAITS.iter().any(|(trait_name, _)| *trait_name == name)
}

/// The row for one operator trait, materialised on first use like `Deref`.
///
/// `Output` is a declaration the impl owes a binding for, and the method's return
/// is the subject itself: an `impl BitOr for A { type Output = A; fn bitor(self,
/// rhs: A) -> A }` type-checks, while the projection `Self::Output` is not
/// selected here — nothing in this build lowers an operator yet, so nothing reads
/// it. The alternative — declaring the return as a projection the impl's own
/// binding has to satisfy — would make every impl fail on a selection the
/// compiler cannot perform.
fn operator_trait(store: &mut Store, res: &mut Resolution, name: &str) -> Option<DefId> {
    let binary = OPERATOR_TRAITS.iter().find(|(trait_name, _)| *trait_name == name);
    let assign = ASSIGN_TRAITS.iter().find(|(trait_name, _)| *trait_name == name);
    let unary = UNARY_TRAITS.iter().find(|(trait_name, _)| *trait_name == name);
    let (method, kind) = match (binary, assign, unary) {
        (Some((_, method)), _, _) => ((*method).to_owned(), 0),
        (_, Some((_, method)), _) => ((*method).to_owned(), 1),
        (_, _, Some((_, method))) => ((*method).to_owned(), 2),
        _ => return None,
    };
    if let Some(trait_def) = res.traits.iter().find(|trait_def| trait_def.builtin && trait_def.name == name) {
        return Some(trait_def.def);
    }
    let self_ty = Ty::Param(0);
    let receiver = match kind {
        1 => ReceiverKind::MutRef,
        _ => ReceiverKind::Value,
    };
    let params = match kind {
        0 | 1 => vec![Ty::Param(1)],
        _ => Vec::new(),
    };
    let ret = match kind {
        1 => Ty::Unit,
        _ => self_ty,
    };
    let name_id = store.intern_str(name);
    let def = store.add_def(DefRow {
        span_lo: 0,
        file: FileId::DUMMY,
        name: name_id,
        kind: def_kind::OTHER,
        sig: 0,
        parent: 0,
    });
    let outputs = match kind {
        // `BitOrAssign` promises no associated type; the other two promise `Output`.
        1 => Vec::new(),
        _ => vec![AssocTyDecl {
            name: "Output".to_owned(),
            bounds: Vec::new(),
            static_bound: false,
            span: Span::DUMMY,
        }],
    };
    res.traits.push(TraitDef {
        def,
        name: name.to_owned(),
        methods: vec![TraitMethod {
            name: method,
            receiver: Some(receiver),
            params,
            ret,
            own_params: Vec::new(),
            sized_self: false,
            default: None,
            span: Span::DUMMY,
        }],
        consts: Vec::new(),
        assoc_types: outputs,
        supertraits: Vec::new(),
        // Not `prelude`: that flag means the language's own glue traits (`Drop`,
        // `Deref`), whose bindings are read into the glue rather than checked
        // against the declaration. An operator trait's `Output` *is* checked.
        prelude: false,
        builtin: true,
        auto: false,
        on_unimplemented: None,
        foreign: None,
        methods_read: true,
    });
    let param = |pname: &str, default: Option<Ty>| GenericParam {
        name: pname.to_owned(),
        bounds: Vec::new(),
        markers: Vec::new(),
        call: None,
        assoc: Vec::new(),
        applied: Vec::new(),
        higher_ranked: Vec::new(),
        subject: Vec::new(),
        is_const: false,
        const_ty: None,
        default,
        span: Span::DUMMY,
    };
    // `trait Add<Rhs = Self>`: an impl that writes `impl Add for A` means
    // `Add<A>`, which is what makes `fn add(self, rhs: A) -> A` the signature the
    // impl header and the method body are checked against.
    let mut params = vec![param("Self", None)];
    if kind != 2 {
        params.push(param("Rhs", Some(self_ty)));
    }
    res.push_params(def, params);
    Some(def)
}

/// The shipped `ops` trait a path names through the module alias it was written
/// with: `use core::ops;` then `impl ops::Deref for …` or `T: ops::Add<Output =
/// T>` is the same trait `impl core::ops::Deref` names, and the qualifier the
/// program wrote is the alias rather than the path. `memchr`'s
/// `impl<'a> ops::Deref for CowBytes<'a>` and `serde_json`'s
/// `ops::Add<Output = Self>` in a supertrait list are the two shapes.
///
/// The qualifier is read as a module path, so any spelling that resolves to the
/// shipped `core::ops`/`std::ops` module answers — an import of the module
/// itself, of `ops` out of a brace list, or under a name of the crate's choosing.
/// A crate's own `mod ops` is not a floor module and is left to the ordinary
/// trait lookup, which already reads it.
fn aliased_ops_trait(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    segments: &[String],
) -> Option<DefId> {
    let (name, qualifier) = segments.split_last()?;
    if qualifier.is_empty() {
        return None;
    }
    let at = leaf_modules(res, store, module, qualifier, false).ok()?;
    if !res.is_floor(at) || res.modules.modules[at as usize].name != "ops" {
        return None;
    }
    prelude_trait(store, res, &format!("core::ops::{name}"))
}

fn prelude_trait(store: &mut Store, res: &mut Resolution, path: &str) -> Option<DefId> {
    let (prefix, name) = match path.rsplit_once("::") {
        Some((prefix, name)) => (Some(prefix), name),
        None => (None, path),
    };
    // `Drop` is in the prelude, so a bare name reaches it; `Deref` and `DerefMut`
    // are not, and a program that wrote one bare is rustc's E0405. Both live in
    // `std::ops`/`core::ops` and nowhere above it.
    let qualifies = match prefix {
        None => name == "Drop",
        Some(prefix) => matches!(prefix, "std::ops" | "core::ops"),
    };
    if !qualifies {
        return None;
    }
    if !matches!(name, "Drop" | "Deref" | "DerefMut") {
        // The operator traits: a program names them through `core::ops`/`std::ops`
        // and nowhere else, and an `impl Add for T` is the shape a crate writes
        // before it ever writes `a + b`.
        return operator_trait(store, res, name);
    }
    if let Some(trait_def) = res.traits.iter().find(|trait_def| trait_def.prelude && trait_def.name == name) {
        return Some(trait_def.def);
    }
    let method = match name {
        "Drop" => "drop",
        "Deref" => "deref",
        _ => "deref_mut",
    };
    let receiver = match name {
        "Deref" => ReceiverKind::Ref,
        _ => ReceiverKind::MutRef,
    };
    let name_id = store.intern_str(name);
    let def = store.add_def(DefRow {
        span_lo: 0,
        file: FileId::DUMMY,
        name: name_id,
        kind: def_kind::OTHER,
        sig: 0,
        parent: 0,
    });
    res.traits.push(TraitDef {
        def,
        name: name.to_owned(),
        methods: vec![TraitMethod {
            name: method.to_owned(),
            receiver: Some(receiver),
            params: Vec::new(),
            ret: Ty::Unit,
            own_params: Vec::new(),
            sized_self: false,
            default: None,
            span: Span::DUMMY,
        }],
        consts: Vec::new(),
        // `Deref`/`DerefMut` name `Target`, and that one binding is read into
        // [`DerefImpl`] rather than into this list, so no projection selects it.
        assoc_types: Vec::new(),
        supertraits: Vec::new(),
        prelude: true,
        builtin: false,
        auto: false,
        on_unimplemented: None,
        foreign: None,
        methods_read: true,
    });
    res.push_params(def, Vec::new());
    Some(def)
}

fn register_trait(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    def: DefId,
    tree: &TraitTree,
    diags: &mut Diags,
) {
    let self_ty = Ty::Param(0);
    // The trait's own parameters, `Self` first: `trait Carrier<K>` has two, and a
    // method's signature reads `K` as the second. They were registered at pass 2,
    // so a parameter may be named before the bound that constrains it.
    let params = res.params(def).to_vec();
    // An associated type of a generic trait is bound per instantiation
    // (`impl Carrier<u8> for X { type Out = u8; }` beside one at `i64`), and a
    // projection names the trait rather than one instantiation, so `T::Out` is
    // only answered where exactly one impl binds the self type: `assoc_unique`
    // says nothing when two do, and the projection is then refused by name
    // instead of resolving to whichever impl answered first. Declared here so a
    // parameterised trait can promise one at all — `trait Add<Rhs = Self> { type
    // Output; }` is the shape every operator trait has.
    // An associated constant has no such fallback: nothing settles which
    // instantiation's value a read means.
    if trait_param_count(res, def) > 0 {
        if let Some(constant) = tree.consts.first() {
            refusal(diags, constant.span, "an associated constant in a `trait` that takes type parameters");
            return;
        }
    }
    // `Self` in a declaration is the trait's own `Self`, so `Self::Buffer` in a
    // method's signature is this trait's associated type. The bindings are empty:
    // a declaration gives none.
    // The declaration's own parameter scope, with `Self` at index 0, so a bound
    // written after a colon can name both: `type Seq: SerializeSeq<Ok = Self::Ok>`
    // and `type Deserializer: Deserializer<'de, Error = E>`.
    let scope = Scope { params: &params, self_ty: Some(self_ty), self_trait: Some(def), bindings: &[], owner: res.nested.get(&def).copied(), blocks: res.block_scoped.get(&def).copied().into_iter().collect() };
    let mut assoc_types = Vec::with_capacity(tree.assoc_types.len());
    let mut seen_assoc: Vec<&str> = Vec::new();
    for assoc in &tree.assoc_types {
        if let Some(text) = &assoc.unsupported {
            refusal(diags, assoc.span, text);
            return;
        }
        if seen_assoc.contains(&assoc.name.as_str()) {
            diags.error(
                Code::DUPLICATE_DEFINITION,
                assoc.name_span,
                format!("the name `{}` is defined multiple times", assoc.name),
            );
            return;
        }
        seen_assoc.push(&assoc.name);
        let mut bounds = Vec::new();
        let mut static_bound = false;
        for bound in &assoc.bounds {
            match bound {
                BoundTree::Static => static_bound = true,
                BoundTree::Lifetime(_) | BoundTree::Maybe(_) => {}
                // `type Buffer: Encode<Item = u8>`, `type Out: Carrier<u8>` and
                // `type Seq: SerializeSeq<Ok = Self::Ok>`: the trait, the arguments
                // it was written at, and what it asks of the instantiation's own
                // associated types. All of it is carried, in the declaration's
                // scope where `Self` is a parameter, because a bound read without
                // its arguments accepts a binding rustc rejects.
                BoundTree::Trait(name)
                | BoundTree::HigherRanked { name, .. }
                | BoundTree::Assoc { name, .. }
                | BoundTree::Applied { name, .. } => {
                    let (written_args, written_bindings): (&[TySrc], &[(String, TySrc)]) = match bound {
                        BoundTree::HigherRanked { args, bindings, .. } | BoundTree::Applied { args, bindings, .. } => {
                            (args, bindings)
                        }
                        BoundTree::Assoc { bindings, .. } => (&[], bindings),
                        _ => (&[], &[]),
                    };
                    let found = match bound_trait(store, res, module, name) {
                        Some(def) => def,
                        None if marker_bound(name) => continue,
                        None => {
                            diags.error(
                                Code::TRAIT_NOT_FOUND,
                                assoc.span,
                                format!("cannot find trait `{name}` in this scope"),
                            );
                            return;
                        }
                    };
                    // `type Buffer: Show;` under `trait Show<T>` names a trait
                    // without the argument its declaration requires: rustc's
                    // E0107, and the declaration keeps its row without the bound so
                    // the mistake is reported once.
                    if trait_arity(res, found, written_args.len(), assoc.span, diags).is_none() {
                        continue;
                    }
                    let mut concrete: Vec<Ty> = Vec::with_capacity(written_args.len());
                    let mut read = true;
                    for arg in written_args {
                        // A bare `str` as a type argument is the `&str` view this
                        // build spells `Ty::Str`, exactly as in a supertrait.
                        let resolved = if matches!(arg, TySrc::Str) {
                            Some(Ty::Str)
                        } else {
                            ty_of(store, res, module, arg, &scope, "a type argument of a bound on an associated type", assoc.span, diags)
                        };
                        match resolved {
                            Some(ty) => concrete.push(ty),
                            None => read = false,
                        }
                    }
                    // An argument this build cannot read has already been reported
                    // by `ty_of`; the declaration is not read past it.
                    if !read {
                        return;
                    }
                    let Some(args) = fill_trait_args(res, store, found, concrete, self_ty) else {
                        diags.error(
                            Code::GENERIC_ARGS,
                            assoc.span,
                            format!("the default for a parameter of the trait `{name}` names no type this build can fill"),
                        );
                        return;
                    };
                    let mut bindings = Vec::new();
                    for (assoc_name, src) in written_bindings {
                        let resolved = if matches!(src, TySrc::Str) {
                            Some(Ty::Str)
                        } else {
                            ty_of(
                                store,
                                res,
                                module,
                                src,
                                &scope,
                                "an associated-type binding in a bound on an associated type",
                                assoc.span,
                                diags,
                            )
                        };
                        let Some(ty) = resolved else { return };
                        bindings.push((assoc_name.clone(), ty));
                    }
                    bounds.push(SuperTrait { def: found, args: Some(args), bindings, written: written_args.len() });
                }
                BoundTree::Call { .. } => {
                    refusal(diags, assoc.span, "a call-trait bound on an associated type");
                    return;
                }
                BoundTree::Unsupported(text) => {
                    refusal(diags, assoc.span, text);
                    return;
                }
            }
        }
        assoc_types.push(AssocTyDecl { name: assoc.name.clone(), bounds, static_bound, span: assoc.name_span });
    }
    // The bounds this declaration puts on its associated types, keyed by the name a
    // projection row carries: `trait SeqAccess<'de> { type Error: Error; }` is what
    // promises `Self::Error: Error`, and the query that asks it holds a `StrId`, not
    // a name and not a `Store`.
    for assoc in &assoc_types {
        let name = store.intern_str(&assoc.name);
        res.assoc_decl_bounds.push(((def, name), assoc.bounds.clone()));
    }
    // The declarations go into the trait's row before any method is resolved: a
    // method's signature may name one (`&mut Self::Buffer`), and a name the row
    // does not carry yet would be rustc's E0220 on the declaration's own method.
    // `core::marker::Send` and `core::marker::Sync` are the floor's two auto
    // traits, recorded where the declaration is read: an `impl` of one needs
    // `unsafe` and a bound on one is satisfied by every type, and both questions
    // are asked before the pass that finds the other builtins, so the fact has to
    // come from the declaration rather than from a later lookup. A crate's own
    // `trait Send {}` is declared somewhere else and is not this one.
    let auto = res.module_name(module) == "core::marker" && matches!(tree.name.as_str(), "Send" | "Sync");
    match res.traits.iter_mut().find(|declared| declared.def == def) {
        Some(declared) => {
            declared.assoc_types = assoc_types;
            declared.auto = auto;
        }
        None => res.traits.push(TraitDef {
            def,
            name: tree.name.clone(),
            methods: Vec::new(),
            consts: Vec::new(),
            assoc_types,
            supertraits: Vec::new(),
            prelude: false,
            builtin: false,
            auto,
            on_unimplemented: on_unimplemented_of(&tree.attrs),
            foreign: None,
            methods_read: false,
        }),
    }

    // The constants, before the methods: a method's signature may name one as an
    // array length (`fn f(&self) -> [u8; Self::N]`), and the row a name lookup
    // reads has to carry it. They are attached before the methods are resolved and
    // stay attached if one fails, because an `impl` is checked against this list.
    let mut consts = Vec::with_capacity(tree.consts.len());
    for constant in &tree.consts {
        if consts.iter().any(|declared: &TraitConst| declared.name == constant.name) {
            diags.error(
                Code::DUPLICATE_DEFINITION,
                constant.name_span,
                format!("the name `{}` is defined multiple times", constant.name),
            );
            return;
        }
        let Some(ty) = ty_of(store, res, module, &constant.ty, &scope, &format!("the type of `{}`", constant.name), constant.span, diags)
        else {
            return;
        };
        consts.push(TraitConst { name: constant.name.clone(), ty, span: constant.span, default: constant.value.clone() });
    }
    if let Some(declared) = res.traits.iter_mut().find(|declared| declared.def == def) {
        declared.consts = consts;
    }

    let mut methods = Vec::with_capacity(tree.methods.len());
    let mut seen: Vec<String> = Vec::new();
    // The defs lowering wrote for the methods that carry a body, in the order the
    // two walks share: the first unclaimed one with the name is this method's.
    let mut body_defs: Vec<(String, DefId)> = store
        .defs
        .iter()
        .enumerate()
        .filter(|(_, row)| row.parent == def && row.kind == def_kind::METHOD)
        .map(|(index, row)| (store.get_str(row.name).unwrap_or_default().to_owned(), index as DefId))
        .collect();
    body_defs.reverse();
    for method in &tree.methods {
        if seen.iter().any(|name| name == &method.f.name) {
            diags.error(
                Code::DUPLICATE_METHOD,
                method.f.name_span,
                format!("duplicate definitions with name `{}`", method.f.name),
            );
            return;
        }
        seen.push(method.f.name.clone());
        // A method's own parameters come after the trait's, in that order, because
        // that is the order a call names them in — the same rule `register_impl`
        // follows for an impl's methods.
        let mut method_params = res.params(def).to_vec();
        let own_start = method_params.len();
        if !method.f.generics.params.is_empty() {
            // The trait's own parameters are in scope in a method-generic's bound:
            // `trait Extend<A> { fn extend<T: IntoIterator<Item = A>>(…) }` names
            // `A` from inside the method's list, at the position it holds in the
            // call's list.
            let enclosing = method_params.clone();
            let Some(own) = generic_params(store, res, module, &method.f.generics, Some(self_ty), Some(def), &enclosing, false, diags) else { return };
            method_params.extend(own);
        }
        // A method's `where` clause constrains its own parameters and the
        // declaration's alike — `fn visit_u8<E>(self, v: u8) -> Result<_, E> where E:
        // Debug` — and a body the declaration carries is checked against it, so it
        // folds into the parameter set here exactly as it does for an impl's
        // method. A predicate on `Self` is the one it does not: `where Self: Sized`
        // on a declaration is a promise every impl of the trait carries, which the
        // impl's own header answers, and this build reads no obligations off a
        // declaration's `Self`. Dropping it here is what lets the method exist at
        // all; keeping it refused the declaration whole.
        let sized_self = method.f.generics.where_preds.iter().any(|predicate| {
            matches!(predicate.target, busty_syntax::WhereTarget::SelfType)
                && predicate.bounds.iter().any(|bound| match bound {
                    busty_syntax::BoundTree::Trait(name) => name.rsplit("::").next() == Some("Sized"),
                    _ => false,
                })
        });
        let mut generics = method.f.generics.clone();
        generics.where_preds.retain(|predicate| !matches!(predicate.target, busty_syntax::WhereTarget::SelfType));
        if where_bounds(store, res, module, &generics, &mut method_params, Some(self_ty), Some(def), &[], diags).is_none() {
            return;
        }
        let own_params = method_params[own_start..].to_vec();
        let method_scope = Scope { params: &method_params, self_ty: Some(self_ty), self_trait: Some(def), bindings: &[], owner: res.nested.get(&def).copied(), blocks: res.block_scoped.get(&def).copied().into_iter().collect() };
        let mut params = Vec::with_capacity(method.f.params.len());
        let mut failed = false;
        for param in &method.f.params {
            match ty_of(
                store,
                res,
                module,
                &param.ty,
                &method_scope,
                &format!("the type of parameter `{}` of `{}`", param.name, method.f.name),
                param.span,
                diags,
            ) {
                Some(ty) => params.push(ty),
                None => failed = true,
            }
        }
        let ret = ty_of(
            store,
            res,
            module,
            &method.f.ret,
            &method_scope,
            &format!("the return type of `{}`", method.f.name),
            method.f.name_span,
            diags,
        );
        let Some(ret) = ret else { return };
        if failed {
            return;
        }
        // A method the declaration gave a body is *provided*: the body is a
        // template whose parameters are the trait's with `Self` first, registered
        // exactly as a generic function's are, so an impl that leaves the method
        // out still has a body to instantiate at its own type.
        let default = if method.has_default {
            let Some(position) = body_defs.iter().position(|(name, _)| name == &method.f.name) else {
                diags.error(
                    Code::NOT_BUILT,
                    method.f.name_span,
                    format!("`{}::{}` has a default body and no def row: lowering and registration disagree", tree.name, method.f.name),
                );
                return;
            };
            let (_, body_def) = body_defs.remove(position);
            let receiver_ty = match method.f.receiver.map(|receiver| receiver.kind) {
                Some(ReceiverKind::Value) => Some(Ty::Param(0)),
                Some(ReceiverKind::Ref) => Some(Ty::ParamRef { index: 0, mutable: false }),
                Some(ReceiverKind::MutRef) => Some(Ty::ParamRef { index: 0, mutable: true }),
                None => None,
            };
            let mut sig_params = Vec::with_capacity(params.len() + usize::from(receiver_ty.is_some()));
            sig_params.extend(receiver_ty);
            sig_params.extend(params.iter().copied());
            res.generics.push(body_def, method_params.clone());
            res.sigs.push(body_def, FnSig { unsafety: false, params: sig_params, ret });
            res.provided_bodies.insert(body_def, def);
            Some(body_def)
        } else {
            None
        };
        methods.push(TraitMethod {
            name: method.f.name.clone(),
            receiver: method.f.receiver.map(|receiver| receiver.kind),
            params,
            ret,
            own_params,
            sized_self,
            default,
            span: method.f.name_span,
        });
    }
    // The row was written before the methods were resolved, assoc types and
    // supertraits and all (a signature may name one); here it takes the bodies.
    match res.traits.iter_mut().find(|declared| declared.def == def) {
        Some(declared) => {
            declared.methods = methods;
            declared.methods_read = true;
        }
        None => res.traits.push(TraitDef {
            def,
            name: tree.name.clone(),
            methods,
            consts: Vec::new(),
            assoc_types: Vec::new(),
            supertraits: Vec::new(),
            prelude: false,
            builtin: false,
            auto: false,
            on_unimplemented: on_unimplemented_of(&tree.attrs),
            foreign: None,
            methods_read: true,
        }),
    }
}

/// Register one `impl` block: its self type, its methods, its constants, and the
/// row the coherence pass reads.
fn register_impl(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    impl_def: DefId,
    tree: &ImplTree,
    span: Span,
    derived: bool,
    diags: &mut Diags,
) {
    if !judge_attrs(&tree.attrs, Shape::Impl, span, "impl", res, diags) {
        return;
    }
    if let Some(text) = &tree.generics.unsupported {
        refusal(diags, span, text);
        return;
    }
    if tree.other_items > 0 {
        // An item of a kind this build does not read inside an `impl` block:
        // dropping it would leave the items it meant to write silently gone.
        refusal(diags, span, "an `impl` item this build does not read");
        return;
    }
    if !tree.macro_items.is_empty() {
        // A macro item inside an `impl` block is expanded by the syntax pass,
        // which splices what it writes into this tree. One arriving here means
        // the block was never expanded — a path this build does not run — and
        // reading it with the invocations dropped would compile a different
        // program than the one written.
        refusal(diags, span, "a macro item inside an `impl` block this build did not expand");
        return;
    }
    let mut params = match generic_params(store, res, module, &tree.generics, None, None, &[], false, diags) {
        Some(params) => params,
        None => return,
    };
    // `impl<T> Show for S<T> where T: Clone` is `impl<T: Clone> Show for S<T>`:
    // the clause adds to the parameters the header wrote, it does not replace them.
    if where_bounds(store, res, module, &tree.generics, &mut params, None, None, &[], diags).is_none() {
        return;
    }
    res.push_params(impl_def, params.clone());

    let trait_def = match &tree.trait_path {
        Some(path) => {
            // Resolve the path where the `impl` is written, so a `use` of the
            // trait decides which one: two traits called `Write` live in this
            // build's floor (`core::fmt`'s and `std::io`'s), and a name-only
            // lookup would hand the impl whichever was registered first. A
            // module-qualified path (`impl private::Sealed for u8`) is how a
            // sealed trait is implemented.
            let segments: Vec<String> = path.split("::").map(str::to_owned).collect();
            // A trait the enclosing body declared answers first: two functions may
            // each write `trait T` and `impl T for …` means the one next to it.
            let blocks: Vec<(FileId, u32)> = res.block_scoped.get(&impl_def).copied().into_iter().collect();
            let nested = match (segments.len(), res.nested.get(&impl_def).copied()) {
                (1, Some(owner)) => res.nested_name(store, module, &segments[0], Namespace::Type, owner, &blocks),
                _ => None,
            };
            let local = nested
                .filter(|def| res.trait_of(*def).is_some())
                .or_else(|| {
                    res.item_path(store, module, &segments, false, Namespace::Type, tree.self_ty_span)
                        .ok()
                        .filter(|def| res.trait_of(*def).is_some())
                });
            match local {
                Some(def) => Some(def),
                None => match res.lookup_trait(store, path) {
                    Some(trait_def) => Some(trait_def.def),
                    // `Deref` is not in the prelude, so a program implementing it
                    // writes `impl std::ops::Deref for …`. That path names the same
                    // trait this language declares itself, and the last segment is
                    // what decides.
                    None => match prelude_trait(store, res, path) {
                        Some(def) => Some(def),
                        // `use core::ops;` then `impl ops::Deref for …`: the
                        // qualifier is the module alias, and the trait it names is
                        // the one `impl core::ops::Deref` names. Read before the
                        // floor refusal below, which is about a name the shipped
                        // module does not carry.
                        None => match aliased_ops_trait(store, res, module, &segments) {
                            Some(def) => Some(def),
                            None => {
                            // `impl core::ops::RangeBounds for T`: the qualifier is
                            // a module this build ships and the trait is one it has
                            // not built. Refused by name for the same reason an
                            // import is — the wall should name the item the compiler
                            // is missing rather than claim no such trait exists,
                            // which is not true of a program rustc accepts.
                            //
                            // The test is the module, not the item: `impl
                            // core::ops::Whatever` is told that `Whatever` is not
                            // built yet, and rustc's answer is `E0405` because there
                            // is no such trait anywhere. Told apart, the two would
                            // need an inventory of the names this compiler has
                            // deliberately not built — which is the one list a
                            // compiler cannot keep, since anything it could name it
                            // would have built. A floor module is the honest
                            // approximation: the sentence is about a missing
                            // surface, and a name that will never exist is a
                            // surface that is missing too.
                            let qualifier = &segments[..segments.len() - 1];
                            let floor = !qualifier.is_empty()
                                && leaf_modules(res, store, module, qualifier, false)
                                    .is_ok_and(|at| res.is_floor(at));
                            if floor {
                                diags.error(
                                    Code::UNSUPPORTED,
                                    tree.self_ty_span,
                                    format!(
                                        "an impl of `{}` is not implemented in this build: `{}` ships as a module and `{}` is not built in it yet{}",
                                        segments.join("::"),
                                        qualifier.join("::"),
                                        segments[segments.len() - 1],
                                        not_built_reason(&segments.join("::"))
                                    ),
                                );
                                return;
                            }
                            diags.error(
                                Code::TRAIT_NOT_FOUND,
                                tree.self_ty_span,
                                format!("cannot find trait `{path}` in this scope"),
                            );
                            return;
                            }
                        },
                    },
                },
            }
        }
        None => None,
    };

    // An auto trait's implementation is the promise that the type travels between
    // threads safely, which is a promise the compiler cannot check and rustc makes
    // only an `unsafe impl` write it. `sync` carries the answer rather than naming
    // the trait by itself: a crate may declare a trait of its own called `Send`.
    if let Some(def) = trait_def {
        let auto = res.trait_of(def).is_some_and(|declared| declared.auto);
        if auto && !tree.unsafety {
            diags.error(
                Code::AUTO_TRAIT_UNSAFE,
                tree.self_ty_span,
                format!(
                    "the trait `{}` requires an `unsafe impl` declaration",
                    res.trait_name(store, def)
                ),
            );
            return;
        }
        // The mirror of E0200: `unsafe` is a promise about a trait whose invariants
        // the compiler cannot check (`Send`, `Sync`), and writing it for any other
        // trait claims a contract that trait never made.
        if !auto && tree.unsafety {
            diags.error(
                Code::IMPL_NOT_UNSAFE,
                tree.self_ty_span,
                format!("implementing the trait `{}` is not unsafe", res.trait_name(store, def)),
            );
            return;
        }
    }

    // A builtin trait's methods are not declared in this crate, so the impl is
    // checked against the names the trait is known to require: `impl From<u8> for
    // S {}` is rustc's E0046, not an empty impl of a method-less trait.
    if let Some(trait_def) = trait_def {
        if let Some(name) = res.trait_of(trait_def).map(|trait_def| trait_def.name.clone()) {
            // Keyed on the row being synthesised, not on its methods being
            // empty: a materialised row now carries the real signatures, and
            // the required/alternative sets are still the completeness rule
            // for it (`PartialOrd` by `partial_cmp` alone completes).
            if builtin_trait(&name) && res.trait_of(trait_def).is_some_and(|t| t.builtin) {
                // A trait with alternative shapes is complete when any one shape
                // is written in full; the report names the set left least undone,
                // so `impl PartialOrd` writing neither shape still says which four
                // comparisons rustc's derive would have written.
                let wrote = |method: &&str| tree.methods.iter().any(|f| f.name == *method);
                let alternative = builtin_trait_alternatives(&name).map(|sets| {
                    sets.iter()
                        .min_by_key(|set| set.iter().filter(|method| !wrote(method)).count())
                        .copied()
                        .unwrap_or(&[])
                });
                let required: &[&str] = match alternative {
                    Some(set) if set.iter().all(wrote) => &[],
                    Some(set) => set,
                    None => builtin_trait_required(&name),
                };
                let missing: Vec<&str> = required.iter().copied().filter(|method| !wrote(&method)).collect();
                if !missing.is_empty() {
                    diags.error(
                        Code::MISSING_TRAIT_ITEM,
                        tree.self_ty_span,
                        format!(
                            "not all trait items implemented, missing: {}",
                            missing.iter().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(", ")
                        ),
                    );
                    return;
                }
            }
        }
    }

    // The self type: `Pair<T>` for a generic impl, `Pair<i32>` or `i64` for a
    // concrete one. An inherent impl is only for a struct or an enum this crate
    // declares — a primitive has no fields to project. An impl a body declares
    // names that body's types, exactly as the body does.
    let scope = Scope::plain(&params, None).owned(res.nested.get(&impl_def).copied()).within(res.block_scoped.get(&impl_def).copied());
    // `impl Trait for str`: `str` is unsized, and this build spells the value it is
    // reached through — `&str`, two words — as `Ty::Str`. An impl block is the one
    // other place rustc allows the bare name, so the header takes the same type its
    // `&self` receiver has (`type Target = str` is the third, and #129 landed it).
    // An inherent `impl str` stays refused: a primitive has no fields to project.
    //
    // It is read before the trait's arguments because a trait's parameter
    // default (`trait Add<Rhs = Self>`) is written in the trait's own scope with
    // `Self` standing for this type: `impl Add for N` is `impl Add<N> for N`.
    let header_ty = match (&tree.self_ty, trait_def.is_some()) {
        // `impl Trait for str`: the impl is for `str` itself, and its methods'
        // receivers are the two references to it — `&self` is `Ty::Str` and
        // `&mut self` is `Ty::StrMut`, which `register_impl` reads from the
        // receiver. Naming the reference here keyed the impl under one of the two
        // and left the other spelling unable to find it.
        (TySrc::Str, true) => Some(Ty::StrPointee),
        // `impl Display for dyn Expected`: the impl is for the object itself, and
        // `impl` is the one position rustc lets the unsized `dyn Trait` be named
        // besides `Self`. It keys on the pointee row, not on `Ty::Dyn`, because an
        // impl for `&dyn Trait` is a different impl rustc would refuse for
        // overlapping with `impl<T> Trait for &T`; the receiver registration below
        // turns the block's `&self` into the two-word object.
        (TySrc::Dyn { path: segments, .. }, true) => object_trait(
            store,
            res,
            module,
            segments,
            "the type an `impl` block is for",
            tree.self_ty_span,
            diags,
        )
        .map(|def| Ty::DynPointee { def, markers: busty_store::AutoTraits::default() }),
        _ => ty_of(
            store,
            res,
            module,
            &tree.self_ty,
            &scope,
            "the type an `impl` block is for",
            tree.self_ty_span,
            diags,
        ),
    };
    let self_ty = match header_ty {
        Some(Ty::Adt(def)) => Ty::Adt(def),
        Some(other) if trait_def.is_some() => other,
        Some(other) => {
            refusal(diags, tree.self_ty_span, &format!("an inherent `impl` for {}", res.ty_name(other)));
            return;
        }
        None => return,
    };
    // `impl<A> Mk for [A; N]`: a trait impl whose self type is an array whose length
    // is the impl's own const parameter. One block would have to answer for every
    // length and nothing here keys a call on a const, so the header is refused by
    // name rather than registered for a call that can never settle it.
    if trait_def.is_some() && open_container_element(self_ty) {
        refusal(diags, tree.self_ty_span, &format!("a trait `impl` for {}", res.ty_name(self_ty)));
        return;
    }
    // `impl<K> Carrier<K> for u64`: the header's own type arguments, resolved in
    // the block's parameter scope so `K` is the impl's parameter. A trait that
    // takes none is `impl Show<u8> for X` — rustc's `E0107` — and a trait that
    // takes one and declares no default is `impl Carrier for X`, the same error
    // from the other side. An argument this build does not read (an
    // associated-type binding) is a written refusal rather than a silently bare
    // trait.
    let mut trait_args: Vec<Ty> = Vec::new();
    if let Some(def) = trait_def {
        if let Some(text) = &tree.trait_args_unsupported {
            refusal(diags, tree.self_ty_span, &format!("an `impl` of the trait `{text}` with an argument this build does not read"));
            return;
        }
        // A trait this build materialises itself (`From`, `Display`, the
        // comparison traits) has no declared parameter list here and its impls
        // are keyed on the trait's name: `impl From<u32> for Metres` is an impl of
        // `From`, which is what it was before this build read arguments. Its
        // arity is the prelude's business, not this check's — but the arguments
        // it wrote are still recorded on the header, because selecting among
        // `From<AnsiColor> for Color` and `From<RgbColor> for Color` (and
        // answering `T: Into<U>` through them) is impossible without them. A
        // written argument that does not resolve leaves the header argument-
        // less, as before, rather than adding a diagnostic of its own here — but
        // what it wrote is kept in [`Resolution::open_impl_args`], because the
        // header being argument-less is exactly the state coherence has to tell
        // apart from an impl that wrote none.
        let materialised = res.trait_of(def).is_some_and(|decl| decl.builtin);
        if materialised {
            let mut scratch = Diags::new();
            let mut resolved: Vec<Ty> = Vec::with_capacity(tree.trait_args.len());
            let mut complete = true;
            for arg in &tree.trait_args {
                // `impl AsRef<str> for X`: the bare `str` argument is the
                // `&str` view, as in a bound.
                let read = if matches!(arg, TySrc::Str) {
                    Some(Ty::Str)
                } else {
                    ty_of(store, res, module, arg, &scope, "a type argument of the trait in an `impl` header", tree.self_ty_span, &mut scratch)
                };
                match read {
                    Some(ty) => resolved.push(ty),
                    None => complete = false,
                }
            }
            if !complete {
                let written: Vec<String> = tree.trait_args.iter().map(|arg| arg.describe()).collect();
                res.open_impl_args.push((impl_def, written));
            }
            if complete {
                // An operator trait declares its own parameters — `Self`, and
                // `Rhs = Self` — so an impl that writes none of them still names
                // one instantiation: `impl Add for M` is `impl Add<M> for M`. Left
                // argument-less, the header could not answer `M: Add<M>`, which is
                // why a supertrait naming `Add` refused the very impl that
                // implements it. A materialised trait that declares no parameters
                // (`From`, `Display`, the comparison traits) keeps the row it had:
                // its arity is the prelude's business.
                //
                // What it writes is kept all the same. `impl PartialEq<Effects> for
                // Style` names an `Rhs` this build's `PartialEq` has no parameter
                // for, so the prelude cannot fill it — but dropping it left the
                // header argument-less beside the derive's own `PartialEq`, the two
                // then looked like one impl of one type and coherence reported
                // `E0119` on anstyle's `#[derive(PartialEq)]`. rustc's rule is that
                // two impls conflict only where their trait *arguments* can be one
                // type, and a written argument is the only record of that.
                trait_args = fill_trait_args(res, store, def, resolved.clone(), self_ty).unwrap_or(resolved);
            }
        }
        if !materialised {
            let expected = trait_param_count(res, def);
            let name = res.trait_name(store, def);
            // `impl core::ops::RangeBounds for Meters` under `trait
            // RangeBounds<T>` is rustc's E0107, in the same sentence as a bound
            // that wrote no argument. `impl Add for Meters` is legal because
            // `Add`'s one parameter declares a default, and that distinction is
            // the arity's, not this header's.
            if trait_arity(res, def, tree.trait_args.len(), tree.self_ty_span, diags).is_none() {
                return;
            }
            // The positions the declaration relaxed with `?Sized`. An argument
            // written there may be unsized, and `str` is the one unsized type this
            // build spells: `impl Borrow<str> for String` is a legal header under
            // `trait Borrow<Borrowed: ?Sized>`, and the argument is the pointee,
            // not the `&str` view the same word names elsewhere.
            let relaxed: Vec<bool> = res
                .params(def)
                .iter()
                .skip(1)
                .map(|param| param.markers.iter().any(|marker| marker == "?Sized"))
                .collect();
            for (index, arg) in tree.trait_args.iter().enumerate() {
                let what = format!("a type argument of the trait `{name}` in an `impl` header");
                let read = match arg {
                    TySrc::Str if relaxed.get(index).copied().unwrap_or(false) => Some(Ty::StrPointee),
                    _ => ty_of(store, res, module, arg, &scope, &what, tree.self_ty_span, diags),
                };
                match read {
                    Some(ty) => trait_args.push(ty),
                    None => return,
                }
            }
            // The positions the header did not write take the trait's parameter
            // defaults, with the impl's own type standing for `Self`: `impl Add
            // for N` under `trait Add<Rhs = Self>` is `impl Add<N> for N`. A
            // default the declaration wrote but this build cannot read into a
            // type is refused by name rather than filled with a type nobody
            // wrote.
            if trait_args.len() < expected {
                match fill_trait_args(res, store, def, trait_args, self_ty) {
                    Some(filled) => trait_args = filled,
                    None => {
                        diags.error(
                            Code::GENERIC_ARGS,
                            tree.self_ty_span,
                            format!("the default for a parameter of the trait `{name}` names no type this build can fill"),
                        );
                        return;
                    }
                }
            }
            // What the trait's own parameters promise (`trait Carrier<K: Kernel>`)
            // is an obligation on the impl header, exactly as a bound on the self
            // type's wrapper is: `impl<K> Carrier<K> for u64` owes `K: Kernel`, and
            // answers it only by writing the bound itself.
            if !trait_arg_bounds(store, res, def, &trait_args, self_ty, &params, tree.self_ty_span, diags) {
                return;
            }
        }
    }
    // A bound on the declaration is an obligation on every instantiation, and an
    // `impl` header is one: `struct S<T: Show>` makes `impl<T> Show for S<T>` need
    // `T: Show` at the header, which is rustc's E0277 with the parameter named
    // rather than reported at a use somewhere else. A bounded type nested in the
    // header's arguments is an instantiation of its own, so the obligation is
    // followed down to it: `impl<T> Wrap<S<T>>` owes `T: Show` through `S`.
    if !impl_header_bounds(store, res, self_ty, &params, tree.self_ty_span, diags) {
        return;
    }


    // The other direction: a method whose name the trait does not name is rustc's
    // `E0407`. An override of a provided method is a member, and the table says
    // which names those are; a name no member carries resolves to nothing under
    // rustc, so an impl that wrote one has to be refused here or the build grows a
    // method the trait never promised. Asked of every trait impl, declared or
    // synthesised: `Hasher`'s splice declares its members like any other trait, and
    // a synthesised row's members are the same table the completeness check reads.
    //
    // A name the trait declares as a `const` or a `type` is a member too, and a
    // method of that name here is a clash between two items rather than a name the
    // trait never had: rustc reads `type A` and `fn A` in one block as E0201, so
    // this check leaves it alone rather than claiming the member does not exist.
    //
    // A declaration this build stopped reading part way carries no methods at all
    // ([`TraitDef::methods_read`]), and every method the impl wrote would look like
    // a name the trait never had: `serde_core`'s `Serializer` loses its member list
    // to one associated-type bound it cannot read, and 31 impls then report 31
    // `E0407`s between them for methods the declaration does name. The declaration
    // has already reported what stopped it, so nothing is judged here against a
    // list that was never read.
    if let Some(trait_def) = trait_def {
        if let Some(trait_decl) = res.trait_of(trait_def).cloned().filter(|declared| declared.methods_read) {
            let mut seen: Vec<&str> = Vec::new();
            for method in &tree.methods {
                if seen.contains(&method.name.as_str()) {
                    continue;
                }
                seen.push(&method.name);
                // An override this build cannot honour is worse than a refusal: the
                // modelled `std::io::Write` provides `write_all` as a body beside the
                // trait — the `io::write_all` walk over `write` — not as a member an
                // `impl` may replace, so a declared one would be accepted and then
                // ignored, and the bytes the override says not to write would be
                // written. Refused where it is declared, which is the only place that
                // sees it: a call through `&mut dyn Write` names no concrete type, so
                // the object path is covered by the declaration being refused rather
                // than by a check at each call. Dispatching through an override is the
                // provided-method mechanism's job; until it lands this stays a false
                // refusal rather than a wrong answer.
                if method.name == "write_all"
                    && trait_decl.name == "Write"
                    && trait_decl.methods.iter().any(|declared| declared.name == "write")
                {
                    refusal(diags, method.name_span, "an `impl` of `std::io::Write` that declares `write_all`");
                    return;
                }
                let member = trait_decl.methods.iter().any(|declared| declared.name == method.name)
                    || trait_decl.consts.iter().any(|declared| &declared.name == method.name.as_str())
                    || trait_decl.assoc_types.iter().any(|assoc| assoc.name == method.name)
                    || trait_provided_members(&trait_decl.name).iter().any(|provided| *provided == method.name);
                if !member {
                    diags.error(
                        Code::METHOD_NOT_MEMBER,
                        method.name_span,
                        format!("method `{}` is not a member of trait `{}`", method.name, trait_decl.name),
                    );
                }
            }
        }
    }

    // The block's constants, evaluated before its bindings and methods: a constant
    // is an inlined value at its every use, and a length written as one —
    // `type Buffer = [u8; Self::N]`, `fn f(&self) -> [u8; Self::N]` — needs the
    // value here. Its initialiser is folded once, at registration.
    for constant in &tree.consts {
        register_const(module, store, res, constant, self_ty, &params, trait_def, &tree.assoc_types, diags);
    }

    // `type Buffer = Count;`: the associated types the block binds. A trait this
    // crate declares says which names exist and what each one promises; an impl
    // owes a binding for each of them and binds nothing else. The bindings are
    // read before any method's signature, because `&mut Self::Buffer` in one of
    // them is the type bound here rather than a projection.
    let mut bindings: Vec<(String, Ty)> = Vec::new();
    // An operator row declares `Output` and returns the subject itself, because
    // nothing here selects a projection. The impl is what says which type it
    // answers with, and the method's return has to be that type: `type Output =
    // i64` with `fn add(..) -> S` would leave `a + b` typed `S` while
    // `<S as Add>::Output` is `i64`.
    let mut output_binding: Option<Ty> = None;
    if trait_def.is_none() && !tree.assoc_types.is_empty() {
        // `impl S { type T = i64; }`: an inherent associated type. rustc refuses it
        // as an unstable feature; a dropped binding would make `S::T` a missing
        // name with nothing said about why.
        refusal(diags, tree.assoc_types[0].span, "an associated type in an inherent `impl` block");
        return;
    }
    if let Some(trait_decl) = trait_def.and_then(|def| res.trait_of(def)).cloned() {
        // The language's own traits (`Deref`'s `Target`, `Drop`) are read into
        // their glue below, not into this list.
        if !trait_decl.prelude {
            for assoc in &tree.assoc_types {
                let Some(declared) = trait_decl.assoc_types.iter().find(|declared| declared.name == assoc.name) else {
                    diags.error(
                        Code::ASSOC_TYPE_NOT_MEMBER,
                        assoc.span,
                        format!("type `{}` is not a member of trait `{}`", assoc.name, trait_decl.name),
                    );
                    return;
                };
                let scope = Scope { params: &params, self_ty: Some(self_ty), self_trait: trait_def, bindings: &bindings, owner: res.nested.get(&impl_def).copied(), blocks: res.block_scoped.get(&impl_def).copied().into_iter().collect() };
                // `type Target = dyn StdError + Send + Sync;` binds the unsized
                // object type itself, the same exception a free alias gets.
                let ty = match object_type(
                    store,
                    res,
                    module,
                    &assoc.ty,
                    &format!("the type `{}` binds", assoc.name),
                    assoc.span,
                    diags,
                ) {
                    Ok(Some(ty)) => ty,
                    Ok(None) => {
                        let Some(ty) = ty_of(
                            store,
                            res,
                            module,
                            &assoc.ty,
                            &scope,
                            &format!("the type `{}` binds", assoc.name),
                            assoc.span,
                            diags,
                        ) else {
                            return;
                        };
                        ty
                    }
                    Err(()) => return,
                };
                // A binding that borrows makes a `: 'static` promise on the
                // declaration untrue, and rustc asks for a lifetime parameter to
                // write one. Refused by name so the promise this build checks
                // stays one it can keep — but only where the declaration
                // actually promises it: `Iterator`'s `Item = &'s OsStr` carries
                // no such bound, and the borrow is an ordinary binding there.
                if declared.static_bound
                    && matches!(
                        ty,
                        Ty::Ref { .. } | Ty::PrimRef { .. } | Ty::Slice { .. } | Ty::Str | Ty::AssocRef { .. }
                    )
                {
                    refusal(diags, assoc.span, &format!("a reference as an associated type binding (`type {} = …`)", assoc.name));
                    return;
                }
                // A `: 'static` promise is the one bound that can be checked here
                // and now: it holds exactly when the binding carries no borrow, and
                // that is a fact about the type alone. Every other bound is an
                // `implements` question, and the impl that answers it may be
                // written below this block — checked after every impl is read.
                if declared.static_bound && !is_static_ty(store, res, ty) {
                    // The two reasons a binding cannot be shown `'static`, said
                    // apart: it holds a borrow, or it is still a parameter, and a
                    // parameter cannot carry a `'static` bound in this build.
                    let why = if names_parameter(res, ty) {
                        "names a type parameter"
                    } else {
                        "holds a reference"
                    };
                    diags.error(
                        Code::TRAIT_NOT_IMPLEMENTED,
                        assoc.span,
                        format!(
                            "the trait bound `{}: 'static` is not satisfied: the binding `{}` {why}",
                            res.ty_name(ty),
                            assoc.name
                        ),
                    );
                    return;
                }
                if assoc.name == "Output" {
                    output_binding = Some(ty);
                }
                bindings.push((assoc.name.clone(), ty));
            }
            for declared in &trait_decl.assoc_types {
                if !bindings.iter().any(|(name, _)| name == &declared.name) {
                    diags.error(
                        Code::MISSING_TRAIT_ITEM,
                        tree.self_ty_span,
                        format!(
                            "not all trait items implemented, missing: `{}` of trait `{}`",
                            declared.name, trait_decl.name
                        ),
                    );
                    return;
                }
            }
        }
    } else if !tree.assoc_types.is_empty() && trait_def.is_some() {
        // An impl of a trait this build materialised itself (`From`, `Display`):
        // none of them declares an associated type.
        let name = res.trait_name(store, trait_def.unwrap_or(0));
        diags.error(
            Code::ASSOC_TYPE_NOT_MEMBER,
            tree.assoc_types[0].span,
            format!("type `{}` is not a member of trait `{name}`", tree.assoc_types[0].name),
        );
        return;
    }

    // The method defs lowering wrote, in the order it wrote them, so a signature
    // and a body cannot be paired with the wrong method.
    let mut method_defs: Vec<(String, DefId)> = store
        .defs
        .iter()
        .enumerate()
        .filter(|(_, row)| row.parent == impl_def && row.kind == def_kind::METHOD)
        .map(|(index, row)| (store.get_str(row.name).unwrap_or_default().to_owned(), index as DefId))
        .collect();
    method_defs.reverse();

    // `type Target = …;` on `Deref`/`DerefMut`: the language's own associated
    // type, read into the dereference row rather than into a user binding. Every
    // other trait's bindings were read above.
    let mut target: Option<Ty> = None;
    if !tree.assoc_types.is_empty() {
        let trait_name = trait_def
            .and_then(|def| res.trait_of(def))
            .filter(|decl| decl.prelude)
            .map(|decl| decl.name.clone());
        match trait_name.as_deref() {
            Some("Deref" | "DerefMut") => {
                for assoc in &tree.assoc_types {
                    if assoc.name != "Target" {
                        refusal(diags, assoc.span, &format!("the associated type `{}`", assoc.name));
                        return;
                    }
                    let scope = Scope::plain(&params, Some(self_ty));
                    // `type Target = str;` is the one place `str` names a type
                    // without a `&` in front of it: `Deref::Target` is `?Sized` in
                    // rustc, and `deref` answers `&str`, which is a value here. Any
                    // other position that writes `str` stays refused by name.
                    let ty = if matches!(&assoc.ty, TySrc::Str) {
                        Some(Ty::Str)
                    } else {
                        match object_type(
                            store,
                            res,
                            module,
                            &assoc.ty,
                            "the type `Target` dereferences to",
                            assoc.span,
                            diags,
                        ) {
                            Ok(Some(ty)) => Some(ty),
                            Ok(None) => ty_of(
                                store,
                                res,
                                module,
                                &assoc.ty,
                                &scope,
                                "the type `Target` dereferences to",
                                assoc.span,
                                diags,
                            ),
                            Err(()) => None,
                        }
                    };
                    let Some(ty) = ty else { return };
                    target = Some(ty);
                }
            }
            // `Drop` is the other prelude trait this build implements, and it
            // declares no associated type: a binding here is rustc's `E0437`. A
            // user trait's bindings were registered above and a trait this build
            // materialised itself (`From`, `Display`) declares none either, which
            // the branch above has already refused.
            Some(other) => {
                diags.error(
                    Code::ASSOC_TYPE_NOT_MEMBER,
                    tree.assoc_types[0].span,
                    format!("type `{}` is not a member of trait `{other}`", tree.assoc_types[0].name),
                );
                return;
            }
            None => {}
        }
    }

    // The impl row, in the store's type surface: the coherence index keys an impl
    // by its self type, and an inherent impl has no trait (`trait_ty` 0).
    let self_ty_id = match self_ty {
        Ty::Adt(def) => intern_adt(store, res.template_of(def)),
        Ty::Int(int) => store.intern_ty(TyData { kind: TyKind::Int, arg0: int.bits(), arg1: int.signed() as u32, def: 0 }),
        Ty::Bool => store.intern_ty(TyData { kind: TyKind::Bool, arg0: 0, arg1: 0, def: 0 }),
        Ty::Float(float) => {
            store.intern_ty(TyData { kind: TyKind::Float, arg0: float.name().len() as u32, arg1: 0, def: 0 })
        }
        _ => 0,
    };
    store.impls.push(ImplRow {
        self_ty: self_ty_id,
        trait_ty: trait_def.unwrap_or(0),
        span_lo: tree.self_ty_span.lo,
        file: tree.self_ty_span.file,
        def: impl_def,
    });

    // Two members of one block sharing a name is rustc's E0201, and it crosses the
    // item kinds: `type A` beside `fn A` is one name twice, not a method the trait
    // lacks. The diagnostic blames whichever was written second, so the later span
    // is the one reported — rustc's note points at the first.
    let later = |a: Span, b: Span| if a.lo >= b.lo { a } else { b };
    for constant in &tree.consts {
        for assoc in &tree.assoc_types {
            if constant.name == assoc.name {
                diags.error(
                    Code::DUPLICATE_MEMBER,
                    later(constant.name_span, assoc.span),
                    format!("duplicate definitions with name `{}`", constant.name),
                );
            }
        }
    }

    let mut declared: Vec<String> = Vec::new();
    for f in &tree.methods {
        // A `const` or a `type` of this block that carries the method's name: the
        // later of the two is the duplicate, and a method that lost the race is not
        // registered against the trait's members (the block is already refused).
        let clash = tree
            .consts
            .iter()
            .map(|constant| (constant.name.as_str(), constant.name_span))
            .chain(tree.assoc_types.iter().map(|assoc| (assoc.name.as_str(), assoc.span)))
            .find(|(name, _)| *name == f.name.as_str());
        if let Some((_, other)) = clash {
            diags.error(
                Code::DUPLICATE_MEMBER,
                later(other, f.name_span),
                format!("duplicate definitions with name `{}`", f.name),
            );
            declared.push(f.name.clone());
            continue;
        }
        // A name is taken by a method of this type, in this block or in one
        // written above it: rustc's E0592 is about the type, not the block.
        // A name is taken by an inherent method of a type that can be *this*
        // type: `impl Pair<i64> { fn tag }` and `impl Pair<bool> { fn tag }` are
        // two methods on two types, not one name twice.
        let taken = declared.iter().any(|name| name == &f.name)
            || (trait_def.is_none()
                && res.methods.iter().any(|method| {
                    method.trait_def.is_none() && res.overlaps(store, method.self_ty, self_ty) && method.name == f.name
                }));
        if taken {
            diags.error(
                Code::DUPLICATE_METHOD,
                f.name_span,
                format!("duplicate definitions with name `{}`", f.name),
            );
            continue;
        }
        declared.push(f.name.clone());
        // The def lowering wrote for this method: the first unclaimed one with
        // this name, which is the order the two walks share.
        let Some(position) = method_defs.iter().position(|(name, _)| name == &f.name) else {
            diags.error(
                Code::NOT_BUILT,
                f.name_span,
                format!("`{}::{}` has no def row: lowering and registration disagree", res.adt_name(self_ty_head(self_ty)).unwrap_or("type"), f.name),
            );
            continue;
        };
        let (_, def) = method_defs.remove(position);
        let receiver_ty = match &f.receiver {
            None => None,
            Some(receiver) => {
                let ty = match (receiver.kind, self_ty) {
                    (ReceiverKind::Value, self_ty) => self_ty,
                    (ReceiverKind::Ref, Ty::Adt(def)) => Ty::Ref { def, mutable: false },
                    (ReceiverKind::MutRef, Ty::Adt(def)) => Ty::Ref { def, mutable: true },
                    // A blanket impl's receiver (`impl<T> Show for T { fn
                    // show(&self) }`, heck's `ToShoutySnekCase for T`): the
                    // borrow of a parameter is the `ParamRef` the templates
                    // already spell, settled at the instantiation.
                    (ReceiverKind::Ref, Ty::Param(index)) => Ty::ParamRef { index, mutable: false },
                    (ReceiverKind::MutRef, Ty::Param(index)) => Ty::ParamRef { index, mutable: true },
                    (ReceiverKind::Ref, Ty::App(app)) => Ty::AppRef { app, mutable: false },
                    (ReceiverKind::MutRef, Ty::App(app)) => Ty::AppRef { app, mutable: true },
                    // `impl Trait for str`: `&self` is the `&str` view, which is the
                    // value this build already has for it. `&mut str` stays refused:
                    // no `&mut str` value is spellable here — a parameter of that type
                    // is refused by name — so an impl whose receiver is one could
                    // never be called, and the numbers below would give it a `&str`
                    // that its body cannot write through.
                    (ReceiverKind::Ref, Ty::Str) | (ReceiverKind::Ref, Ty::StrMut) | (ReceiverKind::Ref, Ty::StrPointee) => Ty::Str,
                    // `impl Serialize for [T]`: a slice's self type is already the
                    // two-word view (`Ty::Slice` is the spelling of `&[T]` here), so
                    // the borrow its methods take is that same view — the rule
                    // `str`'s receiver follows. The `&self` this replaces was a
                    // reference to the view (`&&[T]`), a shape with no `len` and no
                    // index behind it, so a slice impl could not read its own
                    // receiver: `self.len()` was `E0599` under either spelling of
                    // the header.
                    (ReceiverKind::Ref, Ty::Slice { elem, .. }) => Ty::Slice { elem, mutable: false },
                    (ReceiverKind::MutRef, Ty::Slice { elem, .. }) => Ty::Slice { elem, mutable: true },
                    // `impl Display for dyn Expected`: a borrow of the object is
                    // the two-word value a `&dyn Trait` parameter already is, so
                    // the receiver is that row and the body's `Expected::fmt(self,
                    // f)` dispatches through the table the caller's value carries.
                    (ReceiverKind::Ref, Ty::DynPointee { def, markers }) => Ty::Dyn { def, mutable: false, owned: false, markers },
                    (ReceiverKind::MutRef, Ty::DynPointee { def, markers }) => Ty::Dyn { def, mutable: true, owned: false, markers },
                    (ReceiverKind::MutRef, Ty::StrPointee) => Ty::StrMut,
                    (ReceiverKind::MutRef, Ty::Str) | (ReceiverKind::MutRef, Ty::StrMut) => Ty::StrMut,
                    // `impl<K: Kernel> Carrier<K> for u64` with `fn carry(&self)`:
                    // a borrow of a number, a `bool`, a `char` or a tuple is the
                    // address of the value, which is what `&0` already is here
                    // ([`Ty::PrimRef`]) and what `*self` reads back through.
                    (ReceiverKind::Ref, other) => match ElemTy::of(store, other) {
                        Some(elem) if !elem.is_open() && !elem.owns_a_block() => Ty::PrimRef { elem, mutable: false },
                        // `impl ToOwned for String`, `impl Mk for Vec<u8>`: the
                        // borrow of a container is the `RefTo` row a written
                        // `&String` already resolves to, so the receiver is the
                        // type a parameter of that shape has.
                        _ if reference_pointee(other) => {
                            Ty::RefTo { pointee: store.intern_pointee(other), mutable: false }
                        }
                        Some(_) => {
                            refusal(diags, f.name_span, "a `&self` receiver on a type the checker has not settled");
                            return;
                        }
                        None => {
                            refusal(
                                diags,
                                f.name_span,
                                &format!(
                                    "a `&self`/`&mut self` receiver on `{}` (this build has references only to a struct, an enum, a number or a container)",
                                    res.ty_name(other)
                                ),
                            );
                            return;
                        }
                    },
                    (ReceiverKind::MutRef, other) => match ElemTy::of(store, other) {
                        Some(elem) if !elem.is_open() && !elem.owns_a_block() => Ty::PrimRef { elem, mutable: true },
                        _ if reference_pointee(other) => {
                            Ty::RefTo { pointee: store.intern_pointee(other), mutable: true }
                        }
                        _ => {
                            refusal(
                                diags,
                                f.name_span,
                                &format!(
                                    "a `&mut self` receiver on `{}` (this build has references only to a struct, an enum, a number or a container)",
                                    res.ty_name(other)
                                ),
                            );
                            return;
                        }
                    },
                    (_, other) => {
                        refusal(
                            diags,
                            f.name_span,
                            &format!(
                                "a `self` receiver on `{}` (a by-value receiver is of a struct or an enum)",
                                res.ty_name(other)
                            ),
                        );
                        return;
                    }
                };
                Some(ty)
            }
        };
        // A method's own parameters come after the impl's, in that order, because
        // that is the order an instantiation names them in: `impl Buffer { fn
        // format<I: Integer>(…) }` is `<Buffer, I>` at a call, and the impl's
        // parameters keep the positions `self_ty` already refers to.
        let mut method_params = res.params(impl_def).to_vec();
        if !f.generics.params.is_empty() {
            // The block's parameters are in scope in a method-generic's bound, at
            // the positions they hold in the call's list: `impl<T> Rc<T> { fn
            // extend<I: IntoIterator<Item = T>>(…) }` names `T`.
            let enclosing = method_params.clone();
            let Some(own) = generic_params(store, res, module, &f.generics, Some(self_ty), trait_def, &enclosing, false, diags) else { continue };
            method_params.extend(own);
        }
        // A method's `where` clause constrains its own parameters and the impl's
        // alike — `fn f<I>(iter: I) where I: IntoIterator` on an `impl<T>` block —
        // so it folds into the parameter set the call is instantiated from.
        if where_bounds(store, res, module, &f.generics, &mut method_params, Some(self_ty), trait_def, &bindings, diags).is_none() {
            continue;
        }
        // A prelude `Deref`/`DerefMut` impl binds `Target` into the dereference row
        // rather than into a user binding row, so the block's own scope names it
        // here: `fn deref(&self) -> &Self::Target` is the signature a crate writes,
        // and the answer is the `target` this block gave.
        if let (Some(target), Some(def)) = (target, trait_def) {
            let is_deref = res.trait_of(def).is_some_and(|decl| decl.prelude && matches!(decl.name.as_str(), "Deref" | "DerefMut"));
            if is_deref && !bindings.iter().any(|(name, _)| name == "Target") {
                bindings.push(("Target".to_owned(), target));
            }
        }
        // A method is declared by its `impl` block, so the block's own block is the
        // scope its signature and its body read: a body's `impl Point` names that
        // body's `Point`, and so do the methods the block declares — including the
        // ones a derive wrote, which the body never spelled.
        if let Some(owner) = res.nested.get(&impl_def).copied() {
            res.nested.insert(def, owner);
        }
        let method_scope = Scope {
            params: &method_params,
            self_ty: Some(self_ty),
            self_trait: trait_def,
            bindings: &bindings,
            owner: res.nested.get(&def).copied(),
            blocks: res.block_scoped.get(&def).copied().into_iter().collect(),
        };
        let Some(sig) = signature_of(store, res, module, def, f, receiver_ty, &method_scope, span, diags) else { continue };
        // What the trait asks for is a signature, not just a name: rustc's E0050
        // for a parameter count that differs, E0053 for a receiver or a type that
        // does. Only what this build can name is compared — the trait's shapes are
        // substituted into the impl's scope, and a piece that still holds a
        // parameter afterwards (a method-generic like `hash<H>`, a projection the
        // instantiation settles) has no shared spelling on the two sides, so it is
        // skipped rather than guessed at.
        if let Some(trait_def) = trait_def {
            // The glue traits and the operator rows are compared elsewhere: a
            // `Deref` row's return is the placeholder its `Target` binding answers,
            // and an operator's is checked against the `Output` the block bound.
            let skipped = res
                .trait_of(trait_def)
                .is_some_and(|decl| decl.prelude || is_operator_trait(&decl.name));
            if let Some(trait_decl) = res.trait_of(trait_def).cloned().filter(|_| !skipped) {
                if let Some((expected_receiver, expected_params, expected_ret)) =
                    trait_member_signature(store, res, &trait_decl, &f.name)
                {
                    let mut subst: Vec<Ty> = Vec::with_capacity(1 + trait_args.len());
                    subst.push(self_ty);
                    subst.extend(trait_args.iter().copied());
                    let mut wrong = String::new();
                    if let (Some(expected), Some(written)) = (expected_receiver, f.receiver.as_ref().map(|r| r.kind)) {
                        if expected != written {
                            wrong = format!("expected `{}`", receiver_word(expected));
                        }
                    }
                    // The receiver occupies `params[0]` of the impl's signature and
                    // is carried beside the parameters by the trait's, so the count
                    // the trait asks for is its parameters plus that one. rustc
                    // counts it too: `fn clone_from(&mut self, &Self)` in a block
                    // that wrote only the receiver is "has 1 parameter ... has 2".
                    let skip = usize::from(f.receiver.is_some());
                    let written_params = sig.params.len();
                    let expected_params_count = expected_params.len() + usize::from(expected_receiver.is_some());
                    if wrong.is_empty() && written_params != expected_params_count {
                        diags.error(
                            Code::METHOD_PARAM_COUNT,
                            f.name_span,
                            format!(
                                "method `{}` has {} parameters but the declaration in trait `{}::{}` has {}",
                                f.name, written_params, trait_decl.name, f.name, expected_params_count
                            ),
                        );
                        continue;
                    }
                    // A block may write more trait arguments than this build's
                    // declaration has parameters: `impl PartialEq<Effects> for
                    // Style` names an `Rhs` the modelled `PartialEq` declares no
                    // parameter for, so its `eq(&self, other: &Self)` is a shape
                    // substituted with `Self` where rustc substitutes `Rhs`. The
                    // count and the receiver are still the trait's; the types are
                    // not comparable, so they are left uncompared rather than
                    // reported as the block's mistake.
                    let undeclared_argument = trait_args.len() > res.params(trait_def).len().saturating_sub(1);
                    if wrong.is_empty() && !undeclared_argument {
                        // Which pieces read a projection, read before the
                        // substitution below takes the store mutably.
                        let projected: Vec<bool> =
                            expected_params.iter().map(|param| mentions_projection(store, *param)).collect();
                        // `TryFrom` and `TryInto` are synthesised before
                        // `core::result::Result` exists — their row is written the
                        // first time a bound or an impl names them — so the return
                        // this build carries for them is a placeholder and says
                        // nothing about the impl's `Result<…>`. The impl's own
                        // signature is what a call runs, so it is left uncompared
                        // rather than reported as the block's mistake.
                        let projected_ret = mentions_projection(store, expected_ret)
                            || (trait_decl.builtin && matches!(trait_decl.name.as_str(), "TryFrom" | "TryInto"));
                        let resolved: Vec<Ty> = expected_params
                            .iter()
                            .map(|param| res.subst_shape(store, *param, &subst))
                            .collect();
                        let resolved_ret = res.subst_shape(store, expected_ret, &subst);
                        let names = |ty: Ty| res.ty_name(ty).to_owned();
                        for ((expected, projected), written) in
                            resolved.iter().zip(projected.iter()).zip(sig.params[skip..].iter())
                        {
                            if *projected
                                || !comparable_shape(store, res, *expected)
                                || !comparable_shape(store, res, *written)
                            {
                                continue;
                            }
                            if expected != written {
                                wrong = format!("expected `{}`, found `{}`", names(*expected), names(*written));
                                break;
                            }
                        }
                        if wrong.is_empty()
                            && !projected_ret
                            && comparable_shape(store, res, resolved_ret)
                            && comparable_shape(store, res, sig.ret)
                            && resolved_ret != sig.ret
                        {
                            wrong = format!("expected `{}`, found `{}`", names(resolved_ret), names(sig.ret));
                        }
                    }
                    if !wrong.is_empty() {
                        diags.error(
                            Code::IMPLEMENTED_METHOD_TYPE,
                            f.name_span,
                            format!(
                                "method `{}` has an incompatible type for trait `{}`: {}",
                                f.name, trait_decl.name, wrong
                            ),
                        );
                        continue;
                    }
                }
            }
        }
        // rustc's E0053, for the rows that declare `Output`: the method returns
        // what the binding says or the impl does not implement the trait it
        // claims to.
        if let (Some(output), Some(trait_def)) = (output_binding, trait_def) {
            let declared = res.trait_of(trait_def).map(|decl| is_operator_trait(&decl.name)).unwrap_or(false);
            if declared && sig.ret != output {
                diags.error(
                    Code::IMPLEMENTED_METHOD_TYPE,
                    f.name_span,
                    format!(
                        "method `{}` has an incompatible type for trait `{}`: expected `{}`, found `{}`",
                        f.name,
                        res.trait_name(store, trait_def),
                        res.ty_name(output),
                        res.ty_name(sig.ret)
                    ),
                );
                continue;
            }
        }
        // A `const fn` written in an `impl` block is a body the fold may call —
        // `AtomicUsize::new` is one — and its def is the one the method row holds.
        if f.constness {
            if let Some(body) = res.const_fns.at(f.name_span.file.0, f.name_span.lo).cloned() {
                res.const_fn_bodies.insert(def, body);
            }
        }
        res.push_params(def, method_params.clone());
        res.sigs.push(def, sig.clone());
        res.push_method(Method {
            self_ty,
            impl_def,
            self_def: match res.head(self_ty) {
                Ty::Adt(def) => def,
                _ => impl_def,
            },
            // A method an `impl Trait for …` block writes is as visible as the trait
            // itself: rustc forbids a visibility qualifier there and makes the method
            // reachable wherever the trait is. An inherent method keeps what it was
            // written with.
            vis: match trait_def {
                Some(_) => Vis::Public,
                None => f.visibility.clone(),
            },
            at: module,
            params: boxed_method_params(params.clone(), method_params[params.len()..].to_vec()),
            trait_def,
            name: f.name.clone(),
            def,
            receiver: f.receiver.map(|receiver| receiver.kind),
            sig,
            provided: None,
        });
    }

    // A trait impl must provide every method and constant the trait declares
    // (E0046), with the receiver shape the trait asks for. The block's associated
    // type bindings were resolved above; a trait this build knows names at most
    // `Deref`'s `Target`, and the rest are refused by name rather than dropped.
    if let Some(trait_def) = trait_def {
        // A synthesised row's completeness was judged above against the
        // required/alternative sets; reading its declared methods here would
        // refuse the alternative shapes (`partial_cmp` for `PartialOrd`).
        if let Some(trait_decl) = res.trait_of(trait_def).cloned().filter(|decl| !decl.builtin || is_operator_trait(&decl.name)) {
            for required in &trait_decl.methods {
                // The block's own names, not the type's: one type may implement
                // one trait at two argument lists, and the other impl's method is
                // not this block's answer.
                //
                // A method rustc *provides* is one an impl may leave out, and this
                // build's own declaration of the trait names it only because it has
                // no default body to carry instead: `std::error::Error`'s
                // `description` is the pre-1.42 spelling of `source` and every impl
                // of the trait in rustc is empty. The same table licenses an impl to
                // *write* one (E0407), so it decides membership in both directions.
                // A method the declaration itself wrote a body for is provided for
                // the same reason, and the body it carries is the one the call runs.
                if !declared.iter().any(|name| name == &required.name)
                    && required.default.is_none()
                    && !trait_provided_members(&trait_decl.name).contains(&required.name.as_str())
                {
                    diags.error(
                        Code::MISSING_TRAIT_ITEM,
                        tree.self_ty_span,
                        format!(
                            "not all trait items implemented, missing: `{}` of trait `{}`",
                            required.name, trait_decl.name
                        ),
                    );
                }
            }
        }
    }

    // The constants are the same rule: an impl owes the value of every one the
    // declaration named, except the ones it gave a default — those are provided,
    // and a read of an omitted one folds the declaration's own initialiser with
    // `Self` bound to the implementing type.
    if let Some(trait_def) = trait_def {
        if let Some(trait_decl) = res.trait_of(trait_def).cloned() {
            for declared in &trait_decl.consts {
                if declared.default.is_some() {
                    continue;
                }
                if !tree.consts.iter().any(|constant| constant.name == declared.name) {
                    diags.error(
                        Code::MISSING_TRAIT_ITEM,
                        declared.span,
                        format!(
                            "not all trait items implemented, missing: `{}` of trait `{}`",
                            declared.name, trait_decl.name
                        ),
                    );
                }
            }
        }
    }

    // What the impl promises beyond its methods: `Deref`'s `Target`, and the
    // `drop` body glue calls. Both are keyed by the type's head, because a
    // generic impl's glue and its target are one row substituted at each use.
    if let Some(trait_def) = trait_def {
        // Only the language's own traits get glue or a dereference: a user
        // `trait Drop` shadows the prelude's name and implements nothing that a
        // scope end calls, which is rustc's reading too.
        let trait_name = res
            .trait_of(trait_def)
            .filter(|decl| decl.prelude)
            .map(|decl| decl.name.clone());
        match trait_name.as_deref() {
            Some(name @ ("Deref" | "DerefMut")) => {
                let method_name = match name {
                    "Deref" => "deref",
                    _ => "deref_mut",
                };
                let head = res.head(self_ty);
                let method = res
                    .methods
                    .iter()
                    .find(|method| {
                        method.trait_def == Some(trait_def) && method.name == method_name && res.head(method.self_ty) == head
                    })
                    .map(|method| method.def);
                // `Deref` names the associated type; `DerefMut` inherits it from
                // `Deref` and names only its method, which is rustc's shape.
                let needs_target = name == "Deref";
                match (method, target) {
                    (Some(method), target) if !needs_target || target.is_some() => res.derefs.push(DerefImpl {
                        self_ty,
                        target: target.unwrap_or(Ty::Unit),
                        method,
                        mutable: name == "DerefMut",
                    }),
                    _ => diags.error(
                        Code::MISSING_TRAIT_ITEM,
                        tree.self_ty_span,
                        format!("not all trait items implemented, missing: `{method_name}` or `Target` of trait `{name}`"),
                    ),
                }
            }
            Some("Drop") => {
                // Generic drop glue would have to be substituted per
                // instantiation, and a value's glue is one body: refused by name.
                if !params.is_empty() {
                    refusal(diags, tree.self_ty_span, "a generic `Drop` impl");
                    return;
                }
                let head = match res.head(self_ty) {
                    Ty::Adt(def) => def,
                    _ => impl_def,
                };
                // The method of *this* impl: two `Drop` impls in one crate are
                // two bodies, and looking the name up alone would give every type
                // the first one's glue.
                if let Some(method) = res
                    .methods
                    .iter()
                    .find(|method| {
                        method.trait_def == Some(trait_def)
                            && method.name == "drop"
                            && res.head(method.self_ty) == res.head(self_ty)
                    })
                    .map(|method| method.def)
                {
                    res.drops.push((head, method));
                }
            }
            _ => {}
        }
    }

    // The trait's supertraits are obligations here, at this impl's instantiation:
    // `trait U: Shl2<u8>` is a promise about the `Shl2` impl the impl of `U` owes.
    // Substituting them now — `Self` becomes the impl's type and the trait's own
    // parameters the arguments this header wrote — is what lets the post-pass ask
    // the question with the arguments an impl row is keyed by.
    let super_bounds = match trait_def.and_then(|def| res.trait_of(def).cloned()) {
        Some(decl) => {
            let mut subst: Vec<Ty> = Vec::with_capacity(1 + trait_args.len());
            subst.push(self_ty);
            subst.extend(trait_args.iter().copied());
            decl.supertraits
                .iter()
                .map(|supertrait| SuperTrait {
                    def: supertrait.def,
                    args: supertrait.args.as_ref().map(|args| {
                        args.iter().map(|arg| res.subst_shape(store, *arg, &subst)).collect()
                    }),
                    bindings: supertrait
                        .bindings
                        .iter()
                        .map(|(name, ty)| (name.clone(), res.subst_shape(store, *ty, &subst)))
                        .collect(),
                    written: supertrait.written,
                })
                .collect()
        }
        None => Vec::new(),
    };
    res.push_impl(ImplHeader {
        def: impl_def,
        trait_def,
        trait_lifetime_specific: tree.trait_lifetime_specific.clone(),
        self_ty,
        span,
        lists: impl_lists(params, trait_args, bindings, super_bounds),
        derived,
    });
}

/// The body a `trait` declared for a provided method, registered on every impl
/// that does not override it — rustc's rule, and the one every `Visitor` impl
/// leans on: a call to a method the impl left out runs the declaration's body with
/// `Self` bound to the implementing type.
///
/// That is one body per implementing type, which is what this build's
/// monomorphisation already produces for a generic function: the row a call finds
/// names the declaration's body, whose parameters are the trait's with `Self`
/// first, and the arguments the call instantiates it with are the implementing
/// type and the arguments the impl header wrote. An impl that *does* write the
/// method keeps its own row, which shadows this one exactly as an inherent method
/// shadows a trait's.
///
/// Read after every impl: a `trait` may be declared below the `impl` that leans on
/// it, and the row needs the declaration's bodies and the impl's header both.
fn register_provided_methods(res: &mut Resolution) {
    let headers: Vec<(DefId, DefId, Ty, Vec<Ty>)> = res
        .impls
        .iter()
        .filter_map(|header| header.trait_def.map(|trait_def| (header.def, trait_def, header.self_ty, header.trait_args().to_vec())))
        .collect();
    for (impl_def, trait_def, self_ty, trait_args) in headers {
        let Some(decl) = res.trait_of(trait_def).cloned() else { continue };
        if !decl.methods.iter().any(|method| method.default.is_some()) {
            continue;
        }
        // The declaration's body is a template over the trait's parameters, which
        // are `Self` and then the arguments this header wrote: a header that named
        // fewer (a parameter default this build could not fill) is one the impl
        // check already reported, and a row for it would instantiate at the wrong
        // arity.
        let arity = res.params(trait_def).len();
        if 1 + trait_args.len() != arity {
            continue;
        }
        let mut provided_args = Vec::with_capacity(arity);
        provided_args.push(self_ty);
        provided_args.extend(trait_args);
        let impl_params = res.params(impl_def).to_vec();
        let at = res.module_of(impl_def);
        let self_def = match res.head(self_ty) {
            Ty::Adt(def) => def,
            _ => impl_def,
        };
        for method in decl.methods.clone() {
            let Some(body_def) = method.default else { continue };
            // The block's own answer wins: an override is a body of its own and the
            // call runs it.
            if res.methods.iter().any(|row| row.impl_def == impl_def && row.name == method.name) {
                continue;
            }
            let Some(sig) = res.sig(body_def).cloned() else { continue };
            let own_params = res.params(body_def).get(arity..).unwrap_or(&[]).to_vec();
            res.push_method(Method {
                self_ty,
                impl_def,
                self_def,
                vis: Vis::Public,
                at,
                params: boxed_method_params(impl_params.clone(), own_params),
                trait_def: Some(trait_def),
                name: method.name.clone(),
                def: body_def,
                receiver: method.receiver,
                sig,
                provided: Some(provided_args.clone().into_boxed_slice()),
            });
        }
    }
}

/// The value a `trait` declared for a provided constant, registered on every
/// impl that does not write one — the constant half of [`register_provided_methods`],
/// and the rule a numeric trait states its derived sizes with: `const NUM_SIG_BITS:
/// i32 = Self::MANTISSA_DIGITS as i32 - 1;` is a value for every impl that only
/// says how many bits it has, and rustc reads the omitted one through the
/// implementing type.
///
/// The row is keyed to the implementing type like any written one, so a read
/// (`Self::NUM_SIG_BITS`, `<f64 as T>::NUM_SIG_BITS`, an array length) finds it
/// through the same lookup and inlines the declaration's initialiser with `Self`
/// bound to that type. Registration folds it once, which is only a shortcut: an
/// initialiser that does not fold here (one that names a constant of the
/// implementing type, written by an impl this pass has not folded yet) stays
/// inlined and is folded at its read.
fn register_provided_consts(store: &mut Store, res: &mut Resolution) {
    let headers: Vec<(DefId, DefId, Ty, Vec<Ty>)> = res
        .impls
        .iter()
        .filter_map(|header| header.trait_def.map(|trait_def| (header.def, trait_def, header.self_ty, header.trait_args().to_vec())))
        .collect();
    for (impl_def, trait_def, self_ty, trait_args) in headers {
        let Some(decl) = res.trait_of(trait_def).cloned() else { continue };
        if !decl.consts.iter().any(|constant| constant.default.is_some()) {
            continue;
        }
        // A header that named fewer arguments than the trait declares is one the
        // impl check already reported; a row for it would substitute at the wrong
        // arity.
        let arity = res.params(trait_def).len();
        if 1 + trait_args.len() != arity {
            continue;
        }
        // The block's own answer wins, in either spelling: an impl that writes the
        // constant has a row of this name for this type already.
        let omitted: Vec<(String, Ty, busty_syntax::ExprTree, Span)> = decl
            .consts
            .iter()
            .filter(|constant| constant.default.is_some())
            .filter(|constant| {
                !res.consts.iter().any(|row| {
                    row.trait_def == Some(trait_def)
                        && row.name == constant.name
                        && res.overlaps(store, row.self_ty, self_ty)
                })
            })
            .filter_map(|constant| {
                constant.default.clone().map(|default| (constant.name.clone(), constant.ty, default, constant.span))
            })
            .collect();
        if omitted.is_empty() {
            continue;
        }
        let at = res.module_of(trait_def);
        let impl_params = res.params(impl_def).to_vec();
        let mut args = Vec::with_capacity(1 + trait_args.len());
        args.push(self_ty);
        args.extend(trait_args);
        for (name, declared_ty, default, span) in omitted {
            // The declaration's type is written in the trait's parameter space, so
            // `Self` in it is the implementing type and a trait argument is the one
            // this header named.
            let ty = res.subst_ty(store, declared_ty, &args).unwrap_or(declared_ty);
            let mut seen = vec![(self_ty, name.clone())];
            let init = match const_expr(at, store, res, &default, self_ty, &mut seen) {
                Some(value) => ConstInit::Scalar(value),
                None => ConstInit::Inlined(default),
            };
            res.consts.push(ConstDef {
                name,
                self_ty,
                impl_params: impl_params.clone(),
                trait_def: Some(trait_def),
                public: true,
                ty,
                init,
                module: at,
                span,
            });
        }
    }
}

/// Walk the instantiation an `impl` header names, checking every bound the
/// declarations along it write: the header's own type, then the arguments it
/// carries, down to the leaves. `false` means a bound failed and a diagnostic was
/// reported, so the caller drops the impl.
/// Whether an obligation an impl owes holds there. A closed subject has to be
/// answered by an impl of the trait; an *open* one — the impl's own parameter, or a
/// type built from it — is discharged by the impl's header instead, which is
/// rustc's rule and `impl_header_bounds`' too: `impl<T: Sealed> Encode for T` and
/// `impl<T: Show> Sealed for Wrap<T> { type Buffer = T; }` both say so themselves.
/// [`obligation_holds`] for a bound written with type arguments: the same
/// header-bound rule, then the impls asked at the arguments the bound named.
/// A parameterised bound cannot be answered without them — every impl row of a
/// parameterised trait is keyed with an argument list, so a bare query fails for
/// a type that does implement the trait.
fn obligation_holds_args(store: &Store, res: &Resolution, subject: Ty, bound: DefId, args: &[Ty], own: &[GenericParam]) -> bool {
    // An open argument asks the obligation of *every* type at that position:
    // `trait G<R>: Add2<R>` makes `impl<R> G<R> for S` owe `S: Add2<R>` for all
    // `R`. Only a blanket impl (`impl<R> Add2<R> for S`) promises that; an impl
    // for one concrete instantiation (`impl Add2<i64> for S`) answers a question
    // nobody asked. Asking the impl rows with an open argument answered "yes"
    // from that row, because a subject the call has not settled is skipped there.
    if args.iter().any(|arg| !res.is_closed(*arg)) {
        if let Ty::Param(index) = subject {
            if let Some(mine) = own.get(index as usize) {
                let wrote = mine.bounds.iter().any(|declared| {
                    let bare = !mine.applied.iter().any(|(applied, _)| applied == declared);
                    (bare && implies_unargued(res, *declared, bound))
                        || mine.applied.iter().any(|(applied, at)| {
                            applied == declared
                                && *applied == bound
                                && at.len() == args.len()
                                && at.iter().zip(args).all(|(mine, asked)| mine == asked)
                        })
                });
                if wrote {
                    return true;
                }
            }
        }
        return res.impls.iter().any(|row| {
            if row.trait_def != Some(bound) || row.trait_args().len() != args.len() {
                return false;
            }
            // The row has to cover the *subject* as well as the trait: a blanket
            // `impl<R> Add2<R> for Other` promises nothing about `S`, and taking it
            // answered every open-argument obligation in the crate.
            let mut binds: Vec<Option<Ty>> = vec![None; row.params().len()];
            if !res.match_template(&store.pointees, row.self_ty, subject, &mut binds) && !res.match_template(&store.pointees, subject, row.self_ty, &mut binds) {
                return false;
            }
            if !res.solve_assoc_slots(&row.params(), own, &mut binds) {
                return false;
            }
            let filled: Vec<Ty> = binds.iter().map(|slot| slot.unwrap_or(Ty::Unit)).collect();
            if !res.bounds_hold(store, &row.params(), &filled) {
                return false;
            }
            row.trait_args()
                .iter()
                .zip(args)
                .all(|(wrote, asked)| matches!(wrote, Ty::Param(_) | Ty::ParamRef { .. }) || wrote == asked)
        });
    }
    if let Ty::Param(index) = subject {
        if let Some(mine) = own.get(index as usize) {
            let wrote = mine.bounds.iter().any(|declared| {
                let bare = !mine.applied.iter().any(|(applied, _)| applied == declared);
                (bare && implies_unargued(res, *declared, bound))
                    || mine.applied.iter().any(|(applied, at)| {
                        applied == declared && *applied == bound && at.len() == args.len() && at.iter().zip(args).all(|(mine, asked)| mine == asked)
                    })
            });
            if wrote {
                return true;
            }
        }
    }
    // A scalar satisfies the floor's formatting traits by construction — `Display`
    // and `Debug` are the formatter leaves, not rows in `res.impls`, and `Hash` is
    // the same for every scalar but a float — so a supertrait writing one of them
    // holds for a primitive subject with no impl row to find. `bound_holds_args`
    // has this shortcut; the obligation missed it, so `trait UInt: Display` with
    // `impl UInt for u32` was `E0277 the trait bound u32: Display is not satisfied`
    // while `println!("{}", 3u32)` compiled.
    //
    // The shortcut is taken *here* rather than by asking `bound_holds_in` the whole
    // question: that call carries no `own` parameters, and an obligation over a
    // generic impl needs them — `impl<T: Sealed> Enc for Wrap<T>` owes
    // `Wrap<T>: Sealed`, which is answered by the bound the impl wrote.
    if args.is_empty() && res.scalar(subject) {
        if let Some(decl) = res.trait_of(bound) {
            if matches!(decl.name.as_str(), "Debug" | "Display") {
                return true;
            }
            if decl.name == "Hash" && !matches!(res.head(subject), Ty::Float(_)) {
                return true;
            }
        }
    }
    res.implements_args(store, subject, bound, args, own, &[])
}

/// The binding the asking impl's own header wrote for `trait_def`'s `name`, at
/// the arguments the obligation asked: `impl<T: Add2<i64, Output = i64>> UInt for
/// T` says `T: Add2<i64, Output = i64>` itself, so no impl row has to answer the
/// supertrait's binding. A header bound at another instantiation
/// (`T: Add2<u8, Output = u8>`) says nothing about this one.
fn header_binding(header: &ImplHeader, trait_def: DefId, args: &[Ty], name: &str) -> Option<Ty> {
    let Ty::Param(index) = header.self_ty else { return None };
    let mine = header.params().get(index as usize)?;
    let wrote = mine
        .applied
        .iter()
        .any(|(def, at)| *def == trait_def && at.len() == args.len() && at.iter().zip(args).all(|(mine, asked)| mine == asked));
    if !wrote {
        return None;
    }
    mine.assoc
        .iter()
        .find(|bound| bound.trait_def == trait_def && bound.name == name)
        .map(|bound| bound.ty)
}

/// Whether a bound written with *no* argument list promises `wanted`: the same
/// trait when it takes no type parameters, or a supertrait reached through bounds
/// that themselves write no arguments. A trait that takes arguments is promised at
/// one instantiation by an argument list, which `implements_args` compares, so
/// `T: Carrier` (no list) does not discharge `T: Carrier<u8>`.
fn implies_unargued(res: &Resolution, declared: DefId, wanted: DefId) -> bool {
    if declared == wanted && trait_param_count(res, declared) == 0 {
        return true;
    }
    let mut stack = vec![declared];
    let mut seen: Vec<DefId> = Vec::new();
    while let Some(def) = stack.pop() {
        if seen.contains(&def) || seen.len() > 32 {
            continue;
        }
        seen.push(def);
        let Some(decl) = res.trait_of(def) else { continue };
        for bound in &decl.supertraits {
            if bound.args.as_ref().is_some_and(|args| !args.is_empty()) {
                continue;
            }
            if bound.def == wanted {
                return true;
            }
            stack.push(bound.def);
        }
    }
    false
}

/// Whether a trait's own declaration answers a bound on one of its associated
/// types: serde's delegation impls bind `type Error = A::Error` under
/// `where A: SeqAccess<'de>`, which owes `A::Error: Error`, and no impl of `Error`
/// keeps that promise — `trait SeqAccess<'de> { type Error: Error; }` is the
/// sentence that does. The subject has to be a projection whose carrier
/// implements the declaring trait — a bare parameter, which resolves through its
/// own bounds, or a concrete type, which resolves through this crate's rows — and
/// the declaration has to put the asked bound, or one implying it, on that same
/// name: `type Raw;` with no bound answers nothing, and a bound on a different
/// name is about a different projection.
fn assoc_bound_declared(store: &Store, res: &Resolution, subject: Ty, wanted: DefId, wanted_args: &[Ty]) -> bool {
    let (self_ty, trait_def, name) = match subject {
        Ty::Assoc(id) => match res.projection_row(id) {
            Some(row) => (row.self_ty, row.trait_def, row.name),
            None => return false,
        },
        Ty::AssocRef { assoc, .. } => match res.projection_row(assoc) {
            Some(row) => (row.self_ty, row.trait_def, row.name),
            None => return false,
        },
        _ => return false,
    };
    // A projection over a bare parameter exists only because a lookup through that
    // parameter's own bounds found the trait that declares the name, so the row is
    // the record of that promise and the carrier needs no second check. That is what
    // answers for `Self` too: inside `trait SeqAccess<'de> { type Error: Error; }`
    // the promise `Self::Error: Error` follows from `Self: SeqAccess` and the
    // declaration, and the trait's `Self` is the one carrier that never writes its
    // trait down as a bound.
    //
    // Any other carrier carries the same promise, for the same reason: a
    // declaration's bound on its associated type is kept by *every* type that
    // implements the trait, so `<S as Tr>::Name` has it for any `S: Tr`. The
    // narrowing to a bare parameter above was the safe half of that rule and it
    // left out the shape a real crate fell over: `IntoIterator`'s impls are the
    // `for` lowering's rather than rows, so `<Vec<T> as IntoIterator>::IntoIter`
    // has no impl row to be found in and the declaration is the only thing that
    // says its binding is an `Iterator`.
    match self_ty {
        Ty::Param(_) | Ty::ParamRef { .. } => {}
        other if res.implements(store, other, trait_def) => {}
        _ => return false,
    }
    res.assoc_decl_bound_holds(trait_def, name, wanted, wanted_args)
}

/// Whether every binding a candidate impl row writes on one of its parameters holds
/// for the argument the subject gave it.
///
/// `where I: Iterator<Item = T>` promises `T` is `I`'s item. The row applies on its
/// trait bounds alone unless that sentence is read, and the disagreement a caller
/// can make is the one the subject itself writes: `S<<Vec<u8> as
/// IntoIterator>::IntoIter, i64>` pins `T` to `i64` while the argument binds `u8` to
/// `Item`. rustc's E0271 refuses it; a row selected on `I: Iterator` alone accepts
/// it. Only a pin whose written value is one of the row's parameters is read here —
/// a concrete pin is a different question, answered where the bound is judged.
fn pins_disagree(store: &mut Store, res: &mut Resolution, subject: Ty, bound: DefId) -> Option<String> {
    let rows: Vec<(Ty, Vec<GenericParam>, Vec<(usize, AssocBound)>)> = res
        .impls
        .iter()
        .filter(|row| row.trait_def == Some(bound))
        .map(|row| {
            let params = row.params().to_vec();
            let pins = params
                .iter()
                .enumerate()
                .flat_map(|(index, param)| param.assoc.iter().cloned().map(move |pin| (index, pin)))
                .collect();
            (row.self_ty, params, pins)
        })
        .collect();
    for (self_ty, params, pins) in rows {
        let mut binds: Vec<Option<Ty>> = vec![None; params.len()];
        if !res.match_template(&store.pointees, self_ty, subject, &mut binds) {
            continue;
        }
        for (index, pin) in pins {
            let Ty::Param(slot) = pin.ty else { continue };
            let Some(held) = binds.get(slot as usize).copied().flatten() else { continue };
            let Some(arg) = binds.get(index).copied().flatten() else { continue };
            let Some(answer) = res.assoc_binding_for(store, arg, pin.trait_def, &[], &pin.name) else { continue };
            if answer != held {
                // rustc's own sentence for this: the argument resolves the binding
                // to one type and the row asks another, which is E0271 and not a
                // missing impl.
                return Some(format!(
                    "type mismatch resolving `<{} as {}>::{} == {}`: this instantiation binds `{}`",
                    res.ty_name(arg),
                    res.trait_name_of(pin.trait_def),
                    pin.name,
                    res.ty_name(held),
                    res.ty_name(answer)
                ));
            }
        }
    }
    None
}

fn obligation_holds(store: &Store, res: &Resolution, subject: Ty, bound: DefId, own: &[GenericParam]) -> bool {
    // Only a subject that *is* the impl's parameter is discharged by its header:
    // `impl<T: Sealed> Encode for T` says so itself. `impl<T: Sealed> Encode for
    // Wrap<T>` owes `Wrap<T>: Sealed`, which is a claim about the wrapper and only
    // an impl of `Sealed` for `Wrap` can answer it. A bound that names a supertrait
    // of the obligation discharges it too (`T: Sub`, `Sub: Sealed`).
    if assoc_bound_declared(store, res, subject, bound, &[]) {
        return true;
    }
    if let Ty::Param(index) = subject {
        if let Some(mine) = own.get(index as usize) {
            if mine.bounds.iter().any(|declared| res.implies(*declared, bound)) {
                return true;
            }
        }
    }
    res.implements_from(store, subject, bound, own)
}

/// The first parameter a type names, if it names one.
fn first_param(res: &Resolution, ty: Ty) -> Option<u32> {
    match ty {
        Ty::Param(index) => Some(index),
        Ty::Adt(_) | Ty::App(_) => match res.shape_of(ty) {
            Some((_, args)) => args.iter().find_map(|arg| first_param(res, *arg)),
            None => None,
        },
        Ty::Ref { def, .. } => first_param(res, Ty::Adt(def)),
        Ty::AppRef { app, .. } => first_param(res, Ty::App(app)),
        _ => None,
    }
}

/// How an obligation names its subject: a parameter by the name the impl gave it,
/// anything else by the type's own spelling.
fn obligation_name(store: &Store, res: &Resolution, subject: Ty, own: &[GenericParam]) -> String {
    // rustc names a projection instead of its shape: `A::Error` is the binding
    // that failed, and `{associated type}` names no type the program wrote.
    let (projection, suffix) = match subject {
        Ty::Assoc(id) => (Some(id), ""),
        Ty::AssocRef { assoc, mutable: false } => (Some(assoc), "&"),
        Ty::AssocRef { assoc, mutable: true } => (Some(assoc), "&mut "),
        _ => (None, ""),
    };
    if let Some(row) = projection.and_then(|id| res.projection_row(id)) {
        let name = store.get_str(row.name).unwrap_or_default();
        let head = match row.self_ty {
            Ty::Param(_) | Ty::ParamRef { .. } => obligation_name(store, res, row.self_ty, own),
            other => format!("<{} as {}>", res.ty_name(other), res.trait_name(store, row.trait_def)),
        };
        return format!("{suffix}{head}::{name}");
    }
    match first_param(res, subject) {
        Some(index) if matches!(subject, Ty::Param(_)) => own
            .get(index as usize)
            .map(|param| param.name.clone())
            .unwrap_or_else(|| res.ty_name(subject)),
        // A generic template is spelled with the parameters it takes, the way rustc
        // writes `<W<T> as Add2<i64>>`: the head alone names every instantiation at
        // once and drops the one fact the message is about.
        _ => match res.shape_of(subject) {
            Some((def, _)) if !res.params(def).is_empty() => {
                let listed: Vec<&str> = res.params(def).iter().map(|param| param.name.as_str()).collect();
                format!("{}<{}>", res.ty_name(subject), listed.join(", "))
            }
            _ => res.ty_name(subject),
        },
    }
}

/// Whether a type still names a parameter of the item it is written in.
fn names_parameter(res: &Resolution, ty: Ty) -> bool {
    first_param(res, ty).is_some()
}

/// Whether a type is, or points at, an associated type: a field of one — or of a
/// `Box` of one — has a layout only at an instantiation.
fn names_projection(store: &Store, res: &Resolution, ty: Ty) -> bool {
    match ty {
        Ty::Assoc(_) | Ty::AssocRef { .. } => true,
        Ty::Box(id) | Ty::Ptr(id) => store.pointee_of(id).is_some_and(|pointee| names_projection(store, res, pointee)),
        // A projection anywhere inside a field's type moves what the field *is*
        // into the instantiation: `Option<T::Buffer>` is two bytes for a `bool`
        // binding and sixteen for a `String` one, and the layout this build
        // computes is the template's.
        Ty::Array { elem, .. }
        | Ty::Slice { elem, .. }
        | Ty::Vec { elem }
        | Ty::Option { elem } => names_projection(store, res, elem.ty(store)),
        | Ty::BoxSlice { elem } => names_projection(store, res, elem.ty(store)),
        Ty::Adt(_) | Ty::App(_) | Ty::Ref { .. } | Ty::AppRef { .. } => {
            res.shape(ty).is_some_and(|(_, args)| args.iter().any(|arg| names_projection(store, res, *arg)))
        }
        _ => false,
    }
}

/// Whether a type this build can name holds no borrow: a `'static` promise is
/// exactly that here, because a reference is the only borrowed thing the language
/// has. A struct or an enum is one when every field is, which is a walk over the
/// fields' own types — a reference field is refused as a type (`E0106`) only when
/// the declaration writes a lifetime, and `struct S { x: &i64 }` writes none.
fn is_static_ty(store: &Store, res: &Resolution, ty: Ty) -> bool {
    is_static_seen(store, res, ty, &mut Vec::new())
}

fn is_static_seen(store: &Store, res: &Resolution, ty: Ty, seen: &mut Vec<DefId>) -> bool {
    match ty {
        Ty::Ref { .. } | Ty::PrimRef { .. } | Ty::Slice { .. } | Ty::Str => false,
        Ty::Adt(def) => {
            // A type that contains itself through a `Box` is the shape every linked
            // list is, and asking again is how this walk would never end.
            if seen.contains(&def) {
                return true;
            }
            seen.push(def);
            let answer = match res.adt(def) {
                Some(adt) => adt
                    .variants
                    .iter()
                    .flat_map(|variant| variant.fields.iter())
                    .all(|field| is_static_seen(store, res, field.ty, seen)),
                None => true,
            };
            seen.pop();
            answer
        }
        Ty::App(id) => match res.apps.get(id as usize) {
            Some((def, _)) => is_static_seen(store, res, Ty::Adt(*def), seen),
            None => true,
        },
        // A binding that still names a type parameter: whether it is `'static`
        // depends on the instantiation, and a parameter cannot carry a `'static`
        // bound here, so nothing can show the promise holds.
        Ty::Param(_) | Ty::GenVar(_) | Ty::Assoc(_) | Ty::ParamRef { .. } | Ty::AssocRef { .. } => false,
        Ty::Vec { elem } | Ty::Option { elem } => is_static_seen(store, res, elem.ty(store), seen),
        Ty::Ptr(id) | Ty::Box(id) => store
            .pointee_of(id)
            .map(|pointee| is_static_seen(store, res, pointee, seen))
            .unwrap_or(true),
        _ => true,
    }
}

fn impl_header_bounds(
    store: &mut Store,
    res: &Resolution,
    ty: Ty,
    own: &[GenericParam],
    span: Span,
    diags: &mut Diags,
) -> bool {
    let Some((template, args)) = res.shape_of(ty) else { return true };
    let declared = res.params(template).to_vec();
    for (param, arg) in declared.iter().zip(args.iter()) {
        for (bound, bound_args) in res.param_bounds(param) {
            let satisfied = match arg {
                // An open argument is the impl's own parameter, and it satisfies the
                // bound only by declaring it.
                Ty::Param(open) => own.get(*open as usize).is_some_and(|mine| mine.bounds.contains(&bound)),
                concrete => res.bound_holds_in(store, *concrete, bound, bound_args, &args),
            };
            if !satisfied {
                let arg_name = obligation_name(store, res, *arg, own);
                diags.error(
                    Code::TRAIT_NOT_IMPLEMENTED,
                    span,
                    format!("the trait bound `{arg_name}: {}` is not satisfied", res.bound_name(bound, bound_args, &declared)),
                );
                return false;
            }
        }
        if !impl_header_bounds(store, res, *arg, own, span, diags) {
            return false;
        }
    }
    true
}

/// The obligations a trait's own parameters put on an `impl` header: with
/// `trait Carrier<K: Kernel>`, `impl<K> Carrier<K> for u64` owes `K: Kernel`, and
/// answers it only by writing the bound itself — rustc's rule for an impl header,
/// and the reason a missing bound here is `E0277` at the header rather than a
/// surprise at a call.
fn trait_arg_bounds(
    store: &mut Store,
    res: &mut Resolution,
    trait_def: DefId,
    args: &[Ty],
    subject: Ty,
    own: &[GenericParam],
    span: Span,
    diags: &mut Diags,
) -> bool {
    let declared = res.params(trait_def).to_vec();
    for (param, arg) in declared.iter().skip(1).zip(args.iter()) {
        // `trait C<K: Add2<K, Output = K>>`: the binding is part of what the
        // parameter promises, and the impl that answers has to keep it. Reading
        // the bound without it accepted a type whose operator answers another type.
        // Between `Self` and the traits drawn from `params` the first is parameter 0 —
        // and `store` is needed to re-read one argument at a time.
        let mut subst: Vec<Ty> = Vec::with_capacity(args.len() + 1);
        subst.push(subject);
        subst.extend(args.iter().copied());
        for assoc in &param.assoc {
            let wrote: Vec<Ty> = param
                .applied
                .iter()
                .find(|(def, _)| *def == assoc.trait_def)
                .map(|(_, at)| at.iter().map(|arg| res.subst_shape(store, *arg, &subst)).collect())
                .unwrap_or_default();
            let wanted = res.subst_shape(store, assoc.ty, &subst);
            let answered = match arg {
                // An open argument is answered by the asking impl's own header
                // bound, when it writes the same binding.
                Ty::Param(open) => own.get(*open as usize).and_then(|mine| {
                    mine.assoc
                        .iter()
                        .find(|mine_bound| mine_bound.trait_def == assoc.trait_def && mine_bound.name == assoc.name)
                        .map(|mine_bound| mine_bound.ty)
                }),
                concrete => res.assoc_binding_for(store, *concrete, assoc.trait_def, &wrote, &assoc.name),
            };
            let arg_name = match arg {
                Ty::Param(open) => own
                    .get(*open as usize)
                    .map(|p| p.name.clone())
                    .unwrap_or_else(|| res.ty_name(*arg)),
                other => res.ty_name(*other),
            };
            match answered {
                Some(found) if found == wanted => {}
                Some(_) => {
                    diags.error(
                        Code::ASSOC_TYPE_MISMATCH,
                        span,
                        format!(
                            "type mismatch resolving `<{arg_name} as {}>::{} == {}`",
                            res.bound_name(assoc.trait_def, &wrote, &declared),
                            assoc.name,
                            res.ty_name(wanted)
                        ),
                    );
                    return false;
                }
                // No impl of the trait exists in this crate: the build answers it
                // itself, and there is no row to disagree with.
                None if !res.impls.iter().any(|row| row.trait_def == Some(assoc.trait_def)) => {}
                // Nothing in the crate binds the name for this argument, so the
                // promise is not kept: rustc's E0277 on the parameter's bound.
                None => {
                    diags.error(
                        Code::TRAIT_NOT_IMPLEMENTED,
                        span,
                        format!(
                            "the trait bound `{arg_name}: {}` is not satisfied: nothing binds `{}` for this instantiation",
                            res.bound_name(assoc.trait_def, &wrote, &declared),
                            assoc.name
                        ),
                    );
                    return false;
                }
            }
        }
        for (bound, bound_args) in res.param_bounds(param) {
            let satisfied = match arg {
                Ty::Param(open) => own.get(*open as usize).is_some_and(|mine| mine.bounds.contains(&bound)),
                concrete => res.bound_holds_in(store, *concrete, bound, bound_args, args),
            };
            if !satisfied {
                let arg_name = obligation_name(store, res, *arg, own);
                diags.error(
                    Code::TRAIT_NOT_IMPLEMENTED,
                    span,
                    format!("the trait bound `{arg_name}: {}` is not satisfied", res.bound_name(bound, bound_args, &declared)),
                );
                return false;
            }
        }
    }
    true
}

/// The head def of a type, for a diagnostic that wants the declaration's name.
fn self_ty_head(ty: Ty) -> DefId {
    match ty {
        Ty::Adt(def) | Ty::Ref { def, .. } => def,
        _ => 0,
    }
}

/// The bucket an impl's self type belongs to when coherence looks for a partner.
///
/// A `Nominal` head is the type constructor `overlaps_direction` has to match
/// against the other side; a `Plain` one has no constructor to match, so only an
/// identical self type can overlap it; `Blanket` is `impl … for T`, whose
/// parameter admits every type and so still meets every impl of its trait.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum ImplHead {
    Blanket,
    Nominal(DefId),
    Plain(Ty),
}

/// Two impls of one trait conflict when their self types describe the same type and
/// the reading impl's bounds can hold for the arguments they took: rustc's E0119.
///
/// Every impl of a trait used to be compared with every later impl of that trait,
/// which is quadratic in the crate: a generated crate with 14 thousand impls spent
/// minutes here before the front end could finish. The pairs that can conflict are
/// the ones that share a nominal head, plus every pair a blanket impl is in, so
/// the impls are bucketed by that head first. The pairs are then visited in the
/// order the flat loop visited them — an index ascending, its partner ascending —
/// so a refusal is still reported for the same pair of impls as before.
fn check_coherence(store: &Store, res: &Resolution, diags: &mut Diags) {
    let headers = res.impls.clone();
    let head = |ty: Ty| match ty {
        Ty::Param(_) => ImplHead::Blanket,
        // A container whose element is the impl's own parameter reaches every
        // instantiation of itself — `impl<T> Tag for Option<T>` meets
        // `impl Tag for Option<i64>` — and has no nominal def to bucket under, so
        // it is a blanket candidate like a bare parameter. Filing it under its own
        // `Plain` head paired it with nothing, and the conflicting pair was
        // accepted silently (rustc's E0119) on both the array and the container
        // arms.
        Ty::Array { elem, .. } | Ty::Vec { elem } | Ty::Option { elem } if elem.is_open() => ImplHead::Blanket,
        other => match res.shape_of(other) {
            Some((def, _)) => ImplHead::Nominal(def),
            None => ImplHead::Plain(other),
        },
    };
    let heads: Vec<ImplHead> = headers.iter().map(|row| head(row.self_ty)).collect();
    let mut buckets: HashMap<(DefId, ImplHead), Vec<usize>> = HashMap::new();
    let mut in_trait: HashMap<DefId, Vec<usize>> = HashMap::new();
    for (index, row) in headers.iter().enumerate() {
        let Some(trait_def) = row.trait_def else { continue };
        in_trait.entry(trait_def).or_default().push(index);
        // A blanket impl is filed under its own head too, so an impl declared
        // *after* one still finds it: the pair was visited only when the blanket
        // came first, and `impl Tag for Option<i64>` written above
        // `impl<T> Tag for Option<T>` was accepted silently (rustc's E0119).
        buckets.entry((trait_def, heads[index])).or_default().push(index);
    }
    let bucket = |trait_def: DefId, head: ImplHead| buckets.get(&(trait_def, head)).map(Vec::as_slice).unwrap_or(&[]);
    for (index, one) in headers.iter().enumerate() {
        let Some(trait_def) = one.trait_def else { continue };
        // A blanket impl reaches every type, so it is paired with the whole trait
        // rather than with a head of its own; every other impl is paired with its
        // own head and with the blanket ones.
        let mut partners: Vec<usize> = if heads[index] == ImplHead::Blanket {
            in_trait.get(&trait_def).map(Vec::as_slice).unwrap_or(&[]).iter().copied().filter(|other| *other > index).collect()
        } else {
            bucket(trait_def, heads[index]).iter().copied().filter(|other| *other > index).collect()
        };
        if heads[index] != ImplHead::Blanket {
            partners.extend(bucket(trait_def, ImplHead::Blanket).iter().copied().filter(|other| *other > index));
            partners.sort_unstable();
        }
        for other_index in partners {
            let other = &headers[other_index];
            // An `impl` whose written trait argument this build could not name is
            // not an impl that wrote none: what it wrote is the only record of the
            // type it means, and it is all coherence has. Two such impls conflict
            // exactly when they wrote the same arguments — `AsRef<dyn Error>` twice
            // is one impl of one type, rustc's E0119 — and a pair that wrote
            // different ones is two types rustc tells apart, so the header being
            // argument-less on both sides is not a conflict. `anyhow` writes
            // `AsRef<dyn Error>` beside `AsRef<dyn Error + Send + Sync>`.
            let written_one = res.written_open_args(one.def);
            let written_other = res.written_open_args(other.def);
            if (written_one.is_some() || written_other.is_some()) && written_one != written_other {
                continue;
            }
            // Two impls of one trait on one type conflict only where their trait
            // *arguments* can be one type too: `impl Extend<u8> for S` and
            // `impl Extend<i64> for S` are two legal impls in rustc.
            if !res.trait_args_meet(store, &one.trait_args(), &one.params(), &other.trait_args(), &other.params()) {
                continue;
            }
            // A trait argument that *is* the impl's own self type is not a second
            // question: `impl<T> Borrow<T> for T` names one type twice, so a
            // partner meets that position exactly when its own argument is its
            // self type too. Without this, the arguments were compared on their
            // own and `T` "met" `[u8]` while the self types had already said
            // `T = Vec<u8>` — which made rustc's real pair
            // (`impl Borrow<[u8]> for Vec<u8>`) look like E0119.
            if !self_type_arguments_meet(one, other) {
                continue;
            }
            if res.overlaps_with(store, one.self_ty, &one.params(), other.self_ty, &other.params()) {
                // rustc names the container the two impls disagree on, which is the
                // closed side wherever there is one: `impl<T> Tag for Option<T>`
                // beside `impl Tag for Option<i64>` is "for type `Option<i64>`",
                // not for the template that matched it.
                let named = if matches!(other.self_ty, Ty::Param(_)) || open_head(other.self_ty) {
                    one.self_ty
                } else {
                    other.self_ty
                };
                diags.error(
                    Code::CONFLICTING_IMPL,
                    other.span,
                    format!(
                        "conflicting implementations of trait `{}` for type `{}`",
                        res.trait_name(store, trait_def),
                        res.ty_name(named)
                    ),
                );
                break;
            }
        }
    }
}

/// Whether two impls whose trait arguments are compared can agree at every
/// position where an argument *is* the impl's own self type.
///
/// `impl<T> Borrow<T> for T` writes the same type twice: whatever the two self
/// types match to, the argument is that type as well, so a partner meets it at
/// that position only if its own argument is its own self type too. Compared on
/// their own, the arguments said `T` meets `[u8]` while the self types had
/// already fixed `T = Vec<u8>` — which turned rustc's legal pair
/// (`impl Borrow<[u8]> for Vec<u8>` beside it) into E0119.
fn self_type_arguments_meet(one: &ImplHeader, other: &ImplHeader) -> bool {
    one.trait_args()
        .iter()
        .zip(other.trait_args().iter())
        .all(|(left, right)| (*left == one.self_ty) == (*right == other.self_ty))
}

/// One associated constant: its declared type, and its initialiser folded.
///
/// An `impl`'s constant is checked the way rustc checks one — a body must exist,
/// a constant the trait does not declare is `E0438`, a declared type the trait
/// disagrees with is `E0326`, and a value that does not fit the type is `E0308` —
/// because a constant is inlined at every use, and an unchecked one would put a
/// `bool` where a length is read.
/// A trait's declared type read through the impl block that is being registered:
/// `const WIDTH: Self::T` with `type T = u32` beside it is `u32`. The block's
/// bindings are declared after its constants, which is why the written
/// `type T = …` is read here rather than looked up in a table that does not have
/// it yet. `None` means the type names no projection this block binds.
fn bound_by_the_block(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    ty: Ty,
    block: &[busty_syntax::AssocTypeTree],
    params: &[GenericParam],
    self_ty: Ty,
    diags: &mut Diags,
) -> Option<Ty> {
    match ty {
        Ty::Assoc(id) => {
            let row = res.projection_row(id)?;
            let wanted = store.get_str(row.name)?;
            let declared = block.iter().find(|binding| binding.name == wanted)?;
            let scope = Scope::plain(params, Some(self_ty));
            ty_of(store, res, module, &declared.ty, &scope, "the type of a binding", declared.span, diags)
        }
        Ty::AssocRef { assoc, mutable } => {
            let inner = bound_by_the_block(store, res, module, Ty::Assoc(assoc), block, params, self_ty, diags)?;
            match inner {
                Ty::Adt(def) => Some(Ty::Ref { def, mutable }),
                other => Some(other),
            }
        }
        Ty::App(app) => {
            let (def, args) = res.apps.get(app as usize).map(|(d, a)| (*d, a.to_vec()))?;
            let mut out = Vec::with_capacity(args.len());
            let mut changed = false;
            for arg in args {
                let read = bound_by_the_block(store, res, module, arg, block, params, self_ty, diags)?;
                changed |= read != arg;
                out.push(read);
            }
            if changed {
                res.instantiate(store, def, &out).map(Ty::Adt)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn register_const(
    module: ModuleId,
    store: &mut Store,
    res: &mut Resolution,
    constant: &ConstTree,
    self_ty: Ty,
    params: &[GenericParam],
    trait_def: Option<DefId>,
    // The block's own `type T = u32` declarations. A constant is registered
    // before them, because a binding's length may read one, so a declared type
    // written as a projection is read through these rather than through the table.
    block: &[busty_syntax::AssocTypeTree],
    diags: &mut Diags,
) {
    if res
        .consts
        .iter()
        .any(|seen| seen.name == constant.name && seen.trait_def == trait_def && res.overlaps(store, seen.self_ty, self_ty))
    {
        diags.error(
            Code::DUPLICATE_ASSOC_CONST,
            constant.name_span,
            format!("duplicate definitions with name `{}`", constant.name),
        );
        return;
    }
    // The trait's declaration says what this constant promises: whether it exists
    // at all, and what type it has. A trait a dependency declares carries neither
    // here — its image has names and no signatures — so an impl of one is
    // registered on its own terms rather than judged against a declaration this
    // build cannot read.
    let foreign_declaration = trait_def.and_then(|def| res.trait_of(def)).is_some_and(|decl| decl.foreign.is_some());
    let declared = match foreign_declaration {
        true => None,
        false => trait_def
            .and_then(|def| res.trait_of(def))
            .and_then(|decl| decl.consts.iter().find(|declared| declared.name == constant.name).cloned()),
    };
    if let Some(trait_def) = trait_def {
        if declared.is_none() && !foreign_declaration {
            diags.error(
                Code::CONST_NOT_MEMBER,
                constant.name_span,
                format!(
                    "const `{}` is not a member of trait `{}`",
                    constant.name,
                    res.trait_name(store, trait_def)
                ),
            );
            return;
        }
    }
    if constant.value.is_none() {
        // rustc's "associated constant in `impl` without body": code-less there,
        // carried under this build's one code for such errors.
        diags.error(
            Code::LITERAL_OUT_OF_RANGE,
            constant.name_span,
            format!("associated constant in `impl` without body (`{}`)", constant.name),
        );
        return;
    }
    let scope = Scope::plain(params, Some(self_ty));
    let Some(ty) = ty_of(store, res, module, &constant.ty, &scope, &format!("the type of `{}`", constant.name), constant.span, diags)
    else {
        return;
    };
    if let Some(declared) = &declared {
        // The trait declares the constant's type in its own parameter space:
        // `const WIDTH: Self::T` is a projection whose `Self` is the impl's type,
        // so it is read through that type before the two are compared. Comparing
        // the projection itself refused `impl Spec for S { type T = u32; const
        // WIDTH: u32 = 4; }`, which rustc accepts.
        let declared_ty = match bound_by_the_block(store, res, module, declared.ty, block, params, self_ty, diags) {
            Some(ty) => ty,
            None => res.subst_ty(store, declared.ty, &[self_ty]).unwrap_or(declared.ty),
        };
        if declared_ty != ty {
            diags.error(
                Code::IMPLEMENTED_CONST_TYPE,
                constant.name_span,
                format!(
                    "implemented const `{}` has an incompatible type for trait: expected `{}`, found `{}`",
                    constant.name,
                    res.ty_name(declared_ty),
                    res.ty_name(ty)
                ),
            );
            return;
        }
    }
    let mut looked_up = Vec::new();
    let folded = const_value(module, store, res, constant, self_ty, &mut looked_up);
    let init = match folded {
        Some(value) => {
            // The initialiser's value has to be one its declared type holds: a `bool`
            // folded into a `usize` constant is rustc's E0308, and every read of it — a
            // length, an arithmetic operand — would otherwise be checked against the
            // wrong type.
            let fits = match (&value, ty) {
                (ConstVal::Int(_), Ty::Int(_)) => true,
                (ConstVal::Float(_), Ty::Float(_)) => true,
                (ConstVal::Bool(_), Ty::Bool) => true,
                _ => false,
            };
            if !fits {
                let found = match value {
                    ConstVal::Int(_) => "an integer",
                    ConstVal::Float(_) => "a float",
                    ConstVal::Bool(_) => "`bool`",
                };
                diags.error(
                    Code::TYPE_MISMATCH,
                    constant.span,
                    format!("mismatched types: expected `{}`, found {found}", res.ty_name(ty)),
                );
                return;
            }
            ConstInit::Scalar(value)
        }
        // Not arithmetic, so there is nothing to fold: an aggregate value is built
        // where it is read, and the checker decides there whether the initialiser is
        // a constant expression or code that runs.
        None => match constant.value.clone() {
            Some(value) => ConstInit::Inlined(value),
            None => return,
        },
    };
    res.consts.push(ConstDef {
        name: constant.name.clone(),
        self_ty,
        impl_params: params.to_vec(),
        trait_def,
        // A trait impl's constant is as reachable as the trait is, and a trait this
        // crate declares is a surface the image publishes; an inherent one is
        // reached through the type and has to say `pub` itself.
        public: trait_def.is_some() || matches!(constant.visibility, Vis::Public),
        ty,
        init,
        module,
        span: constant.span,
    });
}

/// Fold a constant's initialiser: literals, unary negation, integer and float
/// arithmetic and comparison, `&&`/`||`, and a path to another constant of this
/// type (`Self::K`) or of a named type (`Point::K`). Anything else is `None`, and
/// registration keeps the initialiser for the checker to inline where the constant
/// is read rather than guessing a value here.
fn const_value(
    module: ModuleId,
    store: &Store,
    res: &Resolution,
    constant: &ConstTree,
    self_ty: Ty,
    seen: &mut Vec<(Ty, String)>,
) -> Option<ConstVal> {
    let _ = (&constant.ty, store);
    if seen.iter().any(|(owner, name)| *owner == self_ty && name == &constant.name) {
        return None;
    }
    seen.push((self_ty, constant.name.clone()));
    let value = constant.value.as_ref().and_then(|expr| const_expr(module, store, res, expr, self_ty, seen));
    seen.pop();
    value
}

/// The type a constant path's qualifier names, when registration can name it
/// without a diagnostic: `Self`, a primitive, or a path this crate declares.
fn const_owner(res: &Resolution, store: &Store, module: ModuleId, head: &str, self_ty: Ty) -> Option<Ty> {
    if head == "Self" {
        return Some(self_ty);
    }
    if let Some(int) = busty_store::IntTy::from_name(head) {
        return Some(Ty::Int(int));
    }
    if let Some(float) = busty_store::FloatTy::from_name(head) {
        return Some(Ty::Float(float));
    }
    match head {
        "bool" => Some(Ty::Bool),
        "char" => Some(Ty::Char),
        _ => res.lookup_type(store, module, head).map(Ty::Adt),
    }
}

/// The same, for a qualifier written as a type: `<u8 as Trait>::N`.
fn const_owner_src(res: &Resolution, store: &Store, module: ModuleId, src: &TySrc, self_ty: Ty) -> Option<Ty> {
    match src {
        TySrc::Named(head) => const_owner(res, store, module, head, self_ty),
        TySrc::Int(int) => Some(Ty::Int(*int)),
        TySrc::Float(float) => Some(Ty::Float(*float)),
        TySrc::Bool => Some(Ty::Bool),
        TySrc::Char => Some(Ty::Char),
        TySrc::Path(segments) => res.item_path(store, module, segments, false, Namespace::Type, Span::DUMMY).ok().map(Ty::Adt),
        TySrc::Ref { of, mutable } => match const_owner_src(res, store, module, of, self_ty)? {
            Ty::Adt(def) => Some(Ty::Ref { def, mutable: *mutable }),
            _ => None,
        },
        _ => None,
    }
}

fn const_expr(
    module: ModuleId,
    store: &Store,
    res: &Resolution,
    expr: &busty_syntax::ExprTree,
    self_ty: Ty,
    seen: &mut Vec<(Ty, String)>,
) -> Option<ConstVal> {
    use busty_syntax::{BinOp, UnOp};
    match &expr.kind {
        ExprKind::Int { value, .. } => Some(ConstVal::Int(value.get())),
        ExprKind::Bool(value) => Some(ConstVal::Bool(*value)),
        ExprKind::Float { value, .. } => Some(ConstVal::Float(*value)),
        ExprKind::Unary(UnOp::Neg, inner) => match const_expr(module, store, res, inner, self_ty, seen)? {
            ConstVal::Int(value) => Some(ConstVal::Int(-value)),
            ConstVal::Float(value) => Some(ConstVal::Float(-value)),
            ConstVal::Bool(_) => None,
        },
        ExprKind::Binary(op, left, right) => {
            let left = const_expr(module, store, res, left, self_ty, seen)?;
            let right = const_expr(module, store, res, right, self_ty, seen)?;
            match (op, left, right) {
                (BinOp::Add, ConstVal::Int(a), ConstVal::Int(b)) => Some(ConstVal::Int(a.checked_add(b)?)),
                (BinOp::Sub, ConstVal::Int(a), ConstVal::Int(b)) => Some(ConstVal::Int(a.checked_sub(b)?)),
                (BinOp::Mul, ConstVal::Int(a), ConstVal::Int(b)) => Some(ConstVal::Int(a.checked_mul(b)?)),
                (BinOp::Div, ConstVal::Int(a), ConstVal::Int(b)) => Some(ConstVal::Int(a.checked_div(b)?)),
                (BinOp::Rem, ConstVal::Int(a), ConstVal::Int(b)) => Some(ConstVal::Int(a.checked_rem(b)?)),
                // The bit forms a discriminant is commonly written with: flag
                // enums spell `1 << 3`, masks `A | B`.
                (BinOp::Shl, ConstVal::Int(a), ConstVal::Int(b)) => {
                    Some(ConstVal::Int(a.checked_shl(u32::try_from(b).ok()?)?))
                }
                (BinOp::Shr, ConstVal::Int(a), ConstVal::Int(b)) => {
                    Some(ConstVal::Int(a.checked_shr(u32::try_from(b).ok()?)?))
                }
                (BinOp::BitAnd, ConstVal::Int(a), ConstVal::Int(b)) => Some(ConstVal::Int(a & b)),
                (BinOp::BitOr, ConstVal::Int(a), ConstVal::Int(b)) => Some(ConstVal::Int(a | b)),
                (BinOp::BitXor, ConstVal::Int(a), ConstVal::Int(b)) => Some(ConstVal::Int(a ^ b)),
                (BinOp::Add, ConstVal::Float(a), ConstVal::Float(b)) => Some(ConstVal::Float(a + b)),
                (BinOp::Sub, ConstVal::Float(a), ConstVal::Float(b)) => Some(ConstVal::Float(a - b)),
                (BinOp::Mul, ConstVal::Float(a), ConstVal::Float(b)) => Some(ConstVal::Float(a * b)),
                (BinOp::Div, ConstVal::Float(a), ConstVal::Float(b)) => Some(ConstVal::Float(a / b)),
                (BinOp::Eq, a, b) => Some(ConstVal::Bool(a == b)),
                (BinOp::Ne, a, b) => Some(ConstVal::Bool(a != b)),
                (BinOp::Lt, ConstVal::Int(a), ConstVal::Int(b)) => Some(ConstVal::Bool(a < b)),
                (BinOp::Le, ConstVal::Int(a), ConstVal::Int(b)) => Some(ConstVal::Bool(a <= b)),
                (BinOp::Gt, ConstVal::Int(a), ConstVal::Int(b)) => Some(ConstVal::Bool(a > b)),
                (BinOp::Ge, ConstVal::Int(a), ConstVal::Int(b)) => Some(ConstVal::Bool(a >= b)),
                (BinOp::And, ConstVal::Bool(a), ConstVal::Bool(b)) => Some(ConstVal::Bool(a && b)),
                (BinOp::Or, ConstVal::Bool(a), ConstVal::Bool(b)) => Some(ConstVal::Bool(a || b)),
                _ => None,
            }
        }
        // A constant of this module by its bare name: `enum E { V = FLAG as i8 }`
        // is how a status code is declared next to the flag it stands for.
        ExprKind::Path(path) if path.segments.len() == 1 => {
            let def = res.lookup_value(store, module, &path.segments[0])?;
            let item = res.value_item(def)?;
            if item.is_static {
                return None;
            }
            let at = item.module;
            const_expr(at, store, res, &item.value, self_ty, seen)
        }
        ExprKind::Path(path) if path.segments.len() == 2 => {
            let (head, name) = (&path.segments[0], &path.segments[1]);
            let owner = const_owner(res, store, module, head, self_ty)?;
            // A primitive's own constant, as in `len_path_value`: no item declares
            // it, `$Signed::MAX.ilog10()` reads it, and an alias to the primitive
            // (`type Mask = u16;` then `Mask::MAX`) answers the same value.
            if let Some(bound) = busty_store::primitive_const(under_alias(res, owner), name) {
                return prim_const_value(bound);
            }
            let constant = res.const_by_name(owner, name)?;
            // A constant of the same type that is still being folded is a cycle:
            // rustc's E0391, refused here as "not a literal this build evaluates".
            // The pair is keyed by the impl's own type, because two impls may each
            // declare a constant of one name (`Integer::MAX_STR_LEN` is every
            // primitive's).
            if seen.iter().any(|(seen_ty, seen_name)| *seen_ty == constant.self_ty && seen_name == &constant.name) {
                return None;
            }
            match &constant.init {
                ConstInit::Scalar(value) => Some(*value),
                // An aggregate constant has no scalar for this one to fold into.
                ConstInit::Inlined(_) => None,
            }
        }
        // A call to a `const fn` of this crate: folded from the body it names, which
        // is what makes `const X: u32 = double(21);` a value rather than a refusal.
        ExprKind::Call(payload) if payload.callee.len() == 1 => {
            let mut values = Vec::with_capacity(payload.args.len());
            for arg in &payload.args {
                values.push(match const_expr(module, store, res, arg, self_ty, seen)? {
                    ConstVal::Int(value) => LenVal::Int(value),
                    ConstVal::Bool(value) => LenVal::Bool(value),
                    ConstVal::Float(_) => return None,
                });
            }
            match const_fn::call(res, &payload.callee[0], values, 0) {
                Ok(LenVal::Int(value)) => Some(ConstVal::Int(value)),
                Ok(LenVal::Bool(value)) => Some(ConstVal::Bool(value)),
                Ok(LenVal::Unit) | Err(_) => None,
            }
        }
        // A cast folds through the length folder's own cast, so the two folders
        // cannot disagree about what `as` keeps: `$Unsigned::MAX.ilog10() as
        // usize` is the shape that needs it.
        ExprKind::Cast(cast) => {
            let value = match const_expr(module, store, res, &cast.value, self_ty, seen)? {
                ConstVal::Int(value) => LenVal::Int(value),
                ConstVal::Bool(value) => LenVal::Bool(value),
                ConstVal::Float(_) => return None,
            };
            match len_cast(value, &cast.ty) {
                Ok(LenVal::Int(value)) => Some(ConstVal::Int(value)),
                Ok(LenVal::Bool(value)) => Some(ConstVal::Bool(value)),
                _ => None,
            }
        }
        // An integer's own `ilog10` (`$Unsigned::MAX.ilog10() as usize + 1` is
        // `itoa`'s `MAX_STR_LEN`): floor log10 of a folded receiver, which is
        // width-free. Zero has no log10 — rustc's const evaluation refuses it
        // there too, so the fold stops and the Inlined path names it.
        ExprKind::MethodCall(payload) if payload.name == "ilog10" && payload.args.is_empty() => {
            // `u128::MAX` folds to its bit pattern `-1` in an `i128`, whose
            // unsigned reading is the value `MAX` names; a signed receiver
            // that folded negative has no log10 and stops the fold.
            let unsigned_head = matches!(&payload.receiver.kind, ExprKind::Path(path) if path.segments.first().is_some_and(|head| head == "u128"));
            match const_expr(module, store, res, &payload.receiver, self_ty, seen)? {
                ConstVal::Int(value) if value > 0 || (unsigned_head && value < 0) => {
                    let mut rest = value as u128;
                    let mut digits = 0i128;
                    while rest >= 10 {
                        rest /= 10;
                        digits += 1;
                    }
                    Some(ConstVal::Int(digits))
                }
                _ => None,
            }
        }
        // `<u64 as Integer>::MAX_STR_LEN`: the trait names the constant, so the
        // path reads it even where two traits declare one of that name.
        ExprKind::QualifiedPath(path) => {
            let owner = const_owner_src(res, store, module, &path.self_ty, self_ty)?;
            // `<u8>::MAX`: no trait is named, so the primitive's own bound is
            // the value — the qualified spelling of the two-segment path above.
            if path.trait_path.is_empty() {
                if let Some(bound) = busty_store::primitive_const(under_alias(res, owner), &path.name) {
                    return prim_const_value(bound);
                }
            }
            let trait_def = res.trait_path(store, module, &path.trait_path.join("::"))?;
            let constant = res.const_in_trait(store, owner, trait_def, &path.name).first().copied()?.clone();
            if seen.iter().any(|(seen_ty, seen_name)| *seen_ty == constant.self_ty && seen_name == &constant.name) {
                return None;
            }
            match &constant.init {
                ConstInit::Scalar(value) => Some(*value),
                // An aggregate constant has no scalar for this one to fold into.
                ConstInit::Inlined(_) => None,
            }
        }
        _ => None,
    }
}

/// Pass 2, per item: resolve one body's paths against the complete registration.
pub fn resolve_body(store: &Store, res: &Resolution, owner: DefId, diags: &mut Diags) -> Option<DefId> {
    let _ = (store, res, diags);
    Some(owner)
}

/// Intern a `Ty` in the store's type surface. Used by the driver when it records
/// an impl row: the type a coherence key is computed in is the store's row, not a
/// copy in the resolver.
pub fn intern_adt(store: &mut Store, def: DefId) -> TyId {
    store.intern_ty(TyData { kind: TyKind::Adt, arg0: 0, arg1: 0, def })
}
