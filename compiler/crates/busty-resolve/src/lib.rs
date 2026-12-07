//! Name resolution: the module tree, every `use`, and the two passes that make a
//! path mean one item.
//!
//! Pass 1 registers the crate — one module tree, one name per module and
//! namespace, the imports resolved into the modules that wrote them, every
//! function's signature, every ADT with its layout, and every inherent method.
//! Pass 2 (which the type checker runs per body through this module's path
//! functions) resolves a written path against that tree. Nothing downstream
//! searches a crate-wide name: `Point` in `mod a` and `Point` in `mod b` are two
//! items, and a call in `a` reaching `b`'s has to say so.
//!
//! Three things this pass owns that read like details and are not:
//!
//! - **Module membership.** A name is registered in the module that declares it,
//!   so `fn helper` written in `mod a` is not `helper` in the crate root, which
//!   is what makes a multi-file crate mean what rustc means.
//! - **Visibility.** `pub`, `pub(crate)`, `pub(super)` and no modifier are
//!   enforced where a path crosses a module boundary, with rustc's codes:
//!   `E0603` for an item or a module the reader may not see, `E0616` for a
//!   private field.
//! - **Imports.** A `use` is resolved into the importing module under the name
//!   it binds, with the visibility the declaration asked for — which is what
//!   makes a re-export a re-export rather than a second definition.
//!
//! A signature this build cannot represent is refused here, by name and with a
//! code, before any body runs.

use std::collections::HashMap;

use busty_diag::{Code, Diags};
use busty_meta::MetaIndex;
use busty_span::{Footprint, Span};
use busty_store::{
    def_kind, AdtDef, AdtKind, AdtLayout, DefId, FieldDef, FieldVis, FnSig, ImplRow, Store, StrId, Ty, TyData, TyId,
    TyKind, VariantDef, VariantLayout,
};
use busty_syntax::{
    EnumTree, FieldsStyle, FnTree, ImplTree, ItemData, ItemTree, ModTree, ParsedFile, ReceiverKind, StructTree, TySrc,
    UseLeaf, Vis,
};

/// The dependencies this compilation can name, in `--extern` order. Empty in
/// every build this compiler can currently do: reading rustc's `.rmeta` is
/// `busty-meta`'s work and is not built yet, so a crate with a dependency is
/// refused by the driver rather than resolved against nothing.
#[derive(Default)]
pub struct Externs {
    pub crates: Vec<MetaIndex>,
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
}

/// The namespace a final path segment is looked up in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Namespace {
    Value,
    Type,
}

/// Why a path did not resolve, in rustc's code and rustc's words. The caller
/// decides whether to print it: a type checker that is trying a struct literal
/// against a type path wants to try the variant reading before saying anything.
#[derive(Clone, Debug)]
pub struct PathError {
    pub code: Code,
    pub message: String,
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
    /// How visible the method is, and the module it is declared in: rustc's
    /// `E0624` is this check, and a method is not public just because its type is.
    pub vis: Vis,
    pub at: ModuleId,
}

pub struct Resolution {
    pub modules: ModuleTree,
    /// The crate's `fn main`, when it has one: a `fn main` declared in the crate
    /// root and not one a `use` put there.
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
    /// The module every item was declared in, keyed by def: the context a body's
    /// paths are resolved from, and the module a private item is readable in.
    pub places: Vec<(DefId, ModuleId)>,
    /// The unit structs. A unit struct is a type and a value, so an import of it
    /// binds both namespaces — read from the declared shape rather than from the
    /// signature tables, which are not built when imports resolve.
    unit_structs: Vec<DefId>,
    /// Every enum's variant names, keyed by def: a variant is a thing a `use` can
    /// name, and `use E::V` has to be told apart from a module path at import time,
    /// before the ADT table exists.
    enum_variants: Vec<(DefId, Vec<String>)>,
}

impl Resolution {
    fn module(&self, id: ModuleId) -> &Module {
        &self.modules.modules[id as usize]
    }

    /// The module an item was declared in. An item this table does not know (a
    /// def the caller made up) reads as the crate root, which is where a
    /// resolution that never happened has to start.
    pub fn module_of(&self, def: DefId) -> ModuleId {
        self.places.iter().find(|(id, _)| *id == def).map(|(_, module)| *module).unwrap_or(CRATE_ROOT)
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
        self.module(module).children.iter().find(|child| store.get_str(child.name) == Some(name))
    }

