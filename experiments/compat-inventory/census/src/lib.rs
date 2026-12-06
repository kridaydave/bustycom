//! Count the Rust language surface a file uses, from its syntax tree.
//!
//! One JSON object per input file on stdout (`--out FILE` writes instead), so the
//! driver can aggregate per crate and never hold a tree in memory at once. Every
//! count is a node of the `syn` tree that was actually parsed: nothing here greps
//! source text, and a file that fails to parse is reported as `ok: false` with the
//! error, never silently skipped.
//!
//! Two things are deliberately *not* counted, because they are not syntax: items
//! that only exist inside a macro invocation's token stream (counted instead as
//! `macro_tokens`, so the unparsed volume is visible), and code produced by macro
//! expansion. Both are properties of the front end that will have to expand them,
//! not of the source this census reads.

use std::collections::BTreeMap;

use syn::punctuated::Punctuated;
use syn::visit::{self, Visit};
use syn::{
    Attribute, Expr, GenericParam, ImplItem, Item, Meta, Path, Signature, Token, TraitItem, Type,
    WherePredicate,
};

/// Attributes the language itself interprets. Anything else is either an
/// attribute macro to invoke or a helper attribute to hand to one untouched; both
/// are `attrs_nonbuiltin` here.
const BUILTIN: &[&str] = &[
    "derive", "cfg", "cfg_attr", "doc", "allow", "warn", "deny", "forbid", "expect", "inline",
    "cold", "must_use", "deprecated", "non_exhaustive", "repr", "no_mangle", "export_name", "link",
    "link_name", "link_section", "link_args", "link_ordinal", "used", "global_allocator",
    "panic_handler", "alloc_error_handler", "no_std", "no_main", "crate_type", "crate_name",
    "feature", "macro_use", "macro_export", "proc_macro", "proc_macro_derive",
    "proc_macro_attribute", "test", "bench", "ignore", "should_panic", "track_caller",
    "target_feature", "instruction_set", "naked", "windows_subsystem", "path",
    "automatically_derived", "coverage", "diagnostic", "do_not_recommend", "fundamental",
    "marker", "may_dangle", "needs_allocator", "needs_panic_runtime", "no_builtins",
    "profiler_runtime", "sanitize", "start", "thread_local", "unsafe", "unwind", "rustfmt",
    "clippy", "rustdoc", "prelude_import", "macro_escape", "plugin", "plugin_registrar",
];

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o
}

fn map_json(m: &BTreeMap<String, u64>) -> String {
    let parts: Vec<String> = m
        .iter()
        .map(|(k, v)| format!("\"{}\":{}", esc(k), v))
        .collect();
    format!("{{{}}}", parts.join(","))
}

fn path_name(p: &Path) -> String {
    p.segments
        .iter()
        .map(|s| s.ident.to_string())
        .collect::<Vec<_>>()
        .join("::")
}

#[derive(Default)]
pub struct C {
    pub items: u64,
    pub item_fn: u64,
    pub item_impl_inherent: u64,
    pub item_impl_trait: u64,
    pub item_trait: u64,
    pub item_trait_alias: u64,
    pub item_struct: u64,
    pub item_enum: u64,
    pub item_union: u64,
    pub item_type: u64,
    pub item_const: u64,
    pub item_static: u64,
    pub item_mod: u64,
    pub item_foreign_mod: u64,
    pub item_macro_rules: u64,
    pub item_macro_call: u64,
    pub item_extern_crate: u64,
    pub item_use: u64,
    pub item_use_glob: u64,

    pub generic_params: u64,
    pub gp_type: u64,
    pub gp_lifetime: u64,
    pub gp_const: u64,
    pub gp_type_default: u64,
    pub where_clauses: u64,
    pub wp_total: u64,
    pub wp_type: u64,
    pub wp_lifetime: u64,
    pub wp_eq: u64,

    pub lifetime_uses: u64,
    pub lifetime_static: u64,
    pub hrtb: u64,
    pub bounds: u64,
    pub bounds_relaxed: u64,

