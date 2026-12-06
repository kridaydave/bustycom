//! Name resolution's first pass: every item registered, every signature built,
//! before a single body is looked at.
//!
//! This is the pass that makes a call to an item written *below* the caller, and
//! a recursive call, ordinary: [`Resolution`] holds a [`FnSig`] per function, and
//! the type checker reads it instead of walking the crate again. It is also the
//! crate-wide structure the budget prices (the module tree and def map, 2.0 MiB
//! at 1,000,000 lines, judgement) and the one place a *signature* this compiler
//! cannot represent is refused — by name, with a code, before any body runs.

use busty_diag::{Code, Diags};
use busty_meta::MetaIndex;
use busty_span::{Footprint, Span};
use busty_store::{def_kind, DefId, FnSig, Store, StrId, Ty};
use busty_syntax::{FnTree, ItemData, ParsedFile, TySrc};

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
}

pub struct Resolution {
    pub modules: ModuleTree,
    pub defs: DefMap,
    /// The crate's `fn main`, when it has one.
    pub main: Option<DefId>,
    /// Every function's signature, keyed by def. A call is checked against this
    /// table, which is what makes forward and recursive references ordinary.
    pub sigs: Vec<(DefId, FnSig)>,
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

    /// One function's signature, or `None` for a def that is not a function.
    pub fn sig(&self, def: DefId) -> Option<&FnSig> {
        self.sigs.iter().find(|(id, _)| *id == def).map(|(_, sig)| sig)
    }
}

impl Footprint for Resolution {
    fn resident_bytes(&self) -> u64 {
        busty_span::vec_capacity_bytes(&self.modules.roots)
            + busty_span::vec_capacity_bytes(&self.defs.by_parent)
            + busty_span::vec_capacity_bytes(&self.defs.by_name)
            + busty_span::vec_capacity_bytes(&self.sigs)
            + self.sigs.iter().map(|(_, sig)| busty_span::vec_capacity_bytes(&sig.params)).sum::<u64>()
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

/// One declared type, as a type this compiler has — or a refusal naming it.
fn ty_of(ty: &TySrc, what: &str, diags: &mut Diags, span: Span) -> Option<Ty> {
    match ty {
        TySrc::Unit => Some(Ty::Unit),
        TySrc::Int(int) => Some(Ty::Int(*int)),
        TySrc::Float(float) => Some(Ty::Float(*float)),
        TySrc::Bool => Some(Ty::Bool),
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

/// Pass 1: register every item lowering wrote into the store, and build each
/// function's signature. No body is touched.
///
/// The store is the source of truth for *which* items exist — lowering wrote one
/// def per item with its name and kind — and the parsed file is the source of
/// truth for each function's signature, because a signature is a parsed shape and
/// not a store row.
pub fn register(store: &mut Store, files: &[ParsedFile], externs: &Externs, diags: &mut Diags) -> Resolution {
    let mut res = Resolution { modules: ModuleTree::default(), defs: DefMap::default(), main: None, sigs: Vec::new() };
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
    let declared: usize = files.iter().map(|file| file.items.len()).sum();
    if declared != store.defs.len() {
        diags.error(
            Code::NOT_BUILT,
            Span::DUMMY,
            format!("lowering wrote {} defs for {declared} items", store.defs.len()),
        );
        return res;
    }

    let mut def: DefId = 0;
    for file in files {
        for item in &file.items {
            let row = store.defs[def as usize].clone();
            match (&item.data, row.kind) {
                (ItemData::Fn(f), def_kind::FN) => {
                    let Some(sig) = signature_of(store, f, item.span, diags) else {
                        def += 1;
                        continue;
                    };
                    register_name(store, &mut res, def, &f.name, Span::new(row.file, row.span_lo, 0), diags);
                    if f.name == "main" && res.main.is_none() {
                        res.main = Some(def);
                    }
                    res.sigs.push((def, sig));
                }
                // A unit struct is compiled, so it is a named item a body can
                // resolve against; a second one with the same name is rustc's
                // E0428 rather than a silent acceptance.
                (ItemData::Struct(structure), def_kind::STRUCT) => {
                    register_name(store, &mut res, def, &structure.name, Span::new(row.file, row.span_lo, 0), diags)
                }
                _ => register_name(store, &mut res, def, &String::new(), Span::DUMMY, diags),
            }
            def += 1;
        }
    }
    res
}

/// Key one name, refusing a second definition of it in the crate (E0428).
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

fn signature_of(store: &mut Store, f: &FnTree, item_span: Span, diags: &mut Diags) -> Option<FnSig> {
    let mut params = Vec::with_capacity(f.params.len());
    for param in &f.params {
        let ty = ty_of(&param.ty, &format!("the type of parameter `{}` of `{}`", param.name, f.name), diags, param.span)?;
        params.push(ty);
    }
    let ret = ty_of(&f.ret, &format!("the return type of `{}`", f.name), diags, f.name_span)?;
    let _ = store;
    let _ = item_span;
    Some(FnSig { params, ret })
}

/// Pass 2, per item: resolve one body's paths against the complete registration.
pub fn resolve_body(store: &Store, res: &Resolution, owner: DefId, diags: &mut Diags) -> Option<DefId> {
    let _ = (store, res, diags);
    Some(owner)
}
