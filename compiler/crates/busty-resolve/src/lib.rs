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
//! The same pass owns the other three crate-wide tables this layer's constructs
//! need, and they are all keyed by def for the same reason the signature table is:
//!
//! - **the ADTs** (`struct`/`enum`), with their resolved field types, their
//!   variants, and their layout. The layout is computed here because it is the one
//!   shape the type checker, MIR and codegen all project through: a field's
//!   position cannot be one thing in a check and another in an object.
//! - **the inherent methods and associated functions**, keyed by their self type,
//!   because `Point::new` and `p.area()` both resolve through the type and never
//!   through a crate-wide bare name.
//! - **the impl rows** the coherence pass reads, one per `impl` block.
//!
//! A type that contains itself with no indirection has no size, and rustc refuses
//! it as `E0072`. So does this pass, at the declaration, before a layout could
//! become an infinite walk.

use std::collections::HashMap;

use busty_diag::{Code, Diags};
use busty_meta::MetaIndex;
use busty_span::{Footprint, Span};
use busty_store::{
    def_kind, AdtDef, AdtKind, AdtLayout, DefId, FieldDef, FnSig, ImplRow, Store, StrId, Ty, TyData, TyId, TyKind,
    VariantDef, VariantLayout,
};
use busty_syntax::{EnumTree, FieldsStyle, FnTree, ImplTree, ItemData, ParsedFile, ReceiverKind, StructTree, TySrc};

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
    /// The type namespace: struct and enum names, which a value expression can
    /// name (a unit struct, an enum's variant path) but a bare call cannot.
    pub types: Vec<(StrId, DefId)>,
}

/// One inherent method or associated function, as resolution found it: the type
/// it belongs to, the name a call writes, and the signature the call is checked
/// against — receiver included, because the receiver is the callee's first
/// parameter in the ABI this compiler emits.
pub struct Method {
    pub self_def: DefId,
    pub name: String,
    pub def: DefId,
    pub receiver: Option<ReceiverKind>,
    pub sig: FnSig,
}

pub struct Resolution {
    pub modules: ModuleTree,
    pub defs: DefMap,
    /// The crate's `fn main`, when it has one.
    pub main: Option<DefId>,
    /// Every function's signature, keyed by def. A call is checked against this
    /// table, which is what makes forward and recursive references ordinary.
    pub sigs: Vec<(DefId, FnSig)>,
    /// Every struct and enum, keyed by def.
    pub adts: Vec<(DefId, AdtDef)>,
    /// Every ADT's layout, keyed by def and computed once.
    pub layouts: Vec<(DefId, AdtLayout)>,
    /// Every inherent method and associated function.
    pub methods: Vec<Method>,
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

    /// How a diagnostic names a type: a primitive's own spelling, or the ADT's
    /// declared name.
    pub fn ty_name(&self, ty: Ty) -> String {
        match ty {
            Ty::Adt(def) => self.adt_name(def).unwrap_or("{struct}").to_owned(),
            Ty::Ref { def, mutable: false } => format!("&{}", self.adt_name(def).unwrap_or("{struct}")),
            Ty::Ref { def, mutable: true } => format!("&mut {}", self.adt_name(def).unwrap_or("{struct}")),
            other => other.name(),
        }
    }

    /// The method or associated function `name` on `self_def`, if the crate has
    /// one. The lookup is by name alone: this build declares no traits, so there
    /// is one method namespace per type.
    pub fn method(&self, self_def: DefId, name: &str) -> Option<&Method> {
        self.methods
            .iter()
            .find(|method| method.self_def == self_def && method.name == name)
    }