    pub dyn_types: u64,
    pub impl_trait: u64,
    pub impl_trait_ret: u64,
    pub tait: u64,
    pub bare_fn_types: u64,
    pub raw_ptr_types: u64,
    pub ref_types: u64,
    pub assoc_bindings: u64,

    pub trait_item_type: u64,
    pub gat: u64,
    pub impl_item_type: u64,
    pub trait_item_const: u64,
    pub impl_item_const: u64,
    pub trait_item_fn: u64,
    pub trait_item_fn_default: u64,
    pub async_trait_fns: u64,
    pub specialization_items: u64,

    pub closures: u64,
    pub closures_move: u64,
    pub async_blocks: u64,
    pub awaits: u64,
    pub try_exprs: u64,
    pub unsafe_blocks: u64,
    pub let_else: u64,
    pub let_chains: u64,

    pub fn_sigs: u64,
    pub const_fns: u64,
    pub async_fns: u64,
    pub unsafe_fns: u64,
    pub abi_fns: u64,
    pub variadic_fns: u64,
    pub unsafe_impls: u64,
    pub unsafe_traits: u64,
    pub unsafe_foreign_mods: u64,
    pub foreign_fns: u64,

    pub attrs: u64,
    pub attrs_doc: u64,
    pub attrs_lint: u64,
    pub attrs_cfg: u64,
    pub attrs_cfg_attr: u64,
    pub attrs_derive_entries: u64,
    pub attrs_nonbuiltin: u64,
    pub attrs_repr_c: u64,
    pub attrs_repr_transparent: u64,
    pub attrs_repr_packed: u64,
    pub attrs_inline: u64,
    pub attrs_test: u64,
    pub attrs_unsafe_wrapper: u64,
    pub proc_macro_fns: u64,
    pub proc_macro_attrs: u64,
    pub proc_macro_derives: u64,

    pub no_std_files: u64,
    pub nightly_feature_attrs: u64,
    pub macro_tokens: u64,
    pub struct_fields: u64,
    pub enum_variants: u64,

    pub derives: BTreeMap<String, u64>,
    pub bounds_by_name: BTreeMap<String, u64>,
    pub attr_names: BTreeMap<String, u64>,
    pub cfg_names: BTreeMap<String, u64>,
    pub repr_names: BTreeMap<String, u64>,
    pub macro_names: BTreeMap<String, u64>,
    pub abi_names: BTreeMap<String, u64>,
    pub proc_macro_derive_names: BTreeMap<String, u64>,
    pub proc_macro_attr_names: BTreeMap<String, u64>,
    pub proc_macro_fn_names: BTreeMap<String, u64>,
    pub nightly_features: BTreeMap<String, u64>,
}

impl C {
    fn bump(m: &mut BTreeMap<String, u64>, k: String) {
        *m.entry(k).or_insert(0) += 1;
    }

    fn cfg_meta(&mut self, m: &Meta) {
        match m {
            Meta::Path(p) => Self::bump(&mut self.cfg_names, path_name(p)),
            Meta::NameValue(nv) => Self::bump(&mut self.cfg_names, path_name(&nv.path)),
            Meta::List(l) => {
                let name = path_name(&l.path);
                let combinator = matches!(name.as_str(), "all" | "any" | "not");
                if !combinator {
                    Self::bump(&mut self.cfg_names, name);
                }
                if let Ok(nested) =
                    l.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
                {
                    for n in &nested {
                        self.cfg_meta(n);
                    }
                }
            }
        }
    }

    fn derive_names(&mut self, list: &syn::MetaList) {
        if let Ok(paths) = list.parse_args_with(Punctuated::<Path, Token![,]>::parse_terminated) {
            for p in &paths {
                let name = p
                    .segments
                    .last()
                    .map(|s| s.ident.to_string())
                    .unwrap_or_default();
                Self::bump(&mut self.derives, name);
                self.attrs_derive_entries += 1;
            }
        }
    }