    /// A name declared in or imported into `module`, in one namespace.
    fn binding(&self, store: &Store, module: ModuleId, name: &str, ns: Namespace) -> Option<&Name> {
        let scope = self.module(module);
        Self::find(if ns == Namespace::Type { &scope.types } else { &scope.values }, store, name)
    }

    /// The item a bare name names in `module`, if the module declares or imports
    /// one in the value namespace.
    pub fn lookup_value(&self, store: &Store, module: ModuleId, name: &str) -> Option<DefId> {
        self.binding(store, module, name, Namespace::Value).map(|entry| entry.def)
    }

    /// The item a *type* name names in `module`, if the module declares or
    /// imports one.
    pub fn lookup_type(&self, store: &Store, module: ModuleId, name: &str) -> Option<DefId> {
        self.binding(store, module, name, Namespace::Type).map(|entry| entry.def)
    }

    /// The module a bare name names in `module`, if the module declares or
    /// imports one.
    pub fn lookup_module(&self, store: &Store, module: ModuleId, name: &str) -> Option<ModuleId> {
        self.child(store, module, name).map(|child| child.module)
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
        self.methods.iter().find(|method| method.self_def == self_def && method.name == name)
    }

    /// Whether a caller in module `from` may name `method`: a private method is
    /// reachable only from the module that declares it and its descendants, which
    /// is rustc's `E0624`.
    pub fn method_visible(&self, method: &Method, from: ModuleId) -> bool {
        self.visible(&method.vis, method.at, from)
    }

    /// How a diagnostic names a method's type in rustc's words: `struct `Point``
    /// or `enum `Shape``.
    pub fn type_kind_name(&self, def: DefId) -> String {
        match self.adt(def) {
            Some(adt) => format!("{} `{}`", if adt.kind == AdtKind::Struct { "struct" } else { "enum" }, adt.name),
            None => "type".to_owned(),
        }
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
        // a type, an expression, a pattern — answers it the same way: it names an
        // external crate, and this build loads no crate but its own.
        if segments[0] == "::" {
            return Err(PathError {
                code: Code::RESOLVE_FAILED,
                message: format!(
                    "a path starting with `::` names a crate, and `{}` is not one this build can name",
                    segments.get(1).cloned().unwrap_or_default()
                ),
            });
        }
        if leading {
            // `::name` is an external crate's name and nothing else, and this
            // build loads no crate but its own. The keywords are not crate names:
            // rustc refuses a global path that starts with one, and it is a
            // resolve failure rather than an unresolved import.
            if matches!(segments[0].as_str(), "crate" | "self" | "super") {
                return Err(PathError {
                    code: Code::RESOLVE_FAILED,
                    message: format!("global paths cannot start with `{}`", segments[0]),
                });
            }
            return Err(PathError {
                code: Code::RESOLVE_FAILED,
                message: format!(
                    "a path starting with `::` names a crate, and `{}` is not one this build can name",
                    segments[0]
                ),
            });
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
            let Some(child) = self.child(store, module, segment) else {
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
            module = child.module;
        }
        Ok(module)
    }

    /// How a diagnostic names a module: `crate` for the root, and the full path
    /// below it otherwise.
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
        parts.join("::")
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
        let Some(entry) = self.binding(store, module, last, ns) else {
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
                message: format!("{} `{last}` is private", noun_of(store, entry.def)),
            });
        }
        Ok(entry.def)
    }

    /// Resolve a path whose segments all name modules, from the module `from`.
    /// The caller wants to know whether a prefix is a real module path at all —
    /// a struct literal asks this to tell `m::Missing` (a module that exists, no
    /// struct in it) from `nosuch::Missing` (no module either).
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
}

/// The word rustc uses for an item's kind in a privacy diagnostic.
fn noun_of(store: &Store, def: DefId) -> &'static str {
    match store.defs.get(def as usize).map(|row| row.kind) {
        Some(def_kind::FN) => "function",
        Some(def_kind::STRUCT) => "struct",
        Some(def_kind::ENUM) => "enum",
        Some(def_kind::METHOD) => "method",
        _ => "item",
    }
}