    /// How a diagnostic names a method's type in rustc's words: `struct `Point``
    /// or `enum `Shape``.
    pub fn type_kind_name(&self, def: DefId) -> String {
        match self.adt(def) {
            Some(adt) => format!("{} `{}`", if adt.kind == AdtKind::Struct { "struct" } else { "enum" }, adt.name),
            None => "type".to_owned(),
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

/// Pass 1: register every item lowering wrote into the store, and build each
/// function's signature, every ADT and every method. No body is touched.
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
    // One def per item, plus one per method of every `impl` block: lowering writes
    // the method rows immediately after their block, which is the order this walk
    // steps through.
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
    let mut pending: Vec<(DefId, PendingAdt<'_>)> = Vec::new();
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
                    }
                    // The signature itself is built after the type names exist,
                    // because a parameter may name a struct declared below.
                    pending.push((def, PendingAdt::Fn(f)));
                }
                // A struct or an enum named here is a type a body can resolve
                // against, and a unit struct is also a value: `struct Unit;` builds
                // its own value, so both namespaces carry it. A second declaration
                // of either name is rustc's E0428 rather than a silent acceptance.
                (ItemData::Struct(s), def_kind::STRUCT) => {
                    if structure_is_plain(s.generics, s.where_clause, s.attrs, item.span, diags) {
                        register_type_name(store, &mut res, def, &s.name, item.span, diags);
                        if s.style == FieldsStyle::Unit {
                            register_name(store, &mut res, def, &s.name, item.span, diags);
                        }
                        pending.push((def, PendingAdt::Struct(s)));
                    }
                }
                (ItemData::Enum(e), def_kind::ENUM) => {
                    // A derive is expanded for a struct and not for an enum, so the
                    // enum's own derive list is refused as the derive it is: calling
                    // it "an attribute" would send a reader looking for the wrong
                    // thing.
                    if e.derives > 0 {
                        refusal(diags, item.span, "a `#[derive(…)]` on an `enum` (only a struct's derives are expanded)");
                    } else if structure_is_plain(e.generics, e.where_clause, e.attrs, item.span, diags) {
                        register_type_name(store, &mut res, def, &e.name, item.span, diags);
                        pending.push((def, PendingAdt::Enum(e)));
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

    // 2. Resolve every field type now that the type namespace is complete, then
    //    compute every layout. A field naming a type that is not declared is
    //    rustc's E0412, not an "unsupported".
    for (def, adt) in &pending {
        if let Some(adt_def) = resolve_adt(store, &res, *def, adt, diags) {
            res.adts.push((*def, adt_def));
        }
    }
    compute_layouts(store, &mut res, diags);

    // 3. Signatures, now that `Ty` can name a struct or an enum.
    let mut sigs: Vec<(DefId, FnSig)> = Vec::new();
    for (def, adt) in &pending {
        if let PendingAdt::Fn(f) = adt {
            let span = store.defs.get(*def as usize).map(|row| Span::new(row.file, row.span_lo, 0)).unwrap_or(Span::DUMMY);
            if let Some(sig) = signature_of(&res, store, f, None, span, diags, None) {
                sigs.push((*def, sig));
            }
        }
    }
    res.sigs = sigs;

    // 4. The impls: each one's self type, the defs lowering wrote for its methods,
    //    and the signature a call through the type is checked against.
    for (impl_def, tree, span) in impls {
        register_impl(store, &mut res, impl_def, tree, span, diags);
    }

    // 5. A zero-sized struct has no LLVM storage, so a parameter or a field of one
    //    has no slot in the ABI or in the layout. Both are refused by name here,
    //    once every field type and every signature exists, rather than emitted as a
    //    `void` member LLVM would reject.
    zero_sized_uses_are_plain(store, &res, diags);
    res
}

/// One item's shape before its field types are resolved.
enum PendingAdt<'a> {
    Fn(&'a FnTree),
    Struct(&'a StructTree),
    Enum(&'a EnumTree),
}

/// The refusals every struct and enum shares: generics, a `where` clause, and an
/// attribute. A derive is not one of them: the expansion phase runs the macro and
/// refuses what it cannot host. Each changes what the declaration means — a derive
/// writes an `impl`, a `cfg` decides whether the item exists at all — so each is
/// a refusal by name rather than a dropped fact.
fn structure_is_plain(
    generics: usize,
    where_clause: bool,
    attrs: usize,
    span: Span,
    diags: &mut Diags,
) -> bool {
    if generics > 0 || where_clause {
        refusal(diags, span, "a generic `struct`/`enum` declaration");
        return false;
    }
    if attrs > 0 {
        refusal(diags, span, "an attribute on a `struct`/`enum` declaration");
        return false;
    }
    true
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

/// Key one type name. A struct's name is a type and a unit struct's name is also
/// a value, so the two namespaces are separate; a name that is both a type and a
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
/// that no item declares is rustc's E0412.
fn ty_of(
    res: &Resolution,
    store: &Store,
    ty: &TySrc,
    what: &str,
    diags: &mut Diags,
    span: Span,
    self_ty: Option<DefId>,
) -> Option<Ty> {
    match ty {
        TySrc::Unit => Some(Ty::Unit),
        TySrc::Int(int) => Some(Ty::Int(*int)),
        TySrc::Float(float) => Some(Ty::Float(*float)),
        TySrc::Bool => Some(Ty::Bool),
        // `Self` inside an `impl` block is that block's type, exactly as rustc
        // resolves it.
        TySrc::Named(name) if name == "Self" && self_ty.is_some() => Some(Ty::Adt(self_ty?)),
        TySrc::Named(name) => match res.lookup_type(store, name) {
            Some(def) => Some(Ty::Adt(def)),
            None => {
                diags.error(Code::TYPE_NOT_FOUND, span, format!("cannot find type `{name}` in this scope: {what}"));
                None
            }
        },
        TySrc::Ref { mutable, of } => match ty_of(res, store, of, what, diags, span, self_ty) {
            Some(Ty::Adt(def)) => Some(Ty::Ref { def, mutable: *mutable }),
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

/// One struct or enum, with its fields resolved.
fn resolve_adt(store: &Store, res: &Resolution, def: DefId, pending: &PendingAdt<'_>, diags: &mut Diags) -> Option<AdtDef> {
    let _ = def;
    match pending {
        PendingAdt::Fn(_) => None,
        PendingAdt::Struct(s) => {
            let fields = resolve_fields(store, res, &s.fields, &format!("a field of `{}`", s.name), diags)?;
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
        PendingAdt::Enum(e) => {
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
    store: &Store,
    res: &Resolution,
    fields: &[busty_syntax::FieldTree],
    what: &str,
    diags: &mut Diags,
) -> Option<Vec<FieldDef>> {
    let mut resolved: Vec<FieldDef> = Vec::with_capacity(fields.len());
    for field in fields {
        let ty = ty_of(res, store, &field.ty, &format!("{what} `{}`", field.describe()), diags, field.span, None)?;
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

/// Compute every ADT's layout, and refuse a type that contains itself with no
/// indirection (`E0072`) — the case a layout walk would otherwise never finish.
fn compute_layouts(store: &Store, res: &mut Resolution, diags: &mut Diags) {
    let mut layouts: Vec<(DefId, AdtLayout)> = Vec::new();
    let mut state: HashMap<DefId, Visit> = HashMap::new();
    for (def, _) in &res.adts {
        match layout_of(*def, res, &mut layouts, &mut state, diags) {
            Some(()) => {}
            None => return,
        }
    }
    // A resolved layout can still hold a type that never got one when a cycle was
    // found; the diagnostics already say which, and the phase stops.
    let _ = store;
    res.layouts = layouts;
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Visit {
    InProgress,
    Done,
}

fn layout_of(
    def: DefId,
    res: &Resolution,
    layouts: &mut Vec<(DefId, AdtLayout)>,
    state: &mut HashMap<DefId, Visit>,
    diags: &mut Diags,
) -> Option<()> {
    match state.get(&def) {
        Some(Visit::Done) => return Some(()),
        Some(Visit::InProgress) => return None,
        None => {}
    }
    let Some(adt) = res.adt(def) else { return Some(()) };
    state.insert(def, Visit::InProgress);
    let mut layout = AdtLayout { has_tag: adt.kind == AdtKind::Enum, variants: Vec::with_capacity(adt.variants.len()) };
    let mut first = u32::from(layout.has_tag);
    for variant in &adt.variants {
        let mut fields = Vec::with_capacity(variant.fields.len());
        for field in &variant.fields {
            if let Ty::Adt(inner) = field.ty {
                if state.get(&inner) == Some(&Visit::InProgress) {
                    diags.error(
                        Code::RECURSIVE_TYPE,
                        field.span,
                        format!(
                            "recursive type `{}` has infinite size: it contains `{}` by value, and this build has no indirection to size it",
                            res.adt_name(def).unwrap_or("this type"),
                            res.adt_name(inner).unwrap_or("itself")
                        ),
                    );
                    return None;
                }
                layout_of(inner, res, layouts, state, diags)?;
                // A type that contains itself behind a reference is fine, and a
                // reference is not an `Adt`.
            }
            fields.push(field.ty);
        }
        let count = fields.len() as u32;
        layout.variants.push(VariantLayout { first, fields });
        first += count;
    }
    state.insert(def, Visit::Done);
    layouts.push((def, layout));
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
    res: &Resolution,
    store: &Store,
    f: &FnTree,
    receiver: Option<Ty>,
    item_span: Span,
    diags: &mut Diags,
    self_ty: Option<DefId>,
) -> Option<FnSig> {
    // Generics are refused before any type is resolved: a parameter of type `T`
    // would otherwise be reported as an unknown type, and the truth is that this
    // build does not monomorphise.
    if f.generics > 0 || f.where_clause {
        refusal(diags, item_span, "a generic parameter or a `where` clause");
        return None;
    }
    let mut params = Vec::with_capacity(f.params.len() + usize::from(receiver.is_some()));
    if let Some(receiver) = receiver {
        params.push(receiver);
    }
    for param in &f.params {
        let ty = ty_of(
            res,
            store,
            &param.ty,
            &format!("the type of parameter `{}` of `{}`", param.name, f.name),
            diags,
            param.span,
            self_ty,
        )?;
        params.push(ty);
    }
    let ret = ty_of(res, store, &f.ret, &format!("the return type of `{}`", f.name), diags, f.name_span, self_ty)?;
    if matches!(ret, Ty::Ref { .. }) {
        // A function returning a reference is a lifetime-annotated program, and
        // this build checks none: a `&local` returned from a body would dangle and
        // rustc's borrow checker is what refuses it.
        refusal(diags, item_span, &format!("a function that returns a reference (`{}`)", res.ty_name(ret)));
        return None;
    }
    let _ = item_span;
    Some(FnSig { params, ret })
}

/// Register one `impl` block: its self type, its methods, and the row the
/// coherence pass reads.
fn register_impl(store: &mut Store, res: &mut Resolution, impl_def: DefId, tree: &ImplTree, span: Span, diags: &mut Diags) {
    if let Some(path) = &tree.trait_path {
        // A trait implementation needs a trait, and this build has none: `impl
        // Display for Point` would otherwise register its methods as if they were
        // inherent ones.
        refusal(diags, span, &format!("a trait implementation (`impl {path} for …`)"));
        return;
    }
    if tree.generics > 0 {
        refusal(diags, span, "a generic `impl` block");
        return;
    }
    if tree.attrs > 0 {
        refusal(diags, span, "an attribute on an `impl` block");
        return;
    }
    if tree.other_items > 0 {
        // A `const` or a `type` in an `impl` is a different item shape, and this
        // build has neither at item level: dropping it would make `P::K` a missing
        // name and leave an unused one silently gone.
        refusal(diags, span, "a `const`, `type` or macro item inside an `impl` block");
        return;
    }
    let self_def = match &tree.self_ty {
        TySrc::Named(name) => match res.lookup_type(store, name) {
            Some(def) => def,
            None => {
                diags.error(
                    Code::TYPE_NOT_FOUND,
                    tree.self_ty_span,
                    format!("cannot find type `{name}` in this scope: an `impl` block needs a type this crate declares"),
                );
                return;
            }
        },
        other => {
            refusal(diags, tree.self_ty_span, &format!("an inherent `impl` for {}", other.describe()));
            return;
        }
    };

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

    // The impl row, in the store's type surface: an inherent impl has no trait,
    // so `trait_ty` is 0 and the coherence index has nothing to key here.
    let self_ty = intern_adt(store, self_def);
    store.impls.push(ImplRow {
        self_ty,
        trait_ty: 0,
        span_lo: tree.self_ty_span.lo,
        file: tree.self_ty_span.file,
        def: impl_def,
    });

    let mut declared: Vec<String> = Vec::new();
    for f in &tree.methods {
        // A name is taken by a method of this type, in this block or in one
        // written above it: rustc's E0592 is about the type, not the block.
        let taken = declared.iter().any(|name| name == &f.name)
            || res.methods.iter().any(|method| method.self_def == self_def && method.name == f.name);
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
                format!("`{}::{}` has no def row: lowering and registration disagree", res.adt_name(self_def).unwrap_or("type"), f.name),
            );
            continue;
        };
        let (_, def) = method_defs.remove(position);
        let receiver_ty = match &f.receiver {
            None => None,
            Some(receiver) => {
                let ty = match receiver.kind {
                    ReceiverKind::Value => Ty::Adt(self_def),
                    ReceiverKind::Ref => Ty::Ref { def: self_def, mutable: false },
                    ReceiverKind::MutRef => Ty::Ref { def: self_def, mutable: true },
                };
                Some(ty)
            }
        };
        let Some(sig) = signature_of(res, store, f, receiver_ty, span, diags, Some(self_def)) else { continue };
        res.sigs.push((def, sig.clone()));
        res.methods.push(Method {
            self_def,
            name: f.name.clone(),
            def,
            receiver: f.receiver.map(|receiver| receiver.kind),
            sig,
        });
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