    pub fn json(&self, path: &str, lines: u64, ok: bool, error: &Option<String>) -> String {
        let nums = format!(
            concat!(
                "\"items\":{},\"item_fn\":{},\"item_impl_inherent\":{},\"item_impl_trait\":{},",
                "\"item_trait\":{},\"item_trait_alias\":{},\"item_struct\":{},\"item_enum\":{},",
                "\"item_union\":{},\"item_type\":{},\"item_const\":{},\"item_static\":{},",
                "\"item_mod\":{},\"item_foreign_mod\":{},\"item_macro_rules\":{},",
                "\"item_macro_call\":{},\"item_extern_crate\":{},\"item_use\":{},",
                "\"item_use_glob\":{},\"generic_params\":{},\"gp_type\":{},\"gp_lifetime\":{},",
                "\"gp_const\":{},\"gp_type_default\":{},\"where_clauses\":{},\"wp_total\":{},",
                "\"wp_type\":{},\"wp_lifetime\":{},\"wp_eq\":{},\"lifetime_uses\":{},",
                "\"lifetime_static\":{},\"hrtb\":{},\"bounds\":{},\"bounds_relaxed\":{},",
                "\"dyn_types\":{},\"impl_trait\":{},\"impl_trait_ret\":{},\"tait\":{},",
                "\"bare_fn_types\":{},\"raw_ptr_types\":{},\"ref_types\":{},",
                "\"assoc_bindings\":{},\"trait_item_type\":{},\"gat\":{},\"impl_item_type\":{},",
                "\"trait_item_const\":{},\"impl_item_const\":{},\"trait_item_fn\":{},",
                "\"trait_item_fn_default\":{},\"async_trait_fns\":{},\"specialization_items\":{},",
                "\"closures\":{},\"closures_move\":{},\"async_blocks\":{},\"awaits\":{},",
                "\"try_exprs\":{},\"unsafe_blocks\":{},\"let_else\":{},\"let_chains\":{},",
                "\"fn_sigs\":{},\"const_fns\":{},\"async_fns\":{},\"unsafe_fns\":{},",
                "\"abi_fns\":{},\"variadic_fns\":{},\"unsafe_impls\":{},\"unsafe_traits\":{},",
                "\"unsafe_foreign_mods\":{},\"foreign_fns\":{},\"attrs\":{},\"attrs_doc\":{},",
                "\"attrs_lint\":{},\"attrs_cfg\":{},\"attrs_cfg_attr\":{},",
                "\"attrs_derive_entries\":{},\"attrs_nonbuiltin\":{},\"attrs_repr_c\":{},",
                "\"attrs_repr_transparent\":{},\"attrs_repr_packed\":{},\"attrs_inline\":{},",
                "\"attrs_test\":{},\"attrs_unsafe_wrapper\":{},\"proc_macro_fns\":{},",
                "\"proc_macro_attrs\":{},\"proc_macro_derives\":{},\"no_std_files\":{},",
                "\"nightly_feature_attrs\":{},\"macro_tokens\":{},\"struct_fields\":{},",
                "\"enum_variants\":{}"
            ),
            self.items,
            self.item_fn,
            self.item_impl_inherent,
            self.item_impl_trait,
            self.item_trait,
            self.item_trait_alias,
            self.item_struct,
            self.item_enum,
            self.item_union,
            self.item_type,
            self.item_const,
            self.item_static,
            self.item_mod,
            self.item_foreign_mod,
            self.item_macro_rules,
            self.item_macro_call,
            self.item_extern_crate,
            self.item_use,
            self.item_use_glob,
            self.generic_params,
            self.gp_type,
            self.gp_lifetime,
            self.gp_const,
            self.gp_type_default,
            self.where_clauses,
            self.wp_total,
            self.wp_type,
            self.wp_lifetime,
            self.wp_eq,
            self.lifetime_uses,
            self.lifetime_static,
            self.hrtb,
            self.bounds,
            self.bounds_relaxed,
            self.dyn_types,
            self.impl_trait,
            self.impl_trait_ret,
            self.tait,
            self.bare_fn_types,
            self.raw_ptr_types,
            self.ref_types,
            self.assoc_bindings,
            self.trait_item_type,
            self.gat,
            self.impl_item_type,
            self.trait_item_const,
            self.impl_item_const,
            self.trait_item_fn,
            self.trait_item_fn_default,
            self.async_trait_fns,
            self.specialization_items,
            self.closures,
            self.closures_move,
            self.async_blocks,
            self.awaits,
            self.try_exprs,
            self.unsafe_blocks,
            self.let_else,
            self.let_chains,
            self.fn_sigs,
            self.const_fns,
            self.async_fns,
            self.unsafe_fns,
            self.abi_fns,
            self.variadic_fns,
            self.unsafe_impls,
            self.unsafe_traits,
            self.unsafe_foreign_mods,
            self.foreign_fns,
            self.attrs,
            self.attrs_doc,
            self.attrs_lint,
            self.attrs_cfg,
            self.attrs_cfg_attr,
            self.attrs_derive_entries,
            self.attrs_nonbuiltin,
            self.attrs_repr_c,
            self.attrs_repr_transparent,
            self.attrs_repr_packed,
            self.attrs_inline,
            self.attrs_test,
            self.attrs_unsafe_wrapper,
            self.proc_macro_fns,
            self.proc_macro_attrs,
            self.proc_macro_derives,
            self.no_std_files,
            self.nightly_feature_attrs,
            self.macro_tokens,
            self.struct_fields,
            self.enum_variants,
        );
        let maps = format!(
            concat!(
                "\"derives\":{},\"bounds_by_name\":{},\"attr_names\":{},",
                "\"cfg_names\":{},\"repr_names\":{},\"macro_names\":{},",
                "\"abi_names\":{},\"proc_macro_derive_names\":{},\"nightly_features\":{},",
                "\"proc_macro_attr_names\":{},\"proc_macro_fn_names\":{}"
            ),
            map_json(&self.derives),
            map_json(&self.bounds_by_name),
            map_json(&self.attr_names),
            map_json(&self.cfg_names),
            map_json(&self.repr_names),
            map_json(&self.macro_names),
            map_json(&self.abi_names),
            map_json(&self.proc_macro_derive_names),
            map_json(&self.nightly_features),
            map_json(&self.proc_macro_attr_names),
            map_json(&self.proc_macro_fn_names),
        );
        let err = match error {
            Some(e) => format!("\"{}\"", esc(e)),
            None => "null".to_string(),
        };
        format!(
            "{{\"path\":\"{}\",\"lines\":{},\"ok\":{},\"error\":{},\"nums\":{{{}}},\"maps\":{{{}}}}}",
            esc(path),
            lines,
            ok,
            err,
            nums,
            maps
        )
    }
}