impl Footprint for Resolution {
    fn resident_bytes(&self) -> u64 {
        let mut total = 0u64;
        total += busty_span::vec_capacity_bytes(&self.modules.modules);
        for module in &self.modules.modules {
            total += module.name.len() as u64;
            total += busty_span::vec_capacity_bytes(&module.values);
            total += busty_span::vec_capacity_bytes(&module.types);
            total += busty_span::vec_capacity_bytes(&module.children);
            total += busty_span::vec_capacity_bytes(&module.imports);
        }
        total += busty_span::vec_capacity_bytes(&self.places);
        total += busty_span::vec_capacity_bytes(&self.sigs);
        total += self.sigs.iter().map(|(_, sig)| busty_span::vec_capacity_bytes(&sig.params)).sum::<u64>();
        total += busty_span::vec_capacity_bytes(&self.adts);
        total += self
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
            .sum::<u64>();
        total += busty_span::vec_capacity_bytes(&self.layouts);
        total += self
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
            .sum::<u64>();
        total += busty_span::vec_capacity_bytes(&self.methods);
        total += self.methods.iter().map(|method| method.name.len() as u64).sum::<u64>();
        total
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

/// Pass 1: register the module tree and every item lowering wrote into the store,
/// build each module's names and imports, then each signature, ADT and method. No
/// body is touched.
///
/// The store is the source of truth for *which* items exist — lowering wrote one
/// def per item with its name and kind — and the parsed tree is the source of
/// truth for each item's shape and module, because a signature is a parsed shape
/// and not a store row.
pub fn register(store: &mut Store, files: &[ParsedFile], externs: &Externs, diags: &mut Diags) -> Resolution {
    let mut res = Resolution {
        modules: ModuleTree { modules: vec![Module {
            def: None,
            parent: None,
            name: String::new(),
            values: Vec::new(),
            types: Vec::new(),
            children: Vec::new(),
            imports: Vec::new(),
        }] },
        main: None,
        sigs: Vec::new(),
        adts: Vec::new(),
        layouts: Vec::new(),
        methods: Vec::new(),
        places: Vec::new(),
        unit_structs: Vec::new(),
        enum_variants: Vec::new(),
    };
    if !externs.crates.is_empty() {
        diags.error(
            Code::UNSUPPORTED,
            Span::DUMMY,
            "resolving against a dependency's metadata is not implemented in this build",
        );
    }
    // The driver splices a `mod name;` file's items into the module it declares,
    // so the whole crate is one parsed tree. A second parsed file here would be
    // items with no module to belong to.
    let [root] = files else {
        diags.error(
            Code::NOT_BUILT,
            Span::DUMMY,
            format!("registration was handed {} parsed files, and the crate is one tree", files.len()),
        );
        return res;
    };
    // Lowering creates one def per item, in item order, before this pass runs, and
    // methods immediately after the impl block that holds them. The two walks
    // share their order — a module's own row, then its items — so a signature is
    // always attached to the def its own item produced; a length mismatch is this
    // compiler's own bug and says so rather than silently pairing the wrong rows.
    let items = count_items(&root.items);
    let methods = count_methods(&root.items);
    if items + methods != store.defs.len() {
        diags.error(
            Code::NOT_BUILT,
            Span::DUMMY,
            format!("lowering wrote {} defs for {items} items and {methods} methods", store.defs.len()),
        );
        return res;
    }

    // 1. Every name, in one walk, so a type declared below its use resolves and a
    //    duplicate is refused before anything else can be attached to it. The ADT
    //    rows are written with their variant and field *shapes* here; their field
    //    types wait for every name to exist.
    let mut pending: Vec<(DefId, PendingAdt<'_>, ModuleId)> = Vec::new();
    let mut impls: Vec<(DefId, &ImplTree, Span, ModuleId)> = Vec::new();
    let mut def: DefId = 0;
    register_items(store, &mut res, &root.items, CRATE_ROOT, &mut def, &mut pending, &mut impls, diags);

    // 2. The imports, now that every module and item exists. A `use` is resolved
    //    against the tree and written into the importing module's own namespaces.
    resolve_imports(store, &mut res, diags);
    if diags.has_errors() {
        return res;
    }

    // 3. Resolve every field type now that the type namespace is complete, then
    //    compute every layout. A field naming a type that is not declared is
    //    rustc's E0425 — probed on 1.96, which does not use E0412 for it.
    for (def, adt, module) in &pending {
        if let Some(adt_def) = resolve_adt(store, &res, *module, adt, diags) {
            res.adts.push((*def, adt_def));
        }
    }
    compute_layouts(store, &mut res, diags);

    // 4. Signatures, now that `Ty` can name a struct or an enum.
    let mut sigs: Vec<(DefId, FnSig)> = Vec::new();
    for (def, adt, module) in &pending {
        if let PendingAdt::Fn(f) = adt {
            let span = store.defs.get(*def as usize).map(|row| Span::new(row.file, row.span_lo, 0)).unwrap_or(Span::DUMMY);
            if let Some(sig) = signature_of(&res, store, *module, f, None, span, diags, None) {
                sigs.push((*def, sig));
            }
        }
    }
    res.sigs = sigs;

    // 5. The impls: each one's self type, the defs lowering wrote for its methods,
    //    and the signature a call through the type is checked against.
    for (impl_def, tree, span, module) in impls {
        register_impl(store, &mut res, module, impl_def, tree, span, diags);
    }

    // 6. A zero-sized struct has no LLVM storage, so a parameter or a field of one
    //    has no slot in the ABI or in the layout. Both are refused by name here,
    //    once every field type and every signature exists, rather than emitted as a
    //    `void` member LLVM would reject.
    zero_sized_uses_are_plain(store, &res, diags);
    res
}

/// How many defs one list of items — modules and their contents included — owns.
fn count_items(items: &[ItemTree]) -> usize {
    items
        .iter()
        .map(|item| match &item.data {
            ItemData::Mod(tree) => 1 + tree.items.as_deref().map(count_items).unwrap_or(0),
            _ => 1,
        })
        .sum()
}

/// How many method defs the impl blocks in one list of items own.
fn count_methods(items: &[ItemTree]) -> usize {
    items
        .iter()
        .map(|item| match &item.data {
            ItemData::Impl(tree) => tree.methods.len(),
            ItemData::Mod(tree) => tree.items.as_deref().map(count_methods).unwrap_or(0),
            _ => 0,
        })
        .sum()
}

#[allow(clippy::too_many_arguments)]
fn register_items<'a>(
    store: &mut Store,
    res: &mut Resolution,
    items: &'a [ItemTree],
    module: ModuleId,
    def: &mut DefId,
    pending: &mut Vec<(DefId, PendingAdt<'a>, ModuleId)>,
    impls: &mut Vec<(DefId, &'a ImplTree, Span, ModuleId)>,
    diags: &mut Diags,
) {
    for item in items {
        res.places.push((*def, module));
        match (&item.data, kind_of(store, *def)) {
            (ItemData::Fn(f), def_kind::FN) => {
                register_name(store, res, module, *def, &f.name, &f.visibility, item.span, diags);
                if f.name == "main" && module == CRATE_ROOT && res.main.is_none() {
                    res.main = Some(*def);
                }
                // The signature itself is built after the type names exist,
                // because a parameter may name a struct declared below.
                pending.push((*def, PendingAdt::Fn(f), module));
            }
            // A struct or an enum named here is a type a body can resolve
            // against, and a unit struct is also a value: `struct Unit;` builds
            // its own value, so both namespaces carry it. A second declaration
            // of either name is rustc's E0428 rather than a silent acceptance.
            (ItemData::Struct(s), def_kind::STRUCT) => {
                if structure_is_plain(s.generics, s.where_clause, s.attrs, item.span, diags) {
                    register_type_name(store, res, module, *def, &s.name, &s.visibility, item.span, diags);
                    if s.style == FieldsStyle::Unit {
                        register_name(store, res, module, *def, &s.name, &s.visibility, item.span, diags);
                        res.unit_structs.push(*def);
                    }
                    pending.push((*def, PendingAdt::Struct(s), module));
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
                    register_type_name(store, res, module, *def, &e.name, &e.visibility, item.span, diags);
                    res.enum_variants.push((*def, e.variants.iter().map(|variant| variant.name.clone()).collect()));
                    pending.push((*def, PendingAdt::Enum(e), module));
                }
            }
            (ItemData::Impl(tree), def_kind::IMPL) => impls.push((*def, tree, item.span, module)),
            (ItemData::Mod(tree), _) => {
                let child = register_module(store, res, module, *def, tree, item.span, diags);
                if let Some(nested) = &tree.items {
                    // A module's def is one row; its items follow it. A module
                    // registration refused has no scope to write into, so its items
                    // are skipped — and their defs are still stepped over, because
                    // the store wrote a row for each of them.
                    *def += 1;
                    match child {
                        Some(child) => register_items(store, res, nested, child, def, pending, impls, diags),
                        None => *def += count_items(nested) as DefId,
                    }
                    continue;
                }
            }
            (ItemData::Use(tree), _) => {
                for leaf in &tree.leaves {
                    res.modules.modules[module as usize]
                        .imports
                        .push(Import { vis: tree.visibility.clone(), leaf: leaf.clone() });
                }
                if tree.attrs > 0 {
                    refusal(diags, item.span, "an attribute on a `use` declaration");
                }
            }
            _ => register_name(store, res, module, *def, "", &Vis::Private, Span::DUMMY, diags),
        }
        // The method rows that follow an `impl` block's own row are this item's,
        // so the walk steps over them here; `register_impl` finds them by parent.
        *def += 1;
        if let ItemData::Impl(tree) = &item.data {
            *def += tree.methods.len() as DefId;
        }
    }
}

/// The kind the store wrote for one def, or `OTHER` for a def that is not there.
fn kind_of(store: &Store, def: DefId) -> u8 {
    store.defs.get(def as usize).map(|row| row.kind).unwrap_or(def_kind::OTHER)
}

/// Register one `mod` item: its name in its parent's module namespace, and a
/// fresh module for its items.
fn register_module(
    store: &mut Store,
    res: &mut Resolution,
    parent: ModuleId,
    def: DefId,
    tree: &ModTree,
    span: Span,
    diags: &mut Diags,
) -> Option<ModuleId> {
    if tree.attrs > 0 {
        // `#[cfg]` decides whether the module exists at all and `#[path]` moves
        // the file it names; dropping either would compile a different crate.
        refusal(diags, span, "an attribute on a `mod` item");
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
    });
    res.modules.modules[parent as usize].children.push(Child {
        name: name_id,
        module: id,
        vis: tree.visibility.clone(),
        imported: false,
    });
    Some(id)
}

/// Resolve every `use` in the crate into the module that wrote it.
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
    for (module, vis, leaf) in written {
        if leaf.glob {
            refusal(diags, leaf.span, "a glob import (`use path::*`)");
            continue;
        }
        if let Vis::In(path) = &vis {
            refusal(diags, leaf.span, &format!("`pub(in {path})` (this build has `pub`, `pub(crate)` and `pub(super)`)"));
            continue;
        }
        pending.push((module, vis, leaf));
    }
    // A `use` may name a name another `use` binds — `pub use crate::shapes::Point;`
    // in one module and `use crate::shapes::Point;` in another, in either order — so
    // the pass runs to a fixpoint: a full round that binds nothing leaves only
    // imports that cannot resolve, and those are the errors.
    while !pending.is_empty() {
        let mut deferred: Vec<(ModuleId, Vis, UseLeaf)> = Vec::new();
        let mut bound = 0usize;
        for (module, vis, leaf) in pending {
            match resolve_leaf(res, store, module, &vis, &leaf) {
                Ok((target, name)) => {
                    bind(store, res, module, &name, target, &vis, leaf.span, diags);
                    bound += 1;
                }
                Err(_) => deferred.push((module, vis, leaf)),
            }
        }
        if bound == 0 {
            for (module, vis, leaf) in deferred {
                if let Err(error) = resolve_leaf(res, store, module, &vis, &leaf) {
                    diags.error(error.code, leaf.span, error.message);
                }
            }
            return;
        }
        pending = deferred;
    }
}

/// Resolve one `use` leaf to the module or item it names, and the name it binds.
///
/// A path's first segment is `crate`, `self`, `super`, a module of the importing
/// module, or — for a one-segment leaf — an item of it. A name that resolves to
/// nothing is rustc's `E0432`, and rustc quotes the longest prefix that failed
/// with the segment that failed: `use crate::nope::f;` is "unresolved import
/// `crate::nope`".
fn resolve_leaf(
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
    if enum_variant_import(res, store, from, segments, leaf.leading_colon) {
        return Err(PathError {
            code: Code::UNSUPPORTED,
            message: "importing an enum variant is not implemented in this build".to_owned(),
        });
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
        return Ok((Target { module: Some(module), defs: Vec::new() }, alias.clone()));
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
            return Ok((Target { module: Some(module), defs: Vec::new() }, alias.clone()));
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
        return Ok((Target { module: Some(child.module), defs: Vec::new() }, name));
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
        return Ok((Target { module: Some(child.module), defs }, name));
    }
    let defs = holders(res, store, module, last);
    if !defs.is_empty() {
        for def in &defs {
            let Some(entry) = binding_of(res, store, module, last, *def) else { continue };
            if !res.visible(&entry.vis, module, from) {
                return Err(PathError {
                    code: Code::PRIVATE_ITEM,
                    message: format!("{} `{last}` is private", noun_of(store, entry.def)),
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
                    message: format!("{} `{last}` is private", noun_of(store, entry.def)),
                });
            }
        }
        return Ok((Target { module: None, defs }, name));
    }
    let mut written: Vec<String> = path.to_vec();
    written.push(last.clone());
    Err(PathError { code: Code::UNRESOLVED_IMPORT, message: format!("unresolved import `{}`", written.join("::")) })
}

/// The module a `use`'s own visibility is relative to: `pub` and `pub(crate)` are
/// the whole crate, `pub(super)` the parent module, and a private or `pub(self)`
/// import has no reach beyond the module it is written in.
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

/// The module a `use` leaf's leading path names, with each step checked for
/// visibility. A step that names nothing is the import error, quoted at the
/// longest prefix that failed — what rustc says for `use crate::nope::f;`.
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
                // A `use`'s first segment that names no module here is a crate's
                // name — `use std::fmt;` — and this build reads no crate's
                // metadata. Refused by name rather than reported unresolved, which
                // would claim rustc refuses a program it accepts.
                return Err(PathError {
                    code: Code::UNSUPPORTED,
                    message: format!(
                        "an import from crate `{}` is not implemented in this build: it resolves its own crate and reads no crate's metadata",
                        written[0]
                    ),
                });
            }
            None => {
                return Err(PathError {
                    code: Code::UNRESOLVED_IMPORT,
                    message: format!("unresolved import `{}`", written.join("::")),
                })
            }
        }
    }
    Ok(module)
}

