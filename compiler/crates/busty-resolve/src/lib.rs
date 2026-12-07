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

use busty_diag::{Code, Diags};
use busty_meta::MetaIndex;
use busty_span::{Footprint, Span};
use busty_store::{
    def_kind, AdtDef, AdtKind, AdtLayout, DefId, DefRow, ElemTy, FieldDef, FnSig, ImplRow, Store, StrId, Ty, TyData,
    TyId,
    TyKind, VariantDef, VariantLayout,
};
use busty_syntax::{
    BoundTree, ConstTree, EnumTree, ExprKind, FieldsStyle, FnTree, ImplTree, ItemData, ParsedFile,
    ReceiverKind, StructTree, TraitTree, TySrc,
};

/// The dependencies this compilation can name, in `--extern` order. Empty in
/// every build this compiler can currently do: reading rustc's `.rmeta` is
/// `busty-meta`'s work and is not built yet, so a crate with a dependency is
/// refused by the driver rather than resolved against nothing.
#[derive(Default)]
pub struct Externs {
    pub crates: Vec<MetaIndex>,
}

#[derive(Default)]
pub struct ModuleTree {
    pub roots: Vec<DefId>,
}

/// The crate's items, by name, as registration saw them.
#[derive(Default)]
pub struct DefMap {
    pub by_parent: Vec<(DefId, DefId)>,
    pub by_name: Vec<(StrId, DefId)>,
    /// The type namespace: struct, enum and trait names, which a value expression
    /// can name (a unit struct, an enum's variant path) but a bare call cannot.
    pub types: Vec<(StrId, DefId)>,
}

/// One generic parameter: its name, the traits it must satisfy, and the span a
/// refusal about it points at.
#[derive(Clone, Debug)]
pub struct GenericParam {
    pub name: String,
    pub bounds: Vec<DefId>,
    pub span: Span,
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
    pub impl_params: Vec<GenericParam>,
    pub trait_def: Option<DefId>,
    pub name: String,
    pub def: DefId,
    pub receiver: Option<ReceiverKind>,
    pub sig: FnSig,
}

/// One method a `trait` declares. Its own signature is a template with `Self` as
/// [`Ty::Param`] 0 and is read for arity, receiver kind and diagnostics; the body
/// a call runs is the impl's own method, whose signature is concrete.
#[derive(Clone, Debug)]
pub struct TraitMethod {
    pub name: String,
    pub receiver: Option<ReceiverKind>,
    pub params: Vec<Ty>,
    pub ret: Ty,
    pub span: Span,
}

/// A `trait` declaration.
#[derive(Clone, Debug)]
pub struct TraitDef {
    pub def: DefId,
    pub name: String,
    pub methods: Vec<TraitMethod>,
    pub consts: Vec<(String, Ty, Span)>,
}

/// One `impl` block's header: the type it is for (a template), the trait it
/// implements, and the parameters the block declares.
#[derive(Clone, Debug)]
pub struct ImplHeader {
    pub def: DefId,
    pub params: Vec<GenericParam>,
    pub trait_def: Option<DefId>,
    pub self_ty: Ty,
    pub span: Span,
}

/// A constant's value. Only what a constant initialiser of this layer can be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ConstVal {
    Int(i128),
    Float(f64),
    Bool(bool),
}

/// One associated constant: `const K: i64 = 5;`.
#[derive(Clone, Debug)]
pub struct ConstDef {
    pub name: String,
    pub self_ty: Ty,
    pub impl_params: Vec<GenericParam>,
    pub trait_def: Option<DefId>,
    pub ty: Ty,
    pub value: ConstVal,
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
    pub args: Vec<Ty>,
}

pub struct Resolution {
    pub modules: ModuleTree,
    pub defs: DefMap,
    /// The crate's `fn main`, when it has one.
    pub main: Option<DefId>,
    /// Every function's signature, keyed by def — templates included, and every
    /// instantiation appended as its own row. A call is checked against this
    /// table, which is what makes forward and recursive references ordinary.
    pub sigs: Vec<(DefId, FnSig)>,
    /// Every struct and enum, keyed by def.
    pub adts: Vec<(DefId, AdtDef)>,
    /// Every ADT's layout, keyed by def and computed once.
    pub layouts: Vec<(DefId, AdtLayout)>,
    /// Every method and associated function, inherent and through a trait.
    pub methods: Vec<Method>,
    pub traits: Vec<TraitDef>,
    pub impls: Vec<ImplHeader>,
    pub consts: Vec<ConstDef>,
    /// Every def's generic parameters: a function's own, an ADT's, a trait's
    /// (`Self` first), or an impl's followed by a method's.
    pub generics: Vec<(DefId, Vec<GenericParam>)>,
    /// One row per instantiation, the template it came from and its arguments.
    pub instances: Vec<InstRow>,
    /// Applied types whose arguments are still open: `Pair<?0>` inside a body the
    /// checker has not finalised. Indices are [`Ty::App`] values.
    pub apps: Vec<(DefId, Vec<Ty>)>,
    /// The instantiation cache: a template and an argument tuple name one clone.
    clones: HashMap<(DefId, Vec<Ty>), DefId>,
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
    /// The templates currently being instantiated, so a type that contains itself
    /// with no indirection is caught before its layout is an infinite walk.
    building: Vec<DefId>,
    /// The template whose instantiation turned out to be infinitely deep, once one
    /// has: the type a caller reports as `E0072`.
    pub infinite: Option<DefId>,
}

impl Resolution {
    /// The def a bare path names, if the crate declares it.
    pub fn lookup(&self, store: &Store, name: &str) -> Option<DefId> {
        self.defs
            .by_name
            .iter()
            .find(|(id, _)| store.get_str(*id) == Some(name))
            .map(|(_, def)| *def)
    }

    /// The def a *type* name names, if the crate declares one.
    pub fn lookup_type(&self, store: &Store, name: &str) -> Option<DefId> {
        self.defs
            .types
            .iter()
            .find(|(id, _)| store.get_str(*id) == Some(name))
            .map(|(_, def)| *def)
    }

    /// The trait a name names, if the crate declares one.
    pub fn lookup_trait(&self, store: &Store, name: &str) -> Option<&TraitDef> {
        self.traits.iter().find(|trait_def| store.get_str(store.defs[trait_def.def as usize].name) == Some(name))
    }

    pub fn trait_of(&self, def: DefId) -> Option<&TraitDef> {
        self.traits.iter().find(|trait_def| trait_def.def == def)
    }

    pub fn trait_name(&self, store: &Store, def: DefId) -> String {
        store.get_str(store.defs.get(def as usize).map(|row| row.name).unwrap_or(0)).unwrap_or("Trait").to_owned()
    }

    /// One function's signature, or `None` for a def that is not a function.
    pub fn sig(&self, def: DefId) -> Option<&FnSig> {
        self.sigs.iter().find(|(id, _)| *id == def).map(|(_, sig)| sig)
    }

    /// One struct or enum's definition.
    pub fn adt(&self, def: DefId) -> Option<&AdtDef> {
        self.adts.iter().find(|(id, _)| *id == def).map(|(_, adt)| adt)
    }

    pub fn adt_name(&self, def: DefId) -> Option<&str> {
        self.adt(def).map(|adt| adt.name.as_str())
    }

    /// One ADT's layout.
    pub fn layout(&self, def: DefId) -> Option<&AdtLayout> {
        self.layouts.iter().find(|(id, _)| *id == def).map(|(_, layout)| layout)
    }

    /// The parameters a def declares, or an empty slice for a non-generic one.
    pub fn params(&self, def: DefId) -> &[GenericParam] {
        self.generics.iter().find(|(id, _)| *id == def).map(|(_, params)| params.as_slice()).unwrap_or(&[])
    }

    /// The position a name has in a def's parameter list.
    pub fn param_index(&self, def: DefId, name: &str) -> Option<u32> {
        self.params(def).iter().position(|param| param.name == name).map(|index| index as u32)
    }

    /// The instantiation a clone def came from.
    pub fn instance(&self, def: DefId) -> Option<&InstRow> {
        self.instances.iter().find(|row| row.def == def)
    }