impl<'a> Visit<'a> for C {
    fn visit_item(&mut self, i: &'a Item) {
        self.items += 1;
        match i {
            Item::Const(_) => self.item_const += 1,
            Item::Enum(_) => self.item_enum += 1,
            Item::ExternCrate(_) => self.item_extern_crate += 1,
            Item::Fn(f) => {
                self.item_fn += 1;
                for attr in &f.attrs {
                    if attr.path().is_ident("proc_macro_attribute") {
                        Self::bump(&mut self.proc_macro_attr_names, f.sig.ident.to_string());
                    } else if attr.path().is_ident("proc_macro") {
                        Self::bump(&mut self.proc_macro_fn_names, f.sig.ident.to_string());
                    }
                }
            }
            Item::ForeignMod(f) => {
                self.item_foreign_mod += 1;
                if f.unsafety.is_some() {
                    self.unsafe_foreign_mods += 1;
                }
                Self::bump(&mut self.abi_names, f.abi.name.as_ref().map(|n| n.value()).unwrap_or_default());
            }
            Item::Impl(im) => {
                if im.trait_.is_some() {
                    self.item_impl_trait += 1;
                } else {
                    self.item_impl_inherent += 1;
                }
                if im.unsafety.is_some() {
                    self.unsafe_impls += 1;
                }
            }
            Item::Macro(m) => {
                if m.mac.path.is_ident("macro_rules") {
                    self.item_macro_rules += 1;
                } else {
                    self.item_macro_call += 1;
                }
            }
            Item::Mod(_) => self.item_mod += 1,
            Item::Static(_) => self.item_static += 1,
            Item::Struct(_) => self.item_struct += 1,
            Item::Trait(t) => {
                self.item_trait += 1;
                if t.unsafety.is_some() {
                    self.unsafe_traits += 1;
                }
            }
            Item::TraitAlias(_) => self.item_trait_alias += 1,
            Item::Type(t) => {
                self.item_type += 1;
                if matches!(*t.ty, Type::ImplTrait(_)) {
                    self.tait += 1;
                }
            }
            Item::Union(_) => self.item_union += 1,
            Item::Use(u) => {
                self.item_use += 1;
                fn glob(tree: &syn::UseTree) -> bool {
                    match tree {
                        syn::UseTree::Glob(_) => true,
                        syn::UseTree::Path(p) => glob(&p.tree),
                        syn::UseTree::Group(g) => g.items.iter().any(glob),
                        _ => false,
                    }
                }
                if glob(&u.tree) {
                    self.item_use_glob += 1;
                }
            }
            _ => {}
        }
        visit::visit_item(self, i);
    }