/// Whether a `use` leaf names an enum variant — `use E::V`, `use self::E::V`,
/// `use crate::a::E::V` — which rustc imports into the importing module and this
/// build refuses by name. A variant is not a module and not an item of one, so the
/// shape is read from the qualified type and the enum's declared variants, not from
/// the module walk that fails on it.
fn enum_variant_import(
    res: &Resolution,
    store: &Store,
    from: ModuleId,
    segments: &[String],
    leading: bool,
) -> bool {
    let Some((last, path)) = segments.split_last() else { return false };
    let Some((type_name, modules)) = path.split_last() else { return false };
    let Ok(module) = leaf_modules(res, store, from, modules, leading) else { return false };
    let Some(def) = res.lookup_type(store, module, type_name) else { return false };
    res.enum_variants
        .iter()
        .find(|(def_id, _)| *def_id == def)
        .is_some_and(|(_, variants)| variants.iter().any(|variant| variant == last))
}

/// Bind one resolved `use` leaf into the importing module.
#[allow(clippy::too_many_arguments)]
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
}

/// Every item of one name that a `use` reaching `module` binds: the type and the
/// value of that name, which `struct x` beside `fn x` makes two declarations.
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

/// The binding row for one holder of a name, so its visibility is the one checked.
fn binding_of<'a>(res: &'a Resolution, store: &Store, module: ModuleId, name: &str, def: DefId) -> Option<&'a Name> {
    [Namespace::Type, Namespace::Value]
        .into_iter()
        .filter_map(|ns| res.binding(store, module, name, ns))
        .find(|entry| entry.def == def)
}