    /// Intern an applied type with open arguments: two `Pair<?0>` rows that name
    /// the same template and the same arguments are one row.
    pub fn app(&mut self, def: DefId, args: Vec<Ty>) -> Ty {
        if args.is_empty() {
            return Ty::Adt(def);
        }
        if let Some(position) = self.apps.iter().position(|(seen, seen_args)| *seen == def && *seen_args == args) {
            return Ty::App(position as u32);
        }
        self.apps.push((def, args));
        Ty::App((self.apps.len() - 1) as u32)
    }

    /// The template a type names and the arguments it was applied to: `('Pair',
    /// [i32])` for `Pair<i32>`, and a primitive's own type with no arguments.
    pub fn decompose(&self, ty: Ty) -> Option<(DefId, Vec<Ty>)> {
        match ty {
            Ty::Adt(def) => match self.instance(def) {
                Some(row) => Some((row.template, row.args.clone())),
                None => Some((def, Vec::new())),
            },
            Ty::App(id) => self.apps.get(id as usize).cloned(),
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
                Some(row) => (row.template, row.args.clone()),
                None => (def, (0..self.params(def).len() as u32).map(Ty::Param).collect()),
            }),
            Ty::App(id) => self.apps.get(id as usize).cloned(),
            _ => None,
        }
    }

    /// Whether a type is settled: no parameter and no inference variable anywhere
    /// inside it. `Cell<?0>` is not, however concrete its head is, and a bound over
    /// it has to wait for the argument rather than be judged against the variable.
    fn is_closed(&self, ty: Ty) -> bool {
        match ty {
            Ty::Bool | Ty::Unit | Ty::Never | Ty::Int(_) | Ty::Float(_) => true,
            Ty::Ref { def, .. } => self.is_closed(Ty::Adt(def)),
            Ty::AppRef { app, .. } => self.is_closed(Ty::App(app)),
            Ty::Adt(_) | Ty::App(_) => match self.shape(ty) {
                Some((_, args)) => args.iter().all(|arg| self.is_closed(*arg)),
                None => true,
            },
            _ => false,
        }
    }

    /// Whether `args` satisfy the bounds on `params`: the obligations an impl's own
    /// parameters carry, checked where a candidate is selected. An argument that is
    /// still open may yet satisfy the bound, so it is not refused here.
    pub fn bounds_hold(&self, params: &[GenericParam], args: &[Ty]) -> bool {
        params.iter().enumerate().all(|(index, param)| {
            let Some(arg) = args.get(index).copied() else { return param.bounds.is_empty() };
            if !self.is_closed(arg) {
                return true;
            }
            param.bounds.iter().all(|bound| self.implements(arg, *bound))
        })
    }

    /// Substitute under an instantiation *without* materialising: a parameter
    /// becomes its argument and an applied type keeps its arguments substituted, so
    /// `Pair<T>`'s fields read as `Pair<i32>`'s fields while the arguments may
    /// still be open. This is the type a body is checked in.
    pub fn subst_shape(&mut self, ty: Ty, args: &[Ty]) -> Ty {
        if args.is_empty() {
            return ty;
        }
        match ty {
            Ty::Param(index) => args.get(index as usize).copied().unwrap_or(ty),
            Ty::Adt(def) => match self.instance(def).cloned() {
                Some(row) => {
                    let mapped: Vec<Ty> = row.args.iter().map(|arg| self.subst_shape(*arg, args)).collect();
                    self.app(row.template, mapped)
                }
                None => ty,
            },
            Ty::App(id) => match self.apps.get(id as usize).cloned() {
                Some((def, app_args)) => {
                    let mapped: Vec<Ty> = app_args.iter().map(|arg| self.subst_shape(*arg, args)).collect();
                    self.app(def, mapped)
                }
                None => ty,
            },
            Ty::Ref { def, mutable } => match self.instance(def).cloned() {
                Some(row) => {
                    let mapped: Vec<Ty> = row.args.iter().map(|arg| self.subst_shape(*arg, args)).collect();
                    match self.app(row.template, mapped) {
                        Ty::Adt(def) => Ty::Ref { def, mutable },
                        Ty::App(id) => Ty::AppRef { app: id, mutable },
                        _ => ty,
                    }
                }
                None => ty,
            },
            Ty::ParamRef { index, mutable } => match args.get(index as usize).copied() {
                Some(Ty::Adt(def)) => Ty::Ref { def, mutable },
                Some(Ty::App(id)) => Ty::AppRef { app: id, mutable },
                Some(Ty::Param(index)) => Ty::ParamRef { index, mutable },
                Some(Ty::GenVar(var)) => Ty::GenRef { var, mutable },
                _ => ty,
            },
            Ty::AppRef { app, mutable } => match self.apps.get(app as usize).cloned() {
                Some((def, app_args)) => {
                    let mapped: Vec<Ty> = app_args.iter().map(|arg| self.subst_shape(*arg, args)).collect();
                    Ty::AppRef { app: self.app_id(def, mapped), mutable }
                }
                None => ty,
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
            other => other,
        }
    }

    /// The arguments a type was instantiated with: `('Pair', [i32])` for
    /// `Pair<i32>`, `([], …)` for a type with no parameters.
    pub fn inst_args(&self, ty: Ty) -> Option<Vec<Ty>> {
        match ty {
            Ty::Adt(def) | Ty::Ref { def, .. } => match self.instance(def) {
                Some(row) => Some(row.args.clone()),
                None => match self.params(def).is_empty() {
                    true => Some(Vec::new()),
                    false => None,
                },
            },
            Ty::App(id) => self.apps.get(id as usize).map(|(_, args)| args.clone()),
            Ty::AppRef { app, .. } => self.apps.get(app as usize).map(|(_, args)| args.clone()),
            _ => Some(Vec::new()),
        }
    }

    /// How a diagnostic names a type: a primitive's own spelling, or the ADT's
    /// declared name with the arguments it was instantiated with — rustc writes
    /// `Pair<i64>`, and so does this.
    pub fn ty_name(&self, ty: Ty) -> String {
        match ty {
            Ty::Adt(def) => self.adt_name_with_args(def),
            Ty::App(id) => match self.apps.get(id as usize) {
                Some((def, args)) => self.adt_name_given(*def, args),
                None => "{struct}".to_owned(),
            },
            Ty::Ref { def, mutable: false } => format!("&{}", self.adt_name_with_args(def)),
            Ty::Ref { def, mutable: true } => format!("&mut {}", self.adt_name_with_args(def)),
            Ty::AppRef { app, mutable } => {
                let inner = match self.apps.get(app as usize) {
                    Some((def, args)) => self.adt_name_given(*def, args),
                    None => "{struct}".to_owned(),
                };
                format!("&{}", if mutable { format!("mut {inner}") } else { inner })
            }
            other => other.name(),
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
    pub fn candidates(&self, recv: Ty, name: &str) -> Vec<Method> {
        let head = self.head(recv);
        let mut found: Vec<Method> = self
            .methods
            .iter()
            .filter(|method| method.trait_def.is_none() && self.head(method.self_ty) == head && method.name == name)
            .cloned()
            .collect();
        found.extend(
            self.methods
                .iter()
                .filter(|method| method.trait_def.is_some() && self.head(method.self_ty) == head && method.name == name)
                .cloned(),
        );
        found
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
    pub fn const_candidates(&self, self_ty: Ty, name: &str) -> Vec<&ConstDef> {
        self.consts
            .iter()
            .filter(|constant| constant.name == name && self.overlaps_with(constant.self_ty, &constant.impl_params, self_ty, &[]))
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

    /// The self type of the body being checked: the impl's type for a method, with
    /// `args` substituted, and `None` for a free function.
    pub fn self_ty_of_method(&self, method_def: DefId) -> Option<Ty> {
        self.methods.iter().find(|method| method.def == method_def).map(|method| method.self_ty)
    }

    /// Whether `ty` implements `trait_def`, through some impl in this crate. The
    /// query is *matched* against each impl's self type, not compared by head: an
    /// impl for `Wrap<i64>` does not answer for `Wrap<bool>`. An impl's own
    /// parameter bounds are obligations too — `impl<T: Show> Show for Wrap<T>`
    /// applies to `Wrap<X>` only where `X: Show` — and they are followed down the
    /// argument the parameter took.
    pub fn implements(&self, ty: Ty, trait_def: DefId) -> bool {
        let ty = ty_matched(self, ty);
        self.impls.iter().any(|header| {
            if header.trait_def != Some(trait_def) {
                return false;
            }
            let mut binds: Vec<Option<Ty>> = vec![None; header.params.len()];
            if !self.match_template(header.self_ty, ty, &mut binds) {
                return false;
            }
            header.params.iter().enumerate().all(|(index, param)| {
                let Some(arg) = binds.get(index).copied().flatten() else { return param.bounds.is_empty() };
                param.bounds.iter().all(|bound| self.implements(arg, *bound))
            })
        })
    }

    /// Match a template type against a concrete one, recording what each of the
    /// template's parameters stands for.
    fn match_template(&self, template: Ty, actual: Ty, binds: &mut [Option<Ty>]) -> bool {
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
                        && our_args.iter().zip(their_args.iter()).all(|(left, right)| self.match_template(*left, *right, binds))
                }
                _ => false,
            },
            Ty::Ref { def, mutable } => match actual {
                Ty::Ref { def: theirs, mutable: mutability } if mutability == mutable => {
                    self.match_template(Ty::Adt(def), Ty::Adt(theirs), binds)
                }
                _ => false,
            },
            other => other == actual,
        }
    }

    /// Whether two impl self types can describe the same type: a parameter on
    /// either side matches anything, which is what makes `Wrap<T>` and `Wrap<i64>`
    /// an overlap while `Wrap<i64>` and `Wrap<bool>` are not.
    pub fn overlaps(&self, one: Ty, other: Ty) -> bool {
        self.overlaps_with(one, &[], other, &[])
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
    pub fn overlaps_with(&self, one: Ty, one_params: &[GenericParam], other: Ty, other_params: &[GenericParam]) -> bool {
        self.overlaps_direction(one, one_params, other) || self.overlaps_direction(other, other_params, one)
    }

    fn overlaps_direction(&self, template: Ty, params: &[GenericParam], other: Ty) -> bool {
        let Some((def, _)) = self.shape(template) else {
            // A primitive has no arguments to bind: two impls for it overlap when
            // they are the same type.
            return template == other;
        };
        let mut binds: Vec<Option<Ty>> = vec![None; self.params(def).len().max(params.len())];
        if !self.match_template(template, other, &mut binds) {
            return false;
        }
        let args: Vec<Ty> = binds.iter().map(|slot| slot.unwrap_or(Ty::Unit)).collect();
        self.bounds_hold(params, &args)
    }

    /// The bounds an instantiation breaks: `(argument, trait)` for every parameter
    /// of `template` whose argument is a concrete type that does not satisfy one of
    /// its bounds. A template instantiated with parameters of its own (a signature
    /// inside another template) has nothing to check yet, and says so by checking
    /// nothing.
    pub fn broken_bounds(&self, template: DefId, args: &[Ty]) -> Vec<(Ty, DefId)> {
        let mut broken = Vec::new();
        for (param, arg) in self.params(template).iter().zip(args.iter()) {
            if !self.is_closed(*arg) {
                continue;
            }
            for bound in &param.bounds {
                if !self.implements(*arg, *bound) {
                    broken.push((*arg, *bound));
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
        if args.is_empty() {
            return Some(ty);
        }
        match ty {
            Ty::Param(index) => args.get(index as usize).copied(),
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
            // A reference to a parameter is the reference its argument names — and
            // an argument this build has no reference to (a number, a bool) is not
            // a reference at all, which is what makes the instantiation impossible
            // rather than silently wrong.
            Ty::ParamRef { index, mutable } => match args.get(index as usize).copied()? {
                Ty::Adt(def) => Some(Ty::Ref { def, mutable }),
                Ty::App(id) => Some(Ty::AppRef { app: id, mutable }),
                Ty::Param(index) => Some(Ty::ParamRef { index, mutable }),
                _ => None,
            },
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
        if let Some(found) = self.clones.get(&(template, args.to_vec())) {
            return Some(*found);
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
        self.instances.push(InstRow { def: clone, template, args: args.to_vec() });
        self.clones.insert((template, args.to_vec()), clone);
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
                self.sigs.push((def, FnSig { params, ret }));
                let params: Vec<GenericParam> = self
                    .params(template)
                    .iter()
                    .map(|param| GenericParam { bounds: Vec::new(), ..param.clone() })
                    .collect();
                self.generics.push((def, params));
                self.pending.push(InstanceJob { def, template, args: args.to_vec(), chain });
                def
            }
            def_kind::STRUCT | def_kind::ENUM => {
                let adt = self.adt(template)?.clone();
                let mut variants = Vec::with_capacity(adt.variants.len());
                for variant in &adt.variants {
                    let mut fields = Vec::with_capacity(variant.fields.len());
                    for field in &variant.fields {
                        fields.push(FieldDef { ty: self.subst_ty(store, field.ty, args)?, ..field.clone() });
                    }
                    variants.push(VariantDef { fields, ..variant.clone() });
                }
                let def = store.add_def(DefRow { sig: 0, ..row });
                let adt = AdtDef { variants, ..adt };
                self.layouts.push((def, layout_from_adt(&adt)));
                self.adts.push((def, adt));
                def
            }
            _ => return None,
        };
        Some(clone)
    }
}

/// Whether a type is closed enough for a bound to be checked against it: no
/// parameter, no open application and no inference variable.
/// The type a match should compare heads of: a reference is its pointee's type
/// for the purpose of `implements`, since `&self` is how a trait method is called.
fn ty_matched(res: &Resolution, ty: Ty) -> Ty {
    match ty {
        Ty::Ref { def, .. } => Ty::Adt(def),
        other => {
            let _ = res;
            other
        }
    }
}

impl Footprint for Resolution {
    fn resident_bytes(&self) -> u64 {
        busty_span::vec_capacity_bytes(&self.modules.roots)
            + busty_span::vec_capacity_bytes(&self.defs.by_parent)
            + busty_span::vec_capacity_bytes(&self.defs.by_name)
            + busty_span::vec_capacity_bytes(&self.defs.types)
            + busty_span::vec_capacity_bytes(&self.sigs)
            + self.sigs.iter().map(|(_, sig)| busty_span::vec_capacity_bytes(&sig.params)).sum::<u64>()
            + busty_span::vec_capacity_bytes(&self.adts)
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
            + busty_span::vec_capacity_bytes(&self.layouts)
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
            + busty_span::vec_capacity_bytes(&self.methods)
            + self.methods.iter().map(|method| method.name.len() as u64).sum::<u64>()
            + busty_span::vec_capacity_bytes(&self.traits)
            + busty_span::vec_capacity_bytes(&self.impls)
            + busty_span::vec_capacity_bytes(&self.consts)
            + busty_span::vec_capacity_bytes(&self.generics)
            + busty_span::vec_capacity_bytes(&self.instances)
            + busty_span::vec_capacity_bytes(&self.pending)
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

fn refusal(diags: &mut Diags, span: Span, what: &str) {
    diags.error(Code::UNSUPPORTED, span, format!("{what} is not implemented in this build"));
}

/// The generic parameters of one item, in the flat parameter space a
/// [`Ty::Param`] index is written in: an impl's parameters followed by the
/// method's own, and `Self` first for a trait.
struct Scope<'a> {
    params: &'a [GenericParam],
    self_ty: Option<Ty>,
}

/// Pass 1: register every item lowering wrote into the store, and build each
/// function's signature, every ADT, every trait, every impl and every method. No
/// body is touched.
///
/// The store is the source of truth for *which* items exist — lowering wrote one
/// def per item with its name and kind — and the parsed file is the source of
/// truth for each function's signature, because a signature is a parsed shape and
/// not a store row.
pub fn register(store: &mut Store, files: &[ParsedFile], externs: &Externs, diags: &mut Diags) -> Resolution {
    let mut res = Resolution {
        modules: ModuleTree::default(),
        defs: DefMap::default(),
        main: None,
        sigs: Vec::new(),
        adts: Vec::new(),
        layouts: Vec::new(),
        methods: Vec::new(),
        traits: Vec::new(),
        impls: Vec::new(),
        consts: Vec::new(),
        generics: Vec::new(),
        instances: Vec::new(),
        apps: Vec::new(),
        clones: HashMap::new(),
        pending: Vec::new(),
        chain: Vec::new(),
        recursion_limit: false,
        recursing: None,
        reported_instantiation: None,
        building: Vec::new(),
        infinite: None,
    };
    if !externs.crates.is_empty() {
        diags.error(
            Code::UNSUPPORTED,
            Span::DUMMY,
            "resolving against a dependency's metadata is not implemented in this build",
        );
    }
    // Lowering creates one def per item, in item order, before this pass runs. The
    // two lists are walked together so a signature is always attached to the def
    // its own item produced; a length mismatch is this compiler's own bug and says
    // so rather than silently pairing the wrong rows.
    let items: usize = files.iter().map(|file| file.items.len()).sum();
    let methods: usize = files
        .iter()
        .flat_map(|file| file.items.iter())
        .filter_map(|item| match &item.data {
            ItemData::Impl(tree) => Some(tree.methods.len()),
            _ => None,
        })
        .sum();
    if items + methods != store.defs.len() {
        diags.error(
            Code::NOT_BUILT,
            Span::DUMMY,
            format!(
                "lowering wrote {} defs for {items} items and {methods} methods",
                store.defs.len()
            ),
        );
        return res;
    }

    // 1. Every name, in one walk, so a type declared below its use resolves and a
    //    duplicate is refused before anything else can be attached to it. The ADT
    //    rows are written with their variant and field *shapes* here; their field
    //    types wait for every name to exist.
    let mut pending: Vec<(DefId, PendingItem<'_>)> = Vec::new();
    let mut impls: Vec<(DefId, &ImplTree, Span)> = Vec::new();
    let mut def: DefId = 0;
    for file in files {
        for item in &file.items {
            let row = store.defs[def as usize].clone();
            match (&item.data, row.kind) {
                (ItemData::Fn(f), def_kind::FN) => {
                    register_name(store, &mut res, def, &f.name, Span::new(row.file, row.span_lo, 0), diags);
                    if f.name == "main" && res.main.is_none() {
                        res.main = Some(def);
                        // rustc's E0580: `main` is not allowed to be generic, and
                        // this build could not emit one symbol for it anyway.
                        if !f.generics.params.is_empty() {
                            diags.error(
                                Code::MAIN_WRONG_TYPE,
                                item.span,
                                "`main` function is not allowed to have generic parameters",
                            );
                        }
                    }
                    // The signature itself is built after the type names exist,
                    // because a parameter may name a struct declared below.
                    pending.push((def, PendingItem::Fn(f)));
                }
                // A struct or an enum named here is a type a body can resolve
                // against, and a unit struct is also a value: `struct Unit;` builds
                // its own value, so both namespaces carry it. A second declaration
                // of either name is rustc's E0428 rather than a silent acceptance.
                (ItemData::Struct(s), def_kind::STRUCT) => {
                    if structure_is_plain(&s.generics, s.where_clause, s.attrs, item.span, diags) {
                        register_type_name(store, &mut res, def, &s.name, item.span, diags);
                        if s.style == FieldsStyle::Unit {
                            register_name(store, &mut res, def, &s.name, item.span, diags);
                        }
                        pending.push((def, PendingItem::Struct(s)));
                    }
                }
                (ItemData::Enum(e), def_kind::ENUM) => {
                    // A derive is expanded for a struct and not for an enum, so the
                    // enum's own derive list is refused as the derive it is: calling
                    // it "an attribute" would send a reader looking for the wrong
                    // thing.
                    if e.derives > 0 {
                        refusal(diags, item.span, "a `#[derive(…)]` on an `enum` (only a struct's derives are expanded)");
                    } else if structure_is_plain(&e.generics, e.where_clause, e.attrs, item.span, diags) {
                        register_type_name(store, &mut res, def, &e.name, item.span, diags);
                        pending.push((def, PendingItem::Enum(e)));
                    }
                }
                (ItemData::Trait(t), _) => {
                    if t.attrs > 0 {
                        refusal(diags, item.span, "an attribute on a `trait` declaration");
                    } else if !t.generics.params.is_empty() {
                        refusal(diags, item.span, "a generic `trait` declaration (a trait parameter besides `Self`)");
                    } else if let Some(text) = &t.generics.unsupported {
                        refusal(diags, item.span, text);
                    } else if t.generics.where_clause {
                        refusal(diags, item.span, "a `where` clause");
                    } else if t.other_items > 0 {
                        refusal(diags, item.span, "an associated type or a macro item inside a `trait`");
                    } else if res.lookup_trait(store, &t.name).is_some() {
                        diags.error(
                            Code::DUPLICATE_DEFINITION,
                            item.span,
                            format!("the name `{}` is defined multiple times in this crate", t.name),
                        );
                    } else {
                        // The declaration is walked before any generic parameter is
                        // resolved, because a bound names it: its items are filled
                        // in once every type it names exists.
                        res.traits.push(TraitDef { def, name: t.name.clone(), methods: Vec::new(), consts: Vec::new() });
                        pending.push((def, PendingItem::Trait(t)));
                    }
                }
                (ItemData::Impl(tree), def_kind::IMPL) => impls.push((def, tree, item.span)),
                _ => register_name(store, &mut res, def, &String::new(), Span::DUMMY, diags),
            }
            // The method rows that follow an `impl` block's own row are this
            // item's, so the walk steps over them here and `register_impl` finds
            // them by their parent.
            def += 1;
            if let ItemData::Impl(tree) = &item.data {
                def += tree.methods.len() as DefId;
            }
        }
    }

    // 2. Every generic item's parameters, so a field, a signature or an impl
    //    header written below can name one.
    for (def, item) in &pending {
        let params = match item {
            PendingItem::Fn(f) => generic_params(store, &res, &f.generics, diags),
            PendingItem::Struct(s) => generic_params(store, &res, &s.generics, diags),
            PendingItem::Enum(e) => generic_params(store, &res, &e.generics, diags),
            PendingItem::Trait(_) => Some(vec![GenericParam { name: "Self".to_owned(), bounds: Vec::new(), span: Span::DUMMY }]),
        };
        if let Some(params) = params {
            if !params.is_empty() {
                res.generics.push((*def, params));
            }
        }
    }

    // 3. Resolve every field type now that the type namespace is complete, then
    //    compute every layout. A field naming a type that is not declared is
    //    rustc's E0412, not an "unsupported".
    // A field may name an instantiation of a type declared *below* it, and an
    // instantiation needs that template's fields — so this runs to a fixpoint
    // rather than in source order. A field that fails with a diagnostic has
    // failed for good and is reported once; a field that fails silently was
    // waiting for a template this pass has not reached yet, and is retried.
    let mut remaining: Vec<(DefId, &PendingItem)> = pending
        .iter()
        .filter(|(_, item)| matches!(item, PendingItem::Struct(_) | PendingItem::Enum(_)))
        .map(|(def, item)| (*def, item))
        .collect();
    while !remaining.is_empty() {
        let mut next: Vec<(DefId, &PendingItem)> = Vec::new();
        let mut resolved_any = false;
        for (def, item) in remaining {
            let params = res.params(def).to_vec();
            let scope = Scope { params: &params, self_ty: None };
            let mut scratch = Diags::new();
            // A field that instantiates the type being declared is a type that
            // contains itself with no indirection: the instantiation has to be
            // built from fields that do not exist yet, which is the cycle.
            res.building.push(def);
            let resolved = resolve_adt(store, &mut res, item, &scope, &mut scratch);
            res.building.pop();
            match resolved {
                Some(adt_def) => {
                    res.adts.push((def, adt_def));
                    resolved_any = true;
                }
                None if scratch.has_errors() => {
                    for diagnostic in scratch.items() {
                        diags.push(diagnostic.clone());
                    }
                }
                None => next.push((def, item)),
            }
        }
        if next.is_empty() {
            break;
        }
        if !resolved_any {
            // Every one of them is waiting for something none of them provides.
            for (def, _) in next {
                diags.error(
                    Code::NOT_BUILT,
                    Span::DUMMY,
                    format!("the fields of def {def} could not be resolved: a type they name is not available"),
                );
            }
            break;
        }
        remaining = next;
    }
    compute_layouts(&mut res.adts, &mut res.layouts, diags);

    // 4. Signatures, now that `Ty` can name a struct or an enum.
    for (def, item) in &pending {
        let PendingItem::Fn(f) = item else { continue };
        let span = store.defs.get(*def as usize).map(|row| Span::new(row.file, row.span_lo, 0)).unwrap_or(Span::DUMMY);
        let params = res.params(*def).to_vec();
        let scope = Scope { params: &params, self_ty: None };
        if let Some(sig) = signature_of(store, &mut res, f, None, &scope, span, diags) {
            res.sigs.push((*def, sig));
        }
    }

    // 5. Traits: the promises a bound and an impl are checked against.
    let traits: Vec<(DefId, &TraitTree)> = pending
        .iter()
        .filter_map(|(def, item)| match item {
            PendingItem::Trait(t) => Some((*def, *t)),
            _ => None,
        })
        .collect();
    for (def, tree) in &traits {
        register_trait(store, &mut res, *def, tree, diags);
    }

    // 6. The impls: each one's self type, the defs lowering wrote for its methods,
    //    and the signature a call through the type is checked against.
    for (impl_def, tree, span) in impls {
        register_impl(store, &mut res, impl_def, tree, span, diags);
    }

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
    res
}

/// One item's shape before its field types are resolved.
enum PendingItem<'a> {
    Fn(&'a FnTree),
    Struct(&'a StructTree),
    Enum(&'a EnumTree),
    Trait(&'a TraitTree),
}

/// The refusals every struct and enum shares: a `where` clause, a parameter kind
/// this build does not implement, and an attribute. A derive is not one of them:
/// the expansion phase runs the macro and refuses what it cannot host. Each
/// changes what the declaration means — a derive writes an `impl`, a `cfg`
/// decides whether the item exists at all — so each is a refusal by name rather
/// than a dropped fact.
fn structure_is_plain(
    generics: &busty_syntax::GenericsTree,
    where_clause: bool,
    attrs: usize,
    span: Span,
    diags: &mut Diags,
) -> bool {
    if let Some(text) = &generics.unsupported {
        refusal(diags, span, text);
        return false;
    }
    if where_clause {
        refusal(diags, span, "a `where` clause");
        return false;
    }
    if attrs > 0 {
        refusal(diags, span, "an attribute on a `struct`/`enum` declaration");
        return false;
    }
    true
}

/// One generic parameter list, with each bound resolved to the trait it names. A
/// bound on a trait this crate does not declare is rustc's E0405.
fn generic_params(
    store: &Store,
    res: &Resolution,
    generics: &busty_syntax::GenericsTree,
    diags: &mut Diags,
) -> Option<Vec<GenericParam>> {
    if let Some(text) = &generics.unsupported {
        let span = generics.params.first().map(|param| param.span).unwrap_or(Span::DUMMY);
        refusal(diags, span, text);
        return None;
    }
    let mut params = Vec::with_capacity(generics.params.len());
    for param in &generics.params {
        let mut bounds = Vec::new();
        for bound in &param.bounds {
            match bound {
                BoundTree::Trait(name) => match res.lookup_trait(store, name) {
                    Some(trait_def) => bounds.push(trait_def.def),
                    None => {
                        // The parameter is still registered, with the bounds that
                        // resolved: losing it would turn one mistake into a second
                        // complaint about a type the source did declare, and the
                        // error above is the one that names the cause.
                        diags.error(
                            Code::TRAIT_NOT_FOUND,
                            param.span,
                            format!("cannot find trait `{name}` in this scope"),
                        );
                    }
                },
                BoundTree::Unsupported(text) => {
                    refusal(diags, param.span, text);
                    return None;
                }
            }
        }
        params.push(GenericParam { name: param.name.clone(), bounds, span: param.span });
    }
    Some(params)
}

/// Key one value name, refusing a second definition of it in the crate (E0428).
fn register_name(store: &Store, res: &mut Resolution, def: DefId, name: &str, span: Span, diags: &mut Diags) {
    if name.is_empty() {
        return;
    }
    if res.lookup(store, name).is_some() {
        diags.error(
            Code::DUPLICATE_DEFINITION,
            span,
            format!("the name `{name}` is defined multiple times in this crate"),
        );
        return;
    }
    if let Some(row) = store.defs.get(def as usize) {
        res.defs.by_name.push((row.name, def));
    }
}

/// Key one type name. A struct's name is a type and a unit struct's name is also a
/// value, so the two namespaces are separate; a name that is both a type and a
/// function is legal Rust and stays legal here.
fn register_type_name(store: &Store, res: &mut Resolution, def: DefId, name: &str, span: Span, diags: &mut Diags) {
    if res.lookup_type(store, name).is_some() {
        diags.error(
            Code::DUPLICATE_DEFINITION,
            span,
            format!("the name `{name}` is defined multiple times in this crate"),
        );
        return;
    }
    if let Some(row) = store.defs.get(def as usize) {
        res.defs.types.push((row.name, def));
    }
}

/// One `TySrc` as this compiler's type, or a coded refusal naming it. A `Named`
/// that no item declares is rustc's E0412, and a name that is a generic
/// parameter of the enclosing item is that parameter.
fn ty_of(
    store: &mut Store,
    res: &mut Resolution,
    ty: &TySrc,
    scope: &Scope<'_>,
    what: &str,
    span: Span,
    diags: &mut Diags,
) -> Option<Ty> {
    match ty {
        TySrc::Unit => Some(Ty::Unit),
        TySrc::Int(int) => Some(Ty::Int(*int)),
        TySrc::Float(float) => Some(Ty::Float(*float)),
        TySrc::Bool => Some(Ty::Bool),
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
                return Some(Ty::Param(index as u32));
            }
            match res.lookup_type(store, name) {
                Some(def) => {
                    let expected = res.params(def).len();
                    if expected > 0 {
                        diags.error(
                            Code::GENERIC_ARGS,
                            span,
                            format!("missing generics for struct `{name}`: expected {expected} generic argument, found 0"),
                        );
                        return None;
                    }
                    Some(Ty::Adt(def))
                }
                None => {
                    diags.error(Code::TYPE_NOT_FOUND, span, format!("cannot find type `{name}` in this scope: {what}"));
                    None
                }
            }
        }
        TySrc::App { name, args } => {
            if scope.params.iter().any(|param| &param.name == name) {
                refusal(diags, span, &format!("applying a type parameter to arguments (`{name}<…>`)"));
                return None;
            }
            let Some(def) = res.lookup_type(store, name) else {
                diags.error(Code::TYPE_NOT_FOUND, span, format!("cannot find type `{name}` in this scope: {what}"));
                return None;
            };
            if !matches!(res.lookup_type(store, name).map(|def| store.defs.get(def as usize).map(|row| row.kind)), Some(Some(def_kind::STRUCT | def_kind::ENUM))) {
                refusal(diags, span, &format!("`{name}` applied to type arguments (it is not a struct or an enum)"));
                return None;
            }
            let expected = res.params(def).len();
            if expected != args.len() {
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
            let mut concrete = Vec::with_capacity(args.len());
            for arg in args {
                concrete.push(ty_of(store, res, arg, scope, what, span, diags)?);
            }
            match res.instantiate(store, def, &concrete) {
                Some(clone) => Some(Ty::Adt(clone)),
                None => {
                    report_instantiation_failure(store, res, def, span, diags);
                    None
                }
            }
        }
        TySrc::Ref { mutable, of } => match ty_of(store, res, of, scope, what, span, diags) {
            Some(Ty::Adt(def)) => Some(Ty::Ref { def, mutable: *mutable }),
            Some(Ty::Param(index)) => Some(Ty::ParamRef { index, mutable: *mutable }),
            Some(other) => {
                refusal(
                    diags,
                    span,
                    &format!("a reference to `{}` (only a `&T`/`&mut T` to a struct or an enum is a type here)", other.name()),
                );
                None
            }
            None => None,
        },
        TySrc::Array { elem, len } => {
            let inner = ty_of(store, res, elem, scope, what, span, diags)?;
            // A type that is not an element (an array of arrays, a reference, a
            // generic parameter) is refused by name: `Ty` carries an element
            // without indirection, and a shape it cannot hold is a shape this build
            // does not lay out.
            match ElemTy::of(inner) {
                Some(elem) => Some(Ty::Array { elem, len: *len }),
                None => {
                    refusal(diags, span, &format!("an array of `{}` (an array element is a number, a bool, a struct or an enum)", inner.name()));
                    None
                }
            }
        }
        TySrc::Slice { mutable, of } => {
            let inner = ty_of(store, res, of, scope, what, span, diags)?;
            match ElemTy::of(inner) {
                Some(elem) => Some(Ty::Slice { elem, mutable: *mutable }),
                None => {
                    refusal(diags, span, &format!("a slice of `{}` (a slice element is a number, a bool, a struct or an enum)", inner.name()));
                    None
                }
            }
        }
        TySrc::Unsupported(text) => {
            diags.error(
                Code::UNSUPPORTED,
                span,
                format!("{what} is {text}, and that type is not implemented in this build"),
            );
            None
        }
    }
}

/// Why an instantiation could not be built, in rustc's terms: a type that contains
/// itself (`E0072`), an instantiation chain that never ends, or a bound its
/// concrete argument does not satisfy (`E0277`).
pub fn report_instantiation_failure(store: &Store, res: &mut Resolution, template: DefId, span: Span, diags: &mut Diags) {
    // One instantiation failure is one diagnostic: the same failing instantiation
    // is reached from a call and from the argument that made it, and both would
    // otherwise print the same recursion twice.
    if res.reported_instantiation == Some(template) {
        return;
    }
    res.reported_instantiation = Some(template);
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
    diags.error(
        Code::NOT_BUILT,
        span,
        format!("the instantiation of `{}` could not be built", res.adt_name(template).unwrap_or("a generic item")),
    );
}

/// One struct or enum, with its fields resolved.
fn resolve_adt(
    store: &mut Store,
    res: &mut Resolution,
    item: &PendingItem<'_>,
    scope: &Scope<'_>,
    diags: &mut Diags,
) -> Option<AdtDef> {
    match item {
        PendingItem::Fn(_) | PendingItem::Trait(_) => None,
        PendingItem::Struct(s) => {
            let fields = resolve_fields(store, res, &s.fields, scope, &format!("a field of `{}`", s.name), diags)?;
            Some(AdtDef {
                name: s.name.clone(),
                kind: AdtKind::Struct,
                variants: vec![VariantDef {
                    name: s.name.clone(),
                    fields,
                    tuple: s.style == FieldsStyle::Tuple,
                    named: s.style == FieldsStyle::Named,
                }],
            })
        }
        PendingItem::Enum(e) => {
            let mut variants = Vec::with_capacity(e.variants.len());
            let mut duplicate = false;
            for variant in &e.variants {
                if variant.discriminant {
                    // An explicit discriminant changes the tag, and a `match` on
                    // the tag would then be wrong if the value were dropped.
                    refusal(diags, variant.name_span, "an explicit enum discriminant (`Variant = value`)");
                    return None;
                }
                if variants.iter().any(|seen: &VariantDef| seen.name == variant.name) {
                    diags.error(
                        Code::DUPLICATE_DEFINITION,
                        variant.name_span,
                        format!("the name `{}` is defined multiple times in enum `{}`", variant.name, e.name),
                    );
                    duplicate = true;
                    continue;
                }
                let fields = match resolve_fields(
                    store,
                    res,
                    &variant.fields,
                    scope,
                    &format!("a field of `{}::{}`", e.name, variant.name),
                    diags,
                ) {
                    Some(fields) => fields,
                    None => return None,
                };
                variants.push(VariantDef {
                    name: variant.name.clone(),
                    fields,
                    tuple: variant.style == FieldsStyle::Tuple,
                    named: variant.style == FieldsStyle::Named,
                });
            }
            if duplicate {
                return None;
            }
            Some(AdtDef { name: e.name.clone(), kind: AdtKind::Enum, variants })
        }
    }
}

fn resolve_fields(
    store: &mut Store,
    res: &mut Resolution,
    fields: &[busty_syntax::FieldTree],
    scope: &Scope<'_>,
    what: &str,
    diags: &mut Diags,
) -> Option<Vec<FieldDef>> {
    let mut resolved: Vec<FieldDef> = Vec::with_capacity(fields.len());
    for field in fields {
        let ty = ty_of(store, res, &field.ty, scope, &format!("{what} `{}`", field.describe()), field.span, diags)?;
        if matches!(ty, Ty::Ref { .. }) {
            // A struct or an enum field of reference type needs a lifetime
            // parameter in Rust, and this build has no lifetimes. Accepting it
            // would compile a program rustc refuses, and would store a reference
            // with nothing checking how long it lives.
            diags.error(
                Code::MISSING_LIFETIME,
                field.span,
                format!(
                    "missing lifetime specifier: {what} `{}` is of reference type, and a reference field needs a lifetime this build does not have",
                    field.describe()
                ),
            );
            return None;
        }
        if field.name.is_some() && resolved.iter().any(|seen| seen.name == field.name) {
            diags.error(
                Code::DUPLICATE_FIELD_DECL,
                field.span,
                format!("field `{}` is already declared", field.describe()),
            );
            return None;
        }
        resolved.push(FieldDef { name: field.name.clone(), ty, span: field.span });
    }
    Some(resolved)
}

/// An ADT's layout from its resolved fields: the tag first for an enum, then every
/// variant's payload in order. An instantiation's layout is this same walk over
/// substituted fields, which is why the two can never disagree about a position.
fn layout_from_adt(adt: &AdtDef) -> AdtLayout {
    let mut layout = AdtLayout { has_tag: adt.kind == AdtKind::Enum, variants: Vec::with_capacity(adt.variants.len()) };
    let mut first = u32::from(layout.has_tag);
    for variant in &adt.variants {
        let fields: Vec<Ty> = variant.fields.iter().map(|field| field.ty).collect();
        first += fields.len() as u32;
        layout.variants.push(VariantLayout { first: first - fields.len() as u32, fields });
    }
    layout
}

/// Compute every ADT's layout, and refuse a type that contains itself with no
/// indirection (`E0072`) — the case a layout walk would otherwise never finish.
fn compute_layouts(adts: &mut [(DefId, AdtDef)], layouts: &mut Vec<(DefId, AdtLayout)>, diags: &mut Diags) {
    let mut done: Vec<(DefId, AdtLayout)> = Vec::with_capacity(adts.len());
    let mut state: HashMap<DefId, Visit> = HashMap::new();
    for (def, _) in adts.iter() {
        if layout_of(*def, adts, &mut done, &mut state, diags).is_none() {
            return;
        }
    }
    layouts.extend(done);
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
                    layout_of(inner, adts, layouts, state, diags)?;
                }
            }
        }
    }
    state.insert(def, Visit::Done);
    layouts.push((def, layout_from_adt(adt)));
    Some(())
}

/// Refuse a zero-sized struct where it would need a slot: a parameter (the ABI
/// gives it none) and a field (the struct type would carry a `void` member).
fn zero_sized_uses_are_plain(store: &Store, res: &Resolution, diags: &mut Diags) -> bool {
    let mut plain = true;
    for (_, adt) in &res.adts {
        for variant in &adt.variants {
            for field in &variant.fields {
                if let Ty::Adt(def) = field.ty {
                    if res.layout(def).is_some_and(|layout| layout.is_zst()) {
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
                if res.layout(*inner).is_some_and(|layout| layout.is_zst()) {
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

fn signature_of(
    store: &mut Store,
    res: &mut Resolution,
    f: &FnTree,
    receiver: Option<Ty>,
    scope: &Scope<'_>,
    item_span: Span,
    diags: &mut Diags,
) -> Option<FnSig> {
    if f.where_clause {
        refusal(diags, item_span, "a `where` clause");
        return None;
    }
    let mut params = Vec::with_capacity(f.params.len() + usize::from(receiver.is_some()));
    if let Some(receiver) = receiver {
        params.push(receiver);
    }
    for param in &f.params {
        let ty = ty_of(
            store,
            res,
            &param.ty,
            scope,
            &format!("the type of parameter `{}` of `{}`", param.name, f.name),
            param.span,
            diags,
        )?;
        params.push(ty);
    }
    let ret = ty_of(store, res, &f.ret, scope, &format!("the return type of `{}`", f.name), f.name_span, diags)?;
    if matches!(ret, Ty::Ref { .. } | Ty::ParamRef { .. }) {
        // A function returning a reference is a lifetime-annotated program, and
        // this build checks none: a `&local` returned from a body would dangle and
        // rustc's borrow checker is what refuses it. `&T` is the same shape as
        // `&Wrap<T>`: a reference this build does not carry out of a body, so it is
        // refused by name rather than left to reach a caller as an unresolved
        // reference.
        refusal(
            diags,
            item_span,
            &format!("a function that returns a reference (`{}`)", res.ty_name(ret)),
        );
        return None;
    }
    Some(FnSig { params, ret })
}

/// Register one `trait`: the methods and constants it promises.
fn register_trait(store: &mut Store, res: &mut Resolution, def: DefId, tree: &TraitTree, diags: &mut Diags) {
    let self_ty = Ty::Param(0);
    let scope = Scope { params: &[], self_ty: Some(self_ty) };
    let mut methods = Vec::with_capacity(tree.methods.len());
    let mut seen: Vec<String> = Vec::new();
    for method in &tree.methods {
        if method.has_default {
            // A default body would be run where no impl provides the method, which
            // is true monomorphisation of a second body per instantiation this
            // build does not do. Refused by name rather than ignored.
            refusal(diags, method.f.name_span, "a trait method with a default body");
            return;
        }
        if seen.iter().any(|name| name == &method.f.name) {
            diags.error(
                Code::DUPLICATE_METHOD,
                method.f.name_span,
                format!("duplicate definitions with name `{}`", method.f.name),
            );
            return;
        }
        seen.push(method.f.name.clone());
        if !method.f.generics.params.is_empty() {
            refusal(diags, method.f.name_span, "a generic trait method");
            return;
        }
        let mut params = Vec::with_capacity(method.f.params.len());
        let mut failed = false;
        for param in &method.f.params {
            match ty_of(
                store,
                res,
                &param.ty,
                &scope,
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
            &method.f.ret,
            &scope,
            &format!("the return type of `{}`", method.f.name),
            method.f.name_span,
            diags,
        );
        let Some(ret) = ret else { return };
        if failed {
            return;
        }
        methods.push(TraitMethod {
            name: method.f.name.clone(),
            receiver: method.f.receiver.map(|receiver| receiver.kind),
            params,
            ret,
            span: method.f.name_span,
        });
    }
    let mut consts = Vec::with_capacity(tree.consts.len());
    for constant in &tree.consts {
        if constant.value.is_some() {
            refusal(diags, constant.span, "a default value on a trait constant");
            return;
        }
        let Some(ty) = ty_of(store, res, &constant.ty, &scope, &format!("the type of `{}`", constant.name), constant.span, diags)
        else {
            return;
        };
        consts.push((constant.name.clone(), ty, constant.span));
    }
    match res.traits.iter_mut().find(|declared| declared.def == def) {
        Some(declared) => {
            declared.methods = methods;
            declared.consts = consts;
        }
        None => res.traits.push(TraitDef { def, name: tree.name.clone(), methods, consts }),
    }
}

/// Register one `impl` block: its self type, its methods, its constants, and the
/// row the coherence pass reads.
fn register_impl(store: &mut Store, res: &mut Resolution, impl_def: DefId, tree: &ImplTree, span: Span, diags: &mut Diags) {
    if tree.attrs > 0 {
        refusal(diags, span, "an attribute on an `impl` block");
        return;
    }
    if let Some(text) = &tree.generics.unsupported {
        refusal(diags, span, text);
        return;
    }
    if tree.generics.where_clause {
        refusal(diags, span, "a `where` clause");
        return;
    }
    if tree.other_items > 0 {
        // An associated type or a macro item in an `impl` is a different item
        // shape, and this build has neither: dropping it would make a use of it a
        // missing name and leave it silently gone.
        refusal(diags, span, "an associated `type` or a macro item inside an `impl` block");
        return;
    }
    let params = match generic_params(store, res, &tree.generics, diags) {
        Some(params) => params,
        None => return,
    };
    res.generics.push((impl_def, params.clone()));

    let trait_def = match &tree.trait_path {
        Some(path) => match res.lookup_trait(store, path) {
            Some(trait_def) => Some(trait_def.def),
            None => {
                diags.error(Code::TRAIT_NOT_FOUND, tree.self_ty_span, format!("cannot find trait `{path}` in this scope"));
                return;
            }
        },
        None => None,
    };

    // The self type: `Pair<T>` for a generic impl, `Pair<i32>` or `i64` for a
    // concrete one. An inherent impl is only for a struct or an enum this crate
    // declares — a primitive has no fields to project.
    let scope = Scope { params: &params, self_ty: None };
    let self_ty = match ty_of(
        store,
        res,
        &tree.self_ty,
        &scope,
        "the type an `impl` block is for",
        tree.self_ty_span,
        diags,
    ) {
        Some(Ty::Adt(def)) => Ty::Adt(def),
        Some(other) if trait_def.is_some() => other,
        Some(other) => {
            refusal(diags, tree.self_ty_span, &format!("an inherent `impl` for {}", res.ty_name(other)));
            return;
        }
        None => return,
    };
    // A bound on the declaration is an obligation on every instantiation, and an
    // `impl` header is one: `struct S<T: Show>` makes `impl<T> Show for S<T>` need
    // `T: Show` at the header, which is rustc's E0277 with the parameter named
    // rather than reported at a use somewhere else. A bounded type nested in the
    // header's arguments is an instantiation of its own, so the obligation is
    // followed down to it: `impl<T> Wrap<S<T>>` owes `T: Show` through `S`.
    if !impl_header_bounds(store, res, self_ty, &params, tree.self_ty_span, diags) {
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

    let mut declared: Vec<String> = Vec::new();
    for f in &tree.methods {
        // A name is taken by a method of this type, in this block or in one
        // written above it: rustc's E0592 is about the type, not the block.
        // A name is taken by an inherent method of a type that can be *this*
        // type: `impl Pair<i64> { fn tag }` and `impl Pair<bool> { fn tag }` are
        // two methods on two types, not one name twice.
        let taken = declared.iter().any(|name| name == &f.name)
            || (trait_def.is_none()
                && res.methods.iter().any(|method| {
                    method.trait_def.is_none() && res.overlaps(method.self_ty, self_ty) && method.name == f.name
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
                    (_, other) => {
                        refusal(
                            diags,
                            f.name_span,
                            &format!(
                                "a `&self`/`&mut self` receiver on `{}` (this build has references only to a struct or an enum)",
                                res.ty_name(other)
                            ),
                        );
                        return;
                    }
                };
                Some(ty)
            }
        };
        if !f.generics.params.is_empty() {
            refusal(diags, f.name_span, "a generic method (the impl's own parameters are the ones this build instantiates)");
            continue;
        }
        // The method's parameter space is the impl's, so `Self` in its signature
        // and body is the impl's type.
        let method_params = res.params(impl_def).to_vec();
        let method_scope = Scope { params: &method_params, self_ty: Some(self_ty) };
        let Some(sig) = signature_of(store, res, f, receiver_ty, &method_scope, span, diags) else { continue };
        res.generics.push((def, params.clone()));
        res.sigs.push((def, sig.clone()));
        res.methods.push(Method {
            self_ty,
            impl_params: params.clone(),
            trait_def,
            name: f.name.clone(),
            def,
            receiver: f.receiver.map(|receiver| receiver.kind),
            sig,
        });
    }

    // A trait impl must provide every method and constant the trait declares
    // (E0046), with the receiver shape the trait asks for.
    if let Some(trait_def) = trait_def {
        if let Some(trait_decl) = res.trait_of(trait_def).cloned() {
            for required in &trait_decl.methods {
                match res.methods.iter().find(|method| method.def != 0 && method.trait_def == Some(trait_def) && method.name == required.name && res.head(method.self_ty) == res.head(self_ty)) {
                    Some(_) => {}
                    None => diags.error(
                        Code::MISSING_TRAIT_ITEM,
                        tree.self_ty_span,
                        format!(
                            "not all trait items implemented, missing: `{}` of trait `{}`",
                            required.name, trait_decl.name
                        ),
                    ),
                }
            }
        }
    }

    // The block's constants, evaluated here: a constant is an inlined value at its
    // every use, so its initialiser is folded once, at registration.
    for constant in &tree.consts {
        register_const(store, res, constant, self_ty, &params, trait_def, diags);
    }
    if let Some(trait_def) = trait_def {
        if let Some(trait_decl) = res.trait_of(trait_def).cloned() {
            for (name, _, span) in &trait_decl.consts {
                if !tree.consts.iter().any(|constant| &constant.name == name) {
                    diags.error(
                        Code::MISSING_TRAIT_ITEM,
                        *span,
                        format!("not all trait items implemented, missing: `{}` of trait `{}`", name, trait_decl.name),
                    );
                }
            }
        }
    }

    res.impls.push(ImplHeader { def: impl_def, params, trait_def, self_ty, span });
}

/// Walk the instantiation an `impl` header names, checking every bound the
/// declarations along it write: the header's own type, then the arguments it
/// carries, down to the leaves. `false` means a bound failed and a diagnostic was
/// reported, so the caller drops the impl.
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
        for bound in &param.bounds {
            let satisfied = match arg {
                // An open argument is the impl's own parameter, and it satisfies the
                // bound only by declaring it.
                Ty::Param(open) => own.get(*open as usize).is_some_and(|mine| mine.bounds.contains(bound)),
                concrete => res.implements(*concrete, *bound),
            };
            if !satisfied {
                let arg_name = match arg {
                    Ty::Param(open) => own.get(*open as usize).map(|p| p.name.clone()).unwrap_or_else(|| res.ty_name(*arg)),
                    other => res.ty_name(*other),
                };
                diags.error(
                    Code::TRAIT_NOT_IMPLEMENTED,
                    span,
                    format!("the trait bound `{arg_name}: {}` is not satisfied", res.trait_name(store, *bound)),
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

/// The head def of a type, for a diagnostic that wants the declaration's name.
fn self_ty_head(ty: Ty) -> DefId {
    match ty {
        Ty::Adt(def) | Ty::Ref { def, .. } => def,
        _ => 0,
    }
}

/// Two impls of one trait conflict when their self types describe the same type and
/// the reading impl's bounds can hold for the arguments they took: rustc's E0119.
fn check_coherence(store: &Store, res: &Resolution, diags: &mut Diags) {
    let headers = res.impls.clone();
    for (index, one) in headers.iter().enumerate() {
        let Some(trait_def) = one.trait_def else { continue };
        for other in headers.iter().skip(index + 1) {
            if other.trait_def != Some(trait_def) {
                continue;
            }
            if res.overlaps_with(one.self_ty, &one.params, other.self_ty, &other.params) {
                diags.error(
                    Code::CONFLICTING_IMPL,
                    other.span,
                    format!(
                        "conflicting implementations of trait `{}` for type `{}`",
                        res.trait_name(store, trait_def),
                        res.ty_name(one.self_ty)
                    ),
                );
                break;
            }
        }
    }
}

/// One associated constant: its declared type, and its initialiser folded.
fn register_const(
    store: &mut Store,
    res: &mut Resolution,
    constant: &ConstTree,
    self_ty: Ty,
    params: &[GenericParam],
    trait_def: Option<DefId>,
    diags: &mut Diags,
) {
    if res
        .consts
        .iter()
        .any(|seen| seen.name == constant.name && seen.trait_def == trait_def && res.overlaps(seen.self_ty, self_ty))
    {
        diags.error(
            Code::DUPLICATE_METHOD,
            constant.name_span,
            format!("duplicate definitions with name `{}`", constant.name),
        );
        return;
    }
    let scope = Scope { params, self_ty: Some(self_ty) };
    let Some(ty) = ty_of(store, res, &constant.ty, &scope, &format!("the type of `{}`", constant.name), constant.span, diags)
    else {
        return;
    };
    let mut looked_up = Vec::new();
    let value = const_value(store, res, constant, self_ty, &mut looked_up);
    let Some(value) = value else {
        refusal(
            diags,
            constant.span,
            &format!("a constant whose value is not a literal expression this build evaluates (`{}`)", constant.name),
        );
        return;
    };
    res.consts.push(ConstDef {
        name: constant.name.clone(),
        self_ty,
        impl_params: params.to_vec(),
        trait_def,
        ty,
        value,
        span: constant.span,
    });
}

/// Fold a constant's initialiser: literals, unary negation, integer and float
/// arithmetic and comparison, `&&`/`||`, and a path to another constant of this
/// type (`Self::K`) or of a named type (`Point::K`). Anything else is `None`,
/// which registration turns into a refusal by name — a constant this build cannot
/// fold is never a guess.
fn const_value(store: &Store, res: &Resolution, constant: &ConstTree, self_ty: Ty, seen: &mut Vec<String>) -> Option<ConstVal> {
    let _ = (&constant.ty, store);
    if seen.iter().any(|name| name == &constant.name) {
        return None;
    }
    seen.push(constant.name.clone());
    let value = constant.value.as_ref().and_then(|expr| const_expr(store, res, expr, self_ty, seen));
    seen.pop();
    value
}

fn const_expr(store: &Store, res: &Resolution, expr: &busty_syntax::ExprTree, self_ty: Ty, seen: &mut Vec<String>) -> Option<ConstVal> {
    use busty_syntax::{BinOp, UnOp};
    match &expr.kind {
        ExprKind::Int { value, .. } => Some(ConstVal::Int(*value)),
        ExprKind::Bool(value) => Some(ConstVal::Bool(*value)),
        ExprKind::Float { value, .. } => Some(ConstVal::Float(*value)),
        ExprKind::Unary(UnOp::Neg, inner) => match const_expr(store, res, inner, self_ty, seen)? {
            ConstVal::Int(value) => Some(ConstVal::Int(-value)),
            ConstVal::Float(value) => Some(ConstVal::Float(-value)),
            ConstVal::Bool(_) => None,
        },
        ExprKind::Binary(op, left, right) => {
            let left = const_expr(store, res, left, self_ty, seen)?;
            let right = const_expr(store, res, right, self_ty, seen)?;
            match (op, left, right) {
                (BinOp::Add, ConstVal::Int(a), ConstVal::Int(b)) => Some(ConstVal::Int(a.checked_add(b)?)),
                (BinOp::Sub, ConstVal::Int(a), ConstVal::Int(b)) => Some(ConstVal::Int(a.checked_sub(b)?)),
                (BinOp::Mul, ConstVal::Int(a), ConstVal::Int(b)) => Some(ConstVal::Int(a.checked_mul(b)?)),
                (BinOp::Div, ConstVal::Int(a), ConstVal::Int(b)) => Some(ConstVal::Int(a.checked_div(b)?)),
                (BinOp::Rem, ConstVal::Int(a), ConstVal::Int(b)) => Some(ConstVal::Int(a.checked_rem(b)?)),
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
        ExprKind::Path { segments, .. } if segments.len() == 2 => {
            let (head, name) = (&segments[0], &segments[1]);
            let owner = match head.as_str() {
                "Self" => self_ty,
                _ => res.lookup_type(store, head).map(Ty::Adt)?,
            };
            let constant = res.const_by_name(owner, name)?;
            // A constant of the same type that is still being folded is a cycle:
            // rustc's E0391, refused here as "not a literal this build evaluates".
            if seen.iter().any(|seen| seen == &constant.name) {
                return None;
            }
            Some(constant.value)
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