    fn visit_trait_item(&mut self, i: &'a TraitItem) {
        match i {
            TraitItem::Const(_) => self.trait_item_const += 1,
            TraitItem::Fn(f) => {
                self.trait_item_fn += 1;
                if f.default.is_some() {
                    self.trait_item_fn_default += 1;
                }
                if f.sig.asyncness.is_some() {
                    self.async_trait_fns += 1;
                }
            }
            TraitItem::Type(t) => {
                self.trait_item_type += 1;
                if !t.generics.params.is_empty() || t.generics.where_clause.is_some() {
                    self.gat += 1;
                }
            }
            _ => {}
        }
        visit::visit_trait_item(self, i);
    }

    fn visit_impl_item(&mut self, i: &'a ImplItem) {
        match i {
            ImplItem::Const(_) => self.impl_item_const += 1,
            ImplItem::Fn(f) => {
                if f.defaultness.is_some() {
                    self.specialization_items += 1;
                }
            }
            ImplItem::Type(_) => self.impl_item_type += 1,
            _ => {}
        }
        visit::visit_impl_item(self, i);
    }

    fn visit_foreign_item(&mut self, i: &'a syn::ForeignItem) {
        if let syn::ForeignItem::Fn(_) = i {
            self.foreign_fns += 1;
        }
        visit::visit_foreign_item(self, i);
    }

    fn visit_generics(&mut self, g: &'a syn::Generics) {
        for p in &g.params {
            self.generic_params += 1;
            match p {
                GenericParam::Type(t) => {
                    self.gp_type += 1;
                    if t.default.is_some() {
                        self.gp_type_default += 1;
                    }
                }
                GenericParam::Lifetime(_) => self.gp_lifetime += 1,
                GenericParam::Const(_) => self.gp_const += 1,
            }
        }
        if let Some(w) = &g.where_clause {
            self.where_clauses += 1;
            for p in &w.predicates {
                self.wp_total += 1;
                match p {
                    WherePredicate::Type(_) => self.wp_type += 1,
                    WherePredicate::Lifetime(_) => self.wp_lifetime += 1,
                    _ => self.wp_eq += 1,
                }
            }
        }
        visit::visit_generics(self, g);
    }

    fn visit_trait_bound(&mut self, b: &'a syn::TraitBound) {
        self.bounds += 1;
        if matches!(b.modifier, syn::TraitBoundModifier::Maybe(_)) {
            self.bounds_relaxed += 1;
        }
        if let Some(seg) = b.path.segments.last() {
            Self::bump(&mut self.bounds_by_name, seg.ident.to_string());
        }
        visit::visit_trait_bound(self, b);
    }