/// Whether a `use` with visibility `vis`, written in `from`, reaches wider than
/// something declared with `item_vis` in `at` — the re-export rule.
///
/// Reaches are compared as modules, not as a ladder of keywords: `pub(super)` on an
/// item of a module whose parent is the crate root reaches the whole crate, so a
/// `pub(crate) use` of it widens nothing, while a ladder that ranks the keywords
/// would refuse it.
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

/// The module a visibility reaches *from* the module it is written in: `None` for
/// `pub`, the crate root for `pub(crate)`, the parent for `pub(super)`, and the
/// writing module itself for anything private.
fn reach(res: &Resolution, vis: &Vis, from: ModuleId) -> Option<ModuleId> {
    match vis {
        Vis::Public => None,
        Vis::Crate | Vis::In(_) => Some(CRATE_ROOT),
        Vis::Super => res.module(from).parent.or(Some(from)),
        Vis::Private | Vis::SelfOnly => Some(from),
    }
}

/// Whether an item or a type declared *in* this module already holds the name a
/// `use` would bind: a conflict, which rustc reports before it reports a widening.
fn name_held_here(res: &Resolution, store: &Store, module: ModuleId, name: &str) -> bool {
    res.child(store, module, name).is_some()
        || [Namespace::Type, Namespace::Value].into_iter().any(|ns| {
            res.binding(store, module, name, ns).is_some_and(|entry| !entry.imported)
        })
}