    fn visit_bound_lifetimes(&mut self, b: &'a syn::BoundLifetimes) {
        self.hrtb += 1;
        visit::visit_bound_lifetimes(self, b);
    }

    fn visit_lifetime(&mut self, l: &'a syn::Lifetime) {
        self.lifetime_uses += 1;
        if l.ident == "static" {
            self.lifetime_static += 1;
        }
        visit::visit_lifetime(self, l);
    }

    fn visit_type(&mut self, t: &'a Type) {
        match t {
            Type::TraitObject(_) => self.dyn_types += 1,
            Type::ImplTrait(_) => self.impl_trait += 1,
            Type::BareFn(_) => self.bare_fn_types += 1,
            Type::Ptr(_) => self.raw_ptr_types += 1,
            Type::Reference(_) => self.ref_types += 1,
            _ => {}
        }
        visit::visit_type(self, t);
    }

    fn visit_type_bare_fn(&mut self, t: &'a syn::TypeBareFn) {
        if let Some(abi) = &t.abi {
            Self::bump(
                &mut self.abi_names,
                abi.name.as_ref().map(|n| n.value()).unwrap_or_default(),
            );
        }
        visit::visit_type_bare_fn(self, t);
    }

    fn visit_path(&mut self, p: &'a Path) {
        for seg in &p.segments {
            if let syn::PathArguments::AngleBracketed(a) = &seg.arguments {
                for arg in &a.args {
                    if matches!(arg, syn::GenericArgument::AssocType(_)) {
                        self.assoc_bindings += 1;
                    }
                }
            }
        }
        visit::visit_path(self, p);
    }

    fn visit_signature(&mut self, s: &'a Signature) {
        self.fn_sigs += 1;
        if s.constness.is_some() {
            self.const_fns += 1;
        }
        if s.asyncness.is_some() {
            self.async_fns += 1;
        }
        if s.unsafety.is_some() {
            self.unsafe_fns += 1;
        }
        if let Some(abi) = &s.abi {
            self.abi_fns += 1;
            Self::bump(
                &mut self.abi_names,
                abi.name.as_ref().map(|n| n.value()).unwrap_or_default(),
            );
        }
        if s.variadic.is_some() {
            self.variadic_fns += 1;
        }
        if let syn::ReturnType::Type(_, ty) = &s.output {
            if matches!(**ty, Type::ImplTrait(_)) {
                self.impl_trait_ret += 1;
            }
        }
        visit::visit_signature(self, s);
    }

    fn visit_expr(&mut self, e: &'a Expr) {
        match e {
            Expr::Closure(c) => {
                self.closures += 1;
                if c.capture.is_some() {
                    self.closures_move += 1;
                }
            }
            Expr::Async(_) => self.async_blocks += 1,
            Expr::Await(_) => self.awaits += 1,
            Expr::Try(_) => self.try_exprs += 1,
            Expr::Unsafe(_) => self.unsafe_blocks += 1,
            Expr::Binary(b) => {
                if matches!(&*b.left, Expr::Let(_)) {
                    self.let_chains += 1;
                }
            }
            _ => {}
        }
        visit::visit_expr(self, e);
    }

    fn visit_local(&mut self, l: &'a syn::Local) {
        if let Some(init) = &l.init {
            if init.diverge.is_some() {
                self.let_else += 1;
            }
        }
        visit::visit_local(self, l);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        let name = m
            .path
            .segments
            .last()
            .map(|s| s.ident.to_string())
            .unwrap_or_default();
        Self::bump(&mut self.macro_names, name);
        self.macro_tokens += m.tokens.clone().into_iter().count() as u64;
        visit::visit_macro(self, m);
    }

    fn visit_field(&mut self, f: &'a syn::Field) {
        self.struct_fields += 1;
        visit::visit_field(self, f);
    }

    fn visit_variant(&mut self, v: &'a syn::Variant) {
        self.enum_variants += 1;
        visit::visit_variant(self, v);
    }

    fn visit_attribute(&mut self, a: &'a Attribute) {
        self.attrs += 1;
        let full = path_name(a.path());
        let last = a
            .path()
            .segments
            .last()
            .map(|s| s.ident.to_string())
            .unwrap_or_default();
        match last.as_str() {
            "derive" => {
                if let Meta::List(l) = &a.meta {
                    self.derive_names(l);
                }
            }
            "cfg" => {
                self.attrs_cfg += 1;
                if let Ok(meta) = a.parse_args::<Meta>() {
                    self.cfg_meta(&meta);
                }
            }
            "cfg_attr" => {
                self.attrs_cfg_attr += 1;
                if let Meta::List(l) = &a.meta {
                    if let Ok(nested) =
                        l.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
                    {
                        let mut it = nested.iter();
                        if let Some(cond) = it.next() {
                            self.cfg_meta(cond);
                        }
                        for outer in it {
                            if let Meta::List(inner) = outer {
                                if path_name(&inner.path) == "derive" {
                                    self.derive_names(inner);
                                }
                            }
                        }
                    }
                }
            }
            "repr" => {
                if let Meta::List(l) = &a.meta {
                    if let Ok(hints) =
                        l.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
                    {
                        for h in &hints {
                            let name = match h {
                                Meta::Path(p) => path_name(p),
                                Meta::List(ml) => path_name(&ml.path),
                                Meta::NameValue(nv) => path_name(&nv.path),
                            };
                            match name.as_str() {
                                "C" => self.attrs_repr_c += 1,
                                "transparent" => self.attrs_repr_transparent += 1,
                                "packed" => self.attrs_repr_packed += 1,
                                _ => {}
                            }
                            Self::bump(&mut self.repr_names, name);
                        }
                    }
                }
            }
            "doc" => self.attrs_doc += 1,
            "allow" | "warn" | "deny" | "forbid" | "expect" => self.attrs_lint += 1,
            "inline" => self.attrs_inline += 1,
            "test" => self.attrs_test += 1,
            "no_std" => self.no_std_files += 1,
            "feature" => {
                self.nightly_feature_attrs += 1;
                if let Meta::List(l) = &a.meta {
                    if let Ok(paths) =
                        l.parse_args_with(Punctuated::<Path, Token![,]>::parse_terminated)
                    {
                        for p in &paths {
                            Self::bump(&mut self.nightly_features, path_name(p));
                        }
                    }
                }
            }
            "unsafe" => {
                self.attrs_unsafe_wrapper += 1;
                if let Meta::List(l) = &a.meta {
                    if let Ok(inner) =
                        l.parse_args_with(Punctuated::<Path, Token![,]>::parse_terminated)
                    {
                        for p in &inner {
                            Self::bump(&mut self.attr_names, format!("unsafe({})", path_name(p)));
                        }
                    }
                }
            }
            "proc_macro" => self.proc_macro_fns += 1,
            "proc_macro_attribute" => self.proc_macro_attrs += 1,
            "proc_macro_derive" => {
                self.proc_macro_derives += 1;
                if let Meta::List(l) = &a.meta {
                    // `#[proc_macro_derive(Name, attributes(a, b))]`: the name is
                    // the first token, and the rest is not a path list.
                    for tt in l.tokens.clone() {
                        if let proc_macro2::TokenTree::Ident(id) = tt {
                            Self::bump(&mut self.proc_macro_derive_names, id.to_string());
                            break;
                        }
                    }
                }
            }
            _ => {
                if !BUILTIN.contains(&last.as_str()) {
                    self.attrs_nonbuiltin += 1;
                    Self::bump(&mut self.attr_names, full);
                }
            }
        }
    }
}


/// Parse one file and count it. `Err` means the file did not parse, which the
/// caller must report rather than skip: a census that silently drops a file is a
/// partial claim.
pub fn parse(src: &str) -> syn::Result<C> {
    let file = syn::parse_file(src)?;
    let mut c = C::default();
    c.visit_file(&file);
    Ok(c)
}