/// The diagnostic a widening re-export gets: rustc's `E0364` for an item and
/// `E0365` for a module.
fn widening_error(store: &Store, def: DefId, name: &str) -> PathError {
    let code = if kind_of(store, def) == def_kind::MOD { Code::RE_EXPORT_MODULE } else { Code::RE_EXPORT_ITEM };
    PathError {
        code,
        message: format!("`{name}` is only public within the crate, and cannot be re-exported outside"),
    }
}

/// Bind one item's name in every namespace it lives in, for a `use` that names it.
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
            // every one of them, as rustc does.
            let mut namespaces: Vec<Namespace> = Vec::new();
            match kind_of(store, def) {
                def_kind::STRUCT | def_kind::ENUM => namespaces.push(Namespace::Type),
                def_kind::FN | def_kind::METHOD => namespaces.push(Namespace::Value),
                _ => {}
            }
            if res.unit_structs.contains(&def) {
                namespaces.push(Namespace::Value);
            }
            if namespaces.is_empty() {
                refusal(diags, span, "an import of a constant, a static or another item this build does not name");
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
                let entry = Name { name: name_id, def, vis: vis.clone(), imported: true };
                if ns == Namespace::Type {
                    res.modules.modules[module as usize].types.push(entry);
                } else {
                    res.modules.modules[module as usize].values.push(entry);
                }
            }
        }
    }
}

/// Whether a colliding module name is rustc's `E0252` (two imports) or `E0255`
/// (an import over a module declared here).
fn collides_existing_child(child: &Child) -> Code {
    if child.imported { Code::DUPLICATE_IMPORT } else { Code::IMPORT_CONFLICT }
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

/// Refuse a visibility this build cannot express, and one that points outside the
/// crate: `pub(super)` in the crate root has no parent, which rustc reports as
/// "too many leading `super` keywords".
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

/// Key one value name, refusing a second definition of it in the same module
/// (E0428).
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
    // Only a value of the same name collides: a module lives in the type
    // namespace, so `mod x {} fn x() {}` is legal Rust.
    let taken = res.binding(store, module, name, Namespace::Value).is_some();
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
        });
    }
}

/// Key one type name. A struct's name is a type and a unit struct's name is also
/// a value, so the two namespaces are separate; a name that is both a type and a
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
    let taken = res.binding(store, module, name, Namespace::Type).is_some()
        || res.child(store, module, name).is_some();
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
        });
    }
}

/// One `TySrc` as this compiler's type, or a coded refusal naming it. A `Named`
/// that no item declares is rustc's E0425.
fn ty_of(
    res: &Resolution,
    store: &Store,
    module: ModuleId,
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
        TySrc::Named(name) => match res.lookup_type(store, module, name) {
            Some(def) => Some(Ty::Adt(def)),
            None => {
                diags.error(Code::TYPE_NOT_FOUND, span, format!("cannot find type `{name}` in this scope: {what}"));
                None
            }
        },
        TySrc::Path(segments) => match res.item_path(store, module, segments, false, Namespace::Type, span) {
            Ok(def) => Some(Ty::Adt(def)),
            Err(error) => {
                diags.error(error.code, span, format!("{}: {what}", error.message));
                None
            }
        },
        TySrc::Ref { mutable, of } => {
            // `&Self` is the impl block's type behind a reference, and a named
            // path resolves exactly as the bare type does.
            let inner = match of.as_ref() {
                TySrc::Named(name) if name == "Self" && self_ty.is_some() => Ty::Adt(self_ty?),
                other => {
                    let resolved = ty_of(res, store, module, other, what, diags, span, self_ty)?;
                    resolved
                }
            };
            match inner {
                Ty::Adt(def) => Some(Ty::Ref { def, mutable: *mutable }),
                other => {
                    refusal(
                        diags,
                        span,
                        &format!("a reference to `{}` (only a `&T`/`&mut T` to a struct or an enum is a type here)", other.name()),
                    );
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

/// One struct or enum, with its fields resolved.
fn resolve_adt(
    store: &Store,
    res: &Resolution,
    module: ModuleId,
    pending: &PendingAdt<'_>,
    diags: &mut Diags,
) -> Option<AdtDef> {
    match pending {
        PendingAdt::Fn(_) => None,
        PendingAdt::Struct(s) => {
            let fields = resolve_fields(store, res, module, &s.fields, &format!("a field of `{}`", s.name), diags)?;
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
                let mut fields = match resolve_fields(
                    store,
                    res,
                    module,
                    &variant.fields,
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
    module: ModuleId,
    fields: &[busty_syntax::FieldTree],
    what: &str,
    diags: &mut Diags,
) -> Option<Vec<FieldDef>> {
    let mut resolved: Vec<FieldDef> = Vec::with_capacity(fields.len());
    for field in fields {
        let ty = ty_of(res, store, module, &field.ty, &format!("{what} `{}`", field.describe()), diags, field.span, None)?;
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
        let vis = match &field.visibility {
            Vis::Public => FieldVis::Public,
            Vis::Crate => FieldVis::Crate,
            Vis::Super => {
                if res.module(module).parent.is_none() {
                    diags.error(Code::RESOLVE_FAILED, field.span, "too many leading `super` keywords");
                    return None;
                }
                FieldVis::Super
            }
            Vis::Private | Vis::SelfOnly => FieldVis::Private,
            Vis::In(path) => {
                refusal(diags, field.span, &format!("`pub(in {path})` on a field (this build has `pub`)"));
                return None;
            }
        };
        resolved.push(FieldDef { name: field.name.clone(), ty, span: field.span, vis });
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

#[allow(clippy::too_many_arguments)]
fn signature_of(
    res: &Resolution,
    store: &Store,
    module: ModuleId,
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
            module,
            &param.ty,
            &format!("the type of parameter `{}` of `{}`", param.name, f.name),
            diags,
            param.span,
            self_ty,
        )?;
        params.push(ty);
    }
    let ret = ty_of(res, store, module, &f.ret, &format!("the return type of `{}`", f.name), diags, f.name_span, self_ty)?;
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
fn register_impl(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    impl_def: DefId,
    tree: &ImplTree,
    span: Span,
    diags: &mut Diags,
) {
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
        TySrc::Named(name) => match res.lookup_type(store, module, name) {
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
        TySrc::Path(segments) => match res.item_path(store, module, segments, false, Namespace::Type, tree.self_ty_span) {
            Ok(def) => def,
            Err(error) => {
                diags.error(error.code, tree.self_ty_span, error.message);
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
        res.places.push((def, module));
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
        let Some(sig) = signature_of(res, store, module, f, receiver_ty, span, diags, Some(self_def)) else { continue };
        res.sigs.push((def, sig.clone()));
        res.methods.push(Method {
            self_def,
            name: f.name.clone(),
            def,
            receiver: f.receiver.map(|receiver| receiver.kind),
            sig,
            vis: f.visibility.clone(),
            at: module,
        });
    }
}

/// Pass 2, per item: resolve one body's paths against the complete registration.
///
/// The bodies' paths are resolved by the type checker through this module's
/// [`Resolution::item_path`], because a path's meaning depends on the module the
/// body was written in and the checker is the pass that walks the body.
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
