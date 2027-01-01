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

pub mod arena;
pub mod census;
pub mod fast;
pub mod macro_rules;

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
    pub tokens: Option<Box<TokenStream>>,
    pub data: ItemData,
    /// The attributes written on the item, whichever kind it is. The shaped items
    /// carry their own copy (a `FnTree`'s attributes are on the function); this one
    /// is what an item without a shape — a `static`, a `macro_rules!` — is judged
    /// by, so no attribute is dropped without a verdict.
    pub attrs: Attrs,
    /// Where an item came from when a macro produced it, in the words a refusal
    /// quotes: "`#[derive(Greeting)]` from crate `hello_derive`". `None` for
    /// items written in the file, so a refusal can say which it is refusing.
    pub origin: Option<Box<String>>,
    /// The scope the item is in: its module and its place among the items of its
    /// file. A `macro_rules!` definition is in scope for what follows it in the same
    /// module, so a call is answered from these two and never guessed from a span:
    /// items a macro writes all carry the invocation's span, which cannot order them.
    pub scope: Option<MacroScope>,
    /// The directory this item was *read from*, when that is not the directory of the
    /// file its span names. An `include!` splices another file's text into this one,
    /// and the spliced items keep the invocation's span and `FileId`, so the file they
    /// came from can be carried nowhere else: a relative `include_str!` in a
    /// fragment's body names a file beside the *fragment*, while a relative path in
    /// the including file names one beside the includer. Recording the fragment's
    /// directory against the file id instead moved the including file's own paths:
    /// `include!("sub/mods.rs")` then `static S: &str = include_str!("expr.rs")` in
    /// the crate root printed `sub/expr.rs` with no diagnostic. Shared, because one
    /// splice's items share one directory.
    pub dir: Option<std::sync::Arc<std::path::PathBuf>>,
}

/// Where an item sits: `modules` is the path of the `mod`s around it, and `seq` its
/// place among the file's items, in the order the walk reaches them. An item a
/// macro writes keeps the invocation's span, so the place cannot be read from one.
///
/// The path is shared rather than copied: every item in one module is stamped with
/// the same list, lowering copies the stamp into the body's table slot, and at
/// `tier:100k` a private `Vec<String>` per item was a megabyte of live heap held
/// from lowering to the end of the compile — at the peak, on a build whose peak
/// this campaign is measured by. `seq` still differs per item, so the scope itself
/// stays a value; only the path it points at is behind the count.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MacroScope {
    pub modules: std::sync::Arc<Vec<String>>,
    pub seq: u32,
}

impl MacroScope {
    /// Whether a definition written in `self` is visible to code in `caller`: in
    /// the same module or one outside it, and written before it. Scope is textual
    /// in rustc too, so a definition an expansion writes reaches the code after it
    /// in that module.
    fn visible_in(&self, caller: &MacroScope) -> bool {
        caller.modules.starts_with(&self.modules) && self.seq <= caller.seq
    }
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
    /// An `extern` block's declaration that is not a function (`static`,
    /// `type`): a C-ABI form this build does not implement.
    Foreign,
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
            ItemKind::Foreign => "an `extern` block's declaration that is not a function",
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
    Impl(Box<ImplTree>),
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
    /// A module-level `const` or `static`: its declared type and initialiser.
    Const(ConstTree),
    /// A `type Name<T> = RHS;` alias, nameable as a public path and expanded at
    /// each use.
    TypeAlias(TypeAliasTree),
    /// A `union` item. Its shape is a struct's — a name, named fields, generics,
    /// derives — and [`StructTree`] carries it, because every reader of a
    /// struct's fields (registration, derives, the meta image) reads a union's
    /// the same way. What differs is the layout and the rules on access, and
    /// those are the later phases' to decide from the item kind.
    Union(StructTree),
    /// `extern crate name;`, with the name it binds in this crate: `krate` is the
    /// crate named, `bind` the name a `use` reaches it through (the same, unless
    /// the item writes `extern crate name as alias;`). `krate` is `self` for the
    /// item that names the crate being compiled, which rustc accepts only with a
    /// rename. `vis` is the item's own, because the name it binds is an item of the
    /// declaring module: `mod m { extern crate std as s; }` is `E0603` outside it.
    ExternCrate { krate: String, bind: String, vis: Vis },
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
    In(Box<String>),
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

/// One attribute on an item, carried by name.
///
/// An attribute is a decision, not a count: `#[inline]` is accepted, `#[rustfmt::skip]`
/// is accepted and decides nothing, and `#[no_mangle]` is refused by name. Counting
/// them — the first shape this build had — refused a crate at its first `#[inline]`,
/// which is the class refusal that stopped every crate from crates.io.
///
/// `#[cfg]`, `#[cfg_attr]`, `#[derive]` and `doc` are not here. The first two are
/// decided where the file is parsed (a `#[cfg]` that does not hold means the item
/// does not exist, so the tree never holds one), a derive is split off by
/// [`derives_of`] because it names a macro, and a doc comment decides nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attr {
    /// The path as written, `::` between segments: `inline`, `rustfmt::skip`.
    pub path: String,
    /// The arguments as token text: `always` for `#[inline(always)]`, `C, align(8)`
    /// for `#[repr(C, align(8))]`, empty when the attribute has none.
    pub args: String,
}

impl Attr {
    /// How a diagnostic spells the attribute: `#[inline]`, `#[repr(C, align(8))]`.
    pub fn describe(&self) -> String {
        match self.args.is_empty() {
            true => format!("#[{}]", self.path),
            false => format!("#[{}({})]", self.path, self.args),
        }
    }

    /// The payload `#[diagnostic::on_unimplemented(...)]` carries, read from the
    /// token text the attribute was written with. `None` when that text is not the
    /// grammar the attribute has: a list of `key = "string"` items whose keys are
    /// `message`, `label` and `note`, `message` and `label` at most once each and
    /// `note` as often as it likes, and at least one of the three.
    ///
    /// The payload decides nothing about the program — it is the text a *failed
    /// bound* prints — so what matters here is the difference between a payload this
    /// build read and one it could not: a caller that accepted the second would be
    /// accepting a message it would later have to guess at. rustc's own reader is
    /// the grammar this one follows, and its `message = "…"` is decoded by the same
    /// string-literal rules every other literal in the crate gets.
    pub fn on_unimplemented(&self) -> Option<OnUnimplemented> {
        let fields = syn::parse::Parser::parse_str(
            syn::punctuated::Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated,
            &self.args,
        )
        .ok()?;
        let mut payload = OnUnimplemented::default();
        for field in &fields {
            let syn::Meta::NameValue(pair) = field else {
                return None;
            };
            let key = pair.path.get_ident()?.to_string();
            let syn::Expr::Lit(lit) = &pair.value else {
                return None;
            };
            let syn::Lit::Str(text) = &lit.lit else {
                return None;
            };
            let text = text.value();
            match key.as_str() {
                "message" if payload.message.is_none() => payload.message = Some(text),
                "label" if payload.label.is_none() => payload.label = Some(text),
                "note" => payload.notes.push(text),
                _ => return None,
            }
        }
        match payload.message.is_none() && payload.label.is_none() && payload.notes.is_empty() {
            true => None,
            false => Some(payload),
        }
    }
}

/// What `#[diagnostic::on_unimplemented(...)]` told a failed bound to say.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OnUnimplemented {
    /// The message `T: Trait` is not satisfied prints.
    pub message: Option<String>,
    /// The label under the span it cannot be satisfied at.
    pub label: Option<String>,
    /// The notes below that message, in the order they were written.
    pub notes: Vec<String>,
}

impl OnUnimplemented {
    /// Whether every `{…}` this payload interpolates is one the declaration can
    /// name: `Self`, or one of `params`.
    ///
    /// rustc's format-string grammar for these strings has no positional arguments
    /// and no format specifiers, `{{` and `}}` stand for one literal brace each, and
    /// a `{name}` has to be a parameter the declaration wrote. This answers `false`
    /// for a string outside that grammar, so the caller refuses it instead of
    /// carrying a message that would print an argument the trait does not have.
    pub fn placeholders_are_known(&self, params: &[String]) -> bool {
        self.strings().all(|text| text_is_known(text, params))
    }

    /// Every string the payload carries, in the order a reader meets it.
    pub fn strings(&self) -> impl Iterator<Item = &str> {
        self.message
            .iter()
            .chain(self.label.iter())
            .chain(self.notes.iter())
            .map(String::as_str)
    }

    /// The payload as the text a failed bound prints, with every `{name}` replaced
    /// by what `name_of` says that name stands for at one instantiation.
    ///
    /// `None` when a placeholder is one this instantiation cannot name — a subject
    /// still open, or an argument the instantiation never wrote — because a message
    /// with `{…}` left in it is a message printed wrongly, and the caller's own
    /// generic sentence is the honest fallback.
    pub fn applied(&self, name_of: impl Fn(&str) -> Option<String>) -> Option<OnUnimplemented> {
        Some(OnUnimplemented {
            message: match self.message.as_deref() {
                Some(text) => Some(fill_placeholders(text, &name_of)?),
                None => None,
            },
            label: match self.label.as_deref() {
                Some(text) => Some(fill_placeholders(text, &name_of)?),
                None => None,
            },
            notes: self
                .notes
                .iter()
                .map(|text| fill_placeholders(text, &name_of))
                .collect::<Option<Vec<String>>>()?,
        })
    }
}

/// One payload string with its placeholders filled, or `None` when a `{name}` is
/// one `name_of` cannot answer. The grammar is [`text_is_known`]'s: `{{` and `}}`
/// are one literal brace each, and a `{name}` is a whole placeholder with nothing
/// around it — a payload that reached here was validated against that grammar, and
/// a string outside it is refused rather than filled halfway.
fn fill_placeholders(text: &str, name_of: &impl Fn(&str) -> Option<String>) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(['{', '}']) {
        out.push_str(&rest[..at]);
        let bytes = &rest[at..];
        let mut chars = bytes.chars();
        match chars.next() {
            Some('{') if chars.as_str().starts_with('{') => {
                out.push('{');
                rest = &chars.as_str()[1..];
            }
            Some('}') if chars.as_str().starts_with('}') => {
                out.push('}');
                rest = &chars.as_str()[1..];
            }
            Some('{') => {
                let close = bytes.find('}')?;
                out.push_str(&name_of(&bytes[1..close])?);
                rest = &bytes[close + 1..];
            }
            _ => return None,
        }
    }
    out.push_str(rest);
    Some(out)
}

/// Whether one payload string interpolates only `Self` and `params`, and its braces
/// pair up the way the grammar says.
fn text_is_known(text: &str, params: &[String]) -> bool {
    let mut rest = text;
    while let Some(at) = rest.find(['{', '}']) {
        let bytes = &rest[at..];
        let mut chars = bytes.chars();
        match chars.next() {
            Some('{') if chars.as_str().starts_with('{') => rest = &chars.as_str()[1..],
            Some('}') if chars.as_str().starts_with('}') => rest = &chars.as_str()[1..],
            Some('{') => {
                let Some(close) = bytes.find('}') else {
                    return false;
                };
                let name = &bytes[1..close];
                let named = !name.is_empty()
                    && name.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
                    && !name.starts_with(|ch: char| ch.is_ascii_digit());
                if !named || !(name == "Self" || params.iter().any(|param| param == name)) {
                    return false;
                }
                rest = &bytes[close + 1..];
            }
            _ => return false,
        }
    }
    true
}

/// The attributes on one item, in source order.
#[derive(Clone, Debug, Default)]
pub struct Attrs(Option<Box<AttrsInner>>);

impl PartialEq for Attrs {
    fn eq(&self, other: &Self) -> bool {
        self.list == other.list
    }
}

impl Eq for Attrs {}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AttrsInner {
    pub list: Vec<Attr>,
}

struct SharedCell<T>(T);
// SAFETY: the cell is written once, before any reference leaves it, and only
// immutable references to the empty value are shared afterwards.
unsafe impl<T> Sync for SharedCell<T> {}

static EMPTY_ATTRS: SharedCell<std::sync::OnceLock<AttrsInner>> = SharedCell(std::sync::OnceLock::new());

impl std::ops::Deref for Attrs {
    type Target = AttrsInner;
    fn deref(&self) -> &AttrsInner {
        self.0.as_deref().unwrap_or_else(|| EMPTY_ATTRS.0.get_or_init(AttrsInner::default))
    }
}

impl std::ops::DerefMut for Attrs {
    fn deref_mut(&mut self) -> &mut AttrsInner {
        self.0.get_or_insert_with(|| Box::new(AttrsInner::default()))
    }
}

impl Attrs {
    pub fn new(list: Vec<Attr>) -> Attrs {
        if list.is_empty() { Attrs(None) } else { Attrs(Some(Box::new(AttrsInner { list }))) }
    }

    pub fn into_list(self) -> Vec<Attr> {
        self.0.map(|inner| inner.list).unwrap_or_default()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    /// The first attribute written with this path, whole.
    pub fn get(&self, path: &str) -> Option<&Attr> {
        self.list.iter().find(|attr| attr.path == path)
    }

    pub fn has(&self, path: &str) -> bool {
        self.get(path).is_some()
    }
}

/// A `cfg` predicate: `unix`, `feature = "std"`, `all(a, b)`, `any(a, b)`, `not(a)`.
///
/// Carried as the tree `cfg`'s own grammar defines rather than as text, because the
/// answer has to be *evaluated* against what the crate is built with: a `#[cfg]` on
/// an item decides whether the item exists, and ignoring one compiles a different
/// crate — `itoa`'s `#[cfg(feature = "no-panic")] use no_panic::no_panic;` would
/// import a crate that is not there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cfg {
    /// `#[cfg(unix)]`, or `#[cfg(bool)]`'s `bool`.
    Name(String),
    /// `#[cfg(feature = "std")]`.
    Key(String, String),
    All(Vec<Cfg>),
    Any(Vec<Cfg>),
    Not(Box<Cfg>),
}

/// What the crate is being built with: the target's own cfgs, and every `--cfg`
/// value cargo passes (`feature="std"`).
///
/// The target half describes the host this compiler builds for: x86_64 Linux with
/// the GNU C library, a 64-bit little-endian pointer, and `panic = "unwind"` (a
/// panic here runs the frames' drop glue and ends the process with `exit(101)`;
/// there is no `catch_unwind` to resume into). `debug_assertions`
/// follows `-C debug-assertions`, as the three `debug_assert*` macros do, so a
/// crate gated on `#[cfg(debug_assertions)]` and a check written with
/// `debug_assert!` cannot disagree about which of them runs in one build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CfgSet {
    names: Vec<String>,
    keys: Vec<(String, String)>,
}

impl Default for CfgSet {
    fn default() -> CfgSet {
        CfgSet::host()
    }
}

/// The cfgs this compiler reports for the host it builds for: `--print cfg`'s
/// list, and the set a `#[cfg]` is evaluated against. **One table**, because two
/// tables are two answers: a build script asking `--print cfg` and an item's
/// `#[cfg]` must agree about the same build, and a key in one and not the other
/// silently drops items a probe said were there.
///
/// `panic = "unwind"` is what this build is: a panic runs the `Drop` glue of the
/// frames above it and then ends the process. There is no `catch_unwind` to hand
/// one to, so it is not the standard library's unwind either, but a crate gated on
/// `#[cfg(panic = "abort")]` — which asks whether destructors run — gets the
/// truthful answer. `debug_assertions` is set for the same kind of reason — the
/// `debug_assert*` macros here follow the same flag, so a crate gated on
/// `#[cfg(debug_assertions)]` and this build agree about which checks happen.
pub fn host_cfg_lines() -> Vec<String> {
    const ARCH: &str = if cfg!(target_arch = "x86_64") {
        "x86_64"
    } else if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else {
        "unknown"
    };
    const OS: &str = if cfg!(target_os = "linux") {
        "linux"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "unknown"
    };
    const ENV: &str = if cfg!(target_env = "gnu") {
        "gnu"
    } else if cfg!(target_env = "musl") {
        "musl"
    } else if cfg!(target_env = "msvc") {
        "msvc"
    } else {
        ""
    };
    let mut out = vec![
        format!("target_arch=\"{ARCH}\""),
        format!("target_os=\"{OS}\""),
        format!("target_env=\"{ENV}\""),
        "target_abi=\"\"".to_owned(),
        "target_vendor=\"unknown\"".to_owned(),
        "target_family=\"unix\"".to_owned(),
        "target_pointer_width=\"64\"".to_owned(),
        "target_endian=\"little\"".to_owned(),
        "debug_assertions".to_owned(),
        "panic=\"unwind\"".to_owned(),
        "unix".to_owned(),
    ];
    // The baseline x86-64 feature set rustc reports, and the atomic widths it
    // promises: a crate gated on either would otherwise see the predicate as false
    // on a host where rustc says it holds.
    if ARCH == "x86_64" {
        out.extend(["target_feature=\"fxsr\"", "target_feature=\"sse\"", "target_feature=\"sse2\""].map(str::to_owned));
        out.extend(["16", "32", "64", "8", "ptr"].map(|w| format!("target_has_atomic=\"{w}\"")));
    }
    out
}

impl CfgSet {
    /// The host's target cfgs, read from [`host_cfg_lines`] so the two cannot
    /// disagree.
    pub fn host() -> CfgSet {
        CfgSet::new(&host_cfg_lines())
    }

    /// A set built from `name` / `name="value"` specs alone.
    pub fn new(specs: &[String]) -> CfgSet {
        let mut set = CfgSet { names: Vec::new(), keys: Vec::new() };
        set.extend(specs);
        set
    }

    /// The host's cfgs plus what the invocation adds: `feature="std"`, `unix`.
    pub fn for_target(specs: &[String]) -> CfgSet {
        let mut set = CfgSet::host();
        set.extend(specs);
        set
    }

    /// Add `--cfg` values. A spec is `name` or `name="value"`; the value may be
    /// quoted the way cargo quotes it, and one this build cannot read is dropped
    /// rather than guessed at — a crate gated on it then sees the predicate as
    /// false, which is what rustc does for an unset cfg.
    pub fn extend(&mut self, specs: &[String]) {
        for spec in specs {
            let spec = spec.trim();
            match spec.split_once('=') {
                Some((key, value)) => {
                    let value = value.trim().trim_matches('"');
                    let pair = (key.trim().to_owned(), value.to_owned());
                    if !self.keys.contains(&pair) {
                        self.keys.push(pair);
                    }
                }
                None if !spec.is_empty() => self.names.push(spec.to_owned()),
                None => {}
            }
        }
    }

    /// Whether the crate is built with this predicate.
    pub fn holds(&self, cfg: &Cfg) -> bool {
        match cfg {
            // `#[cfg(unix)]` asks whether a name is set. A key that carries a value
            // (`target_os = "linux"`) is not a name: `#[cfg(target_os)]` is false,
            // and answering it true keeps an item rustc drops.
            Cfg::Name(name) => {
                self.names.iter().any(|set| set == name)
                    || self.keys.iter().any(|(key, value)| key == name && value.is_empty())
            }
            Cfg::Key(key, value) => self.keys.iter().any(|(set_key, set_value)| set_key == key && set_value == value),
            Cfg::All(list) => list.iter().all(|one| self.holds(one)),
            Cfg::Any(list) => list.iter().any(|one| self.holds(one)),
            Cfg::Not(inner) => !self.holds(inner),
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
    pub attrs: Attrs,
}

/// One `use` declaration, as the leaves it imports. A nested group
/// (`use a::{b, c::{d, e as f}};`) is the same list as the long spelling: a
/// prefix and the leaves under it, so the resolver has one shape to walk.
#[derive(Clone, Debug)]
pub struct UseTree {
    pub leaves: Vec<UseLeaf>,
    pub visibility: Vis,
    pub attrs: Attrs,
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
    /// `'static`. On an associated type the resolver checks it against the binding
    /// rather than accepting it: a binding can name a reference (`type Buffer =
    /// &'static i64`, refused by name) or a struct that holds one, because a
    /// reference field without a lifetime parameter is accepted here where rustc
    /// says `E0106`. On a type parameter the bound is refused by name.
    Static,
    /// One of the three call traits with its parenthesised signature:
    /// `F: Fn(i64) -> i64`. `name` is `Fn`, `FnMut` or `FnOnce` as written; a
    /// bound on any other trait's parenthesised form is [`BoundTree::Unsupported`].
    Call { name: String, params: Vec<TySrc>, ret: TySrc },
    /// `I: IntoIterator<Item = Comparator>`: a trait bound that also says what an
    /// associated type of the instantiation must be. The bindings are carried, not
    /// dropped: they are what the bound asks of a type, and a bound read without
    /// them accepts more than the source wrote.
    Assoc { name: String, bindings: Vec<(String, TySrc)> },
    /// `C: Carrier<K>`: a bound on a trait that takes type arguments, written
    /// positionally. The arguments are carried, because `Carrier<u8>` and
    /// `Carrier<i64>` are different promises and a bound read as the bare name
    /// accepts a type that implements only the other one. A list that also binds
    /// an associated type (`I: Add<I, Output = I>`) carries both: the arguments
    /// pick the instantiation and the bindings say what its associated types are,
    /// which is how `core::ops` writes every operator bound.
    Applied { name: String, args: Vec<TySrc>, bindings: Vec<(String, TySrc)> },
    /// `T: 'a`: a bound on how long a borrow lives. This build erases lifetimes, so
    /// the bound constrains nothing here and is accepted without a diagnosis.
    Lifetime(String),
    /// `T: for<'de> Deserialize<'de>`: a bound whose binder quantifies over
    /// lifetimes. Its lifetime arguments are erased like every other, so the bound
    /// is the trait at the arguments that are left — the same obligation a plain
    /// `T: Deserialize` writes here — and it is carried as its own shape because
    /// the *binder* is a promise an impl can break: an impl that names one
    /// concrete lifetime holds for that lifetime and not for every one. Resolution
    /// records the traits a parameter is bound this way, and a call asks the
    /// answering impl whether it holds for every lifetime (or for one).
    HigherRanked { name: String, args: Vec<TySrc>, bindings: Vec<(String, TySrc)> },
    /// `?Sized`: the one bound that *removes* a promise. A type parameter is
    /// `Sized` unless this is written, and `str` is not — so the relaxation has to
    /// survive parsing rather than read as a plain `Sized` bound.
    Maybe(String),
    /// A bound this compiler does not implement — an argument list mixing
    /// lifetimes with types it cannot read — carried so the refusal names it.
    Unsupported(String),
}

/// One generic parameter as source wrote it: a type parameter's name and bounds.
#[derive(Clone, Debug)]
pub struct GenericParamTree {
    pub name: String,
    pub span: Span,
    pub bounds: Vec<BoundTree>,
    /// `const N: usize`: a parameter that stands for a *value*, not a type. It is
    /// registered in the same list and at the same position as a type parameter,
    /// because that is the position a call names it in (`Cell<T, 3>`), and an
    /// argument at that position is a constant rather than a type.
    pub is_const: bool,
    /// The type a const parameter was declared with (`const V: u64`), when it
    /// declares one this build reads: the body's read of the parameter is a
    /// value of this type, not the `usize` an array-length parameter is.
    pub const_ty: Option<TySrc>,
    /// `trait Add<Rhs = Self>`: the type a use of the name takes at this
    /// position when it writes none. Carried, not dropped: a bare `Add` and
    /// `impl Add for N` mean `Add<Self>` and `Add<N>`, and reading a default as
    /// "no argument" refused the spelling `core::ops` is written in.
    pub default: Option<TySrc>,
}

/// The subject of one `where` predicate: what the clause puts a bound on.
#[derive(Clone, Debug, PartialEq)]
pub enum WhereTarget {
    /// `where T: Clone`: a parameter of the list this clause belongs to.
    Param(String),
    /// `where Self: Sized`.
    SelfType,
    /// `where Vec<T>: Clone`, `where I::Item: Debug`, a lifetime predicate: a
    /// subject this build does not fold, carried as its source text.
    Other(String),
}

/// One predicate of a `where` clause as source wrote it: the subject it constrains
/// and the bounds it writes there.
#[derive(Clone, Debug)]
pub struct WherePredTree {
    pub target: WhereTarget,
    pub bounds: Vec<BoundTree>,
    pub span: Span,
    /// The subject as the type grammar read it, for a subject that is a type of
    /// its own — `Self::Item`, `&'a T`, `u8`. Resolution reads it like any other
    /// type, so a bound on one is judged rather than carried as its spelling.
    /// A bare name is here too (`TySrc::Named`), which is how a name the
    /// parameter list does not hold (`where u8: Show`) is read as a type. `None`
    /// for a predicate whose subject is not a type at all (a lifetime bound).
    pub subject: Option<TySrc>,
}

/// A generic parameter list: its parameters, and a parameter kind this build
/// does not implement (a lifetime, a const generic), named rather than dropped.
#[derive(Clone, Debug, Default)]
pub struct GenericsTree(Option<Box<GenericsInner>>);

#[derive(Clone, Debug, Default)]
pub struct GenericsInner {
    pub params: Vec<GenericParamTree>,
    pub unsupported: Option<String>,
    pub where_clause: bool,
    /// The clause's predicates, in source order: `where T: Clone, U: Iterator` is
    /// the same bound set `<T: Clone, U: Iterator>` writes, so it is carried rather
    /// than only counted.
    pub where_preds: Vec<WherePredTree>,
    /// Whether the list wrote at least one lifetime parameter. Lifetimes are
    /// erased from `params` — a region is not a type this build carries — but the
    /// *presence* of one is the fact rustc's elision rule turns on: a declaration
    /// that wrote `<'a, T>` gives a signature naming it an input lifetime, so
    /// `struct Ref<'a, T>(..); fn f(r: Ref<Self>) -> &Backtrace` elides legally
    /// even though neither the parameter's syntax nor its fields show a `&`.
    pub has_lifetime: bool,
}

static EMPTY_GENERICS: SharedCell<std::sync::OnceLock<GenericsInner>> = SharedCell(std::sync::OnceLock::new());

impl std::ops::Deref for GenericsTree {
    type Target = GenericsInner;
    fn deref(&self) -> &GenericsInner {
        self.0.as_deref().unwrap_or_else(|| EMPTY_GENERICS.0.get_or_init(GenericsInner::default))
    }
}

impl std::ops::DerefMut for GenericsTree {
    fn deref_mut(&mut self) -> &mut GenericsInner {
        self.0.get_or_insert_with(|| Box::new(GenericsInner::default()))
    }
}

impl GenericsTree {
    pub fn new(inner: GenericsInner) -> GenericsTree {
        GenericsTree(Some(Box::new(inner)))
    }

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

/// A `type Name<T, …> = RHS;` alias: its name, its generic parameters, and the
/// type it stands for as written. The minimal form carries plain generic
/// parameters only — a bound, a `where` clause or a default on one is a shape
/// resolution refuses by name, not a construct this tree models.
#[derive(Clone, Debug)]
pub struct TypeAliasTree {
    pub name: String,
    pub name_span: Span,
    pub generics: GenericsTree,
    /// The right-hand side, as the type grammar wrote it; resolution substitutes
    /// the alias's arguments into it and resolves the result.
    pub rhs: TySrc,
    pub visibility: Vis,
}

#[derive(Clone, Debug)]
pub struct StructTree {
    pub name: String,
    pub name_span: Span,
    pub style: FieldsStyle,
    pub fields: Vec<FieldTree>,
    pub generics: GenericsTree,
    pub where_clause: bool,
    pub attrs: Attrs,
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
    /// An explicit discriminant (`Red = 3`) is the variant's tag value, which a
    /// cast reads and a `match` compares; resolution folds it, and a variant
    /// written without one takes the previous variant's value plus one.
    pub discriminant: Option<ExprTree>,
    /// `#[default]` was written on this variant. It is a `#[derive(Default)]`
    /// helper attribute, so it decides nothing about the variant itself and is
    /// read only by the derive that answers with it — which is why it is carried
    /// here as a flag rather than in the item's attribute list, where the
    /// resolver would judge it as an attribute nobody classified.
    pub default: bool,
}

#[derive(Clone, Debug)]
pub struct EnumTree {
    pub name: String,
    pub name_span: Span,
    pub variants: Vec<VariantTree>,
    pub generics: GenericsTree,
    pub where_clause: bool,
    pub attrs: Attrs,
    /// `pub`, `pub(crate)`, `pub(super)` or none: resolution enforces it at every
    /// access site outside this module.
    pub visibility: Vis,
    /// Every `#[derive(…)]` on the item, in source order. An enum's derive list is
    /// written from the variants the same way a struct's is from its fields.
    pub derives: Vec<Derive>,
}

/// One associated constant: `const K: i64 = 5;`. A trait declares one without a
/// value; an impl gives it one.
#[derive(Clone, Debug)]
pub struct ConstTree {
    pub name: String,
    /// The attributes written on the item, judged by the resolver like any other
    /// item's: `#[global_allocator]` on a `static` is named rather than dropped.
    pub attrs: Attrs,
    pub name_span: Span,
    pub ty: TySrc,
    /// The initialiser: `None` for a declaration inside a `trait` that wrote no
    /// default, `Some` for a constant and for a trait constant that did. Shared
    /// rather than owned because the resolver keeps it too — one table written
    /// once is one tree in memory — and a big literal array is a node per
    /// element.
    pub value: Option<std::rc::Rc<ExprTree>>,
    pub span: Span,
    /// `static K: T = …` rather than `const K: T = …`: one value with an
    /// address, which is what a lookup table is read through.
    pub is_static: bool,
    /// `mut` on a `static`, which this build refuses by name: a mutable static
    /// is a global write, and every table a crate carries is immutable.
    pub mutable: bool,
    /// The item's visibility, for a module-level constant.
    pub visibility: Vis,
}

/// One method a `trait` declares. A default body is carried as a flag rather
/// than dropped: a method with one is callable where no impl provides it.
#[derive(Clone, Debug)]
pub struct TraitMethodTree {
    pub f: FnTree,
    pub has_default: bool,
}

/// One associated type a `trait` declares: `type Buffer;`, optionally with
/// bounds.
#[derive(Clone, Debug)]
pub struct AssocTyDeclTree {
    pub name: String,
    pub name_span: Span,
    /// The bounds the declaration puts on every binding: `type A: Show;`. A
    /// lifetime bound is carried like any other and judged by the resolver, which
    /// is where `'static` is known to hold for every type this build writes.
    pub bounds: Vec<BoundTree>,
    /// A declaration this build does not read — a generic one (`type A<T>;`, a
    /// GAT) or one with a default (`type A = u8;`) — named rather than dropped.
    pub unsupported: Option<String>,
    pub span: Span,
}

/// A `trait` declaration: the methods, constants and associated types it
/// promises, and its own generic parameters (`Self` aside).
#[derive(Clone, Debug)]
pub struct TraitTree {
    pub name: String,
    pub name_span: Span,
    pub generics: GenericsTree,
    /// The traits written after the colon: `trait Encode: private::Sealed`. An
    /// impl of this trait exists only where the type implements each of them.
    pub supertraits: Vec<BoundTree>,
    pub methods: Vec<TraitMethodTree>,
    pub consts: Vec<ConstTree>,
    pub assoc_types: Vec<AssocTyDeclTree>,
    /// Macro items, counted and refused by name rather than dropped: a dropped
    /// one makes a use of it an unresolved name.
    pub other_items: usize,
    /// Whether the declaration was written `unsafe trait`: every `impl` of it
    /// must be an `unsafe impl`, a promise about a contract the compiler cannot
    /// check — `bytemuck`'s `Pod` and `zerocopy`'s `FromBytes` are the shapes.
    pub unsafety: bool,
    pub attrs: Attrs,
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

/// A macro invocation written at item position inside an `impl` block:
/// `impl X { m!(); }`. What it expands to is spliced into the block where it
/// stood, so the items it writes are the block's items — the same namespace a
/// written method or associated type lands in, under the same duplicate rules.
#[derive(Clone, Debug)]
pub struct ImplMacroTree {
    /// The path the invocation names, `::` between its segments.
    pub name: String,
    /// The invocation's own argument tokens, which the definition's matcher
    /// reads: an `impl` item's call site carries no `syn` item to re-read them
    /// from once the tree is built.
    pub tokens: proc_macro2::TokenStream,
    pub span: Span,
}

/// An `impl` block: the type it is for, and the functions and methods in it.
#[derive(Clone, Debug)]
pub struct ImplTree {
    pub self_ty: TySrc,
    pub self_ty_span: Span,
    /// Macro items inside the block, in source order, still unexpanded. The
    /// expansion pass splices what each writes into this tree's `methods`,
    /// `consts` and `assoc_types`; one that survives to registration means the
    /// block was never expanded, which is refused rather than read with the
    /// items silently missing.
    pub macro_items: Vec<ImplMacroTree>,
    /// Items of a kind this build does not read at all (a `syn` verbatim item):
    /// counted and refused rather than dropped, because dropping one makes a use
    /// of it an unresolved name.
    pub other_items: usize,
    /// The trait an `impl Trait for T` names. A trait this build does not
    /// declare is refused by name before any body runs.
    pub trait_path: Option<String>,
    /// The type arguments the header writes after the trait's name:
    /// `impl<K> Carrier<K> for u64` is one argument, the block's own `K`. They are
    /// carried so the impl registers as `Carrier<K>` and not as "some `Carrier`".
    pub trait_args: Vec<TySrc>,
    /// An argument this build does not read — an associated-type binding
    /// (`impl Iterator<Item = u8> for X`) — carried so registration refuses the
    /// impl by name instead of reading it as the bare trait.
    pub trait_args_unsupported: Option<String>,
    /// The one lifetime argument the header wrote as a lifetime of its own
    /// rather than a parameter of the block: `impl Tr<'static> for X` names
    /// `'static`, `impl<'a> Tr<'a> for X` names none. Lifetimes are erased here,
    /// so the two impls are the same row — and the first holds for one lifetime
    /// where the second holds for all of them, which is the difference a
    /// `for<'a>` bound asks about.
    pub trait_lifetime_specific: Option<String>,
    /// Whether the block was written `unsafe impl`. Only an auto trait (`Send`,
    /// `Sync`) is implemented this way, and rustc refuses the safe spelling of it.
    pub unsafety: bool,
    pub methods: Vec<FnTree>,
    /// The associated constants the block declares, with their initialisers.
    pub consts: Vec<ConstTree>,
    /// The associated type bindings the block declares: `type Target = Point;`.
    pub assoc_types: Vec<AssocTypeTree>,
    pub generics: GenericsTree,
    pub attrs: Attrs,
}

/// One associated type binding in an `impl` block: `type Target = Point;`.
#[derive(Clone, Debug)]
pub struct AssocTypeTree {
    pub name: String,
    pub ty: TySrc,
    pub span: Span,
}

/// A type as the source wrote it.
///
/// A constant expression where a const argument goes, in the shapes a length
/// folds: a literal, a path, arithmetic over constant expressions, and casts.
/// Anything else (a call, a block with statements) is not carried and the
/// caller refuses the argument by name.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ConstArgExpr {
    Int(i128),
    Path(Vec<String>),
    Unary(UnOp, Box<ConstArgExpr>),
    Binary(BinOp, Box<ConstArgExpr>, Box<ConstArgExpr>),
    Cast(Box<ConstArgExpr>, Box<TySrc>),
}

impl ConstArgExpr {
    /// The expression as source would write it, for a refusal that quotes it.
    pub fn spelling(&self) -> String {
        match self {
            ConstArgExpr::Int(value) => value.to_string(),
            ConstArgExpr::Path(segments) => segments.join("::"),
            ConstArgExpr::Unary(op, inner) => format!("{}{}", op.symbol(), inner.spelling()),
            ConstArgExpr::Binary(op, left, right) => format!("{} {} {}", left.spelling(), op.symbol(), right.spelling()),
            ConstArgExpr::Cast(value, ty) => format!("{} as {}", value.spelling(), ty.spelling()),
        }
    }

    /// The same tree as the expression shapes the constant folders read.
    pub fn expr_tree(&self) -> ExprTree {
        let span = Span::DUMMY;
        let kind = match self {
            ConstArgExpr::Int(value) => ExprKind::Int { value: IntValue::from_i128(*value), suffix: None },
            ConstArgExpr::Path(segments) => ExprKind::Path(Box::new(PathExpr { segments: segments.clone(), type_args: Vec::new(), span, qualifier_type_args: Vec::new() })),
            ConstArgExpr::Unary(op, inner) => ExprKind::Unary(*op, Box::new(inner.expr_tree())),
            ConstArgExpr::Binary(op, left, right) => {
                ExprKind::Binary(*op, Box::new(left.expr_tree()), Box::new(right.expr_tree()))
            }
            ConstArgExpr::Cast(value, ty) => {
                ExprKind::Cast(Box::new(CastExpr { value: Box::new(value.expr_tree()), ty: (**ty).clone() }))
            }
        };
        ExprTree { span, kind }
    }
}

/// A type this compiler does not have is carried as [`TySrc::Unsupported`] with
/// the text it met, and registration refuses it by name: a signature this
/// compiler cannot represent is a missing feature, never an accepted one.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum TySrc {
    Unit,
    /// `!`: the type of a value that is never produced, which is what a function
    /// that ends the process answers.
    Never,
    Int(IntTy),
    Float(FloatTy),
    Bool,
    /// `char`: one Unicode scalar value, four bytes wide.
    Char,
    /// `str`: the unsized string type, which is only nameable behind a `&`.
    Str,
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
    /// `Cell<T, 3>`'s second argument: a constant written where a type argument
    /// goes. A const parameter is the same slot spelled by name.
    Const(u64),
    /// `Cell<T, N>` where `N` is a const parameter of the enclosing item.
    ConstParam(String),
    /// A constant expression written where a const argument goes
    /// (`enc::<{ u128::MAX_STR_LEN - 16 }>`): carried as the small tree it is
    /// (an `ExprTree` has no `Eq`, and this type's equality is load-bearing)
    /// and folded where a constant's value lives, never read as a type.
    ConstExpr(Box<ConstArgExpr>),
    /// A type constructor applied to arguments: `Pair<i32>`, `Wrap<T>`. The
    /// arguments are types too, so a parameter inside one is a parameter.
    App { name: String, args: Vec<TySrc> },
    /// `&T` / `&mut T`. Only an ADT pointee is accepted; anything else is carried
    /// as [`TySrc::Unsupported`] with the source's own spelling.
    Ref { mutable: bool, of: Box<TySrc> },
    /// `[T; N]`, by value. The length is a literal or an associated constant
    /// ([`ArrayLen`]): any other expression (`[T; 2 + 1]`) is a const evaluation
    /// this build does not do, and it is refused by name rather than folded
    /// optimistically.
    Array { elem: Box<TySrc>, len: ArrayLen },
    /// `&[T]` / `&mut [T]`: a slice, which is a reference by another name — and
    /// the bare `[T]`, which is not.
    ///
    /// `bare` is whether the `&` was left off. The two are one *shape* in this
    /// build (the slice type is the fat pointer itself, so `&[T]` and `[T]` are
    /// read through the same pair of words), but they are not one *type*: rustc
    /// sizes `&[T]` at two words and refuses a slot for `[T]`, which has no size
    /// at all. Keeping the spelling means a position that needs a size asks the
    /// question rustc asks — `size_of::<[u8]>()` is `E0277`, not the 16 the
    /// reference would answer.
    Slice { mutable: bool, bare: bool, of: Box<TySrc> },
    /// `*const T` / `*mut T`. Only an element, a struct or an enum is a pointee:
    /// a pointer to a pointer is a shape this build does not lay out.
    Ptr { mutable: bool, of: Box<TySrc> },
    /// `fn(i64, bool) -> i64`: a function pointer's type. The signature is what a
    /// call through one is checked against.
    ///
    /// `unsafety` is the written `unsafe fn(..)`: it is a different type from
    /// `fn(..)`, whose call needs no block and which an `unsafe fn` may not back.
    Fn { unsafety: bool, params: Vec<TySrc>, ret: Box<TySrc> },
    /// `<T as Trait>::Item`: an associated type named through the trait that
    /// declares it, which is how a crate disambiguates one and how `itoa` writes
    /// the buffer it reads through. The type is resolved like `T::Item`, with the
    /// trait fixed by the path rather than searched for among the bounds.
    Qualified(Box<QualifiedTy>),
    /// `dyn Trait`: a trait object. Unsized on its own, so the only type this build
    /// has for it is the pointee of a `&`, a `&mut` or a `Box` — or a declaration
    /// that names it without a value behind it (`type Target = dyn Trait;`, an
    /// `impl` for one). `path` is the trait's name as written, which resolution
    /// walks like any other path; `bounds` are the `+ …` bounds written beside it,
    /// which is how every real error payload spells one (`dyn StdError + Send +
    /// Sync + 'a`), and which carry the auto-trait identity the object's type has;
    /// `bindings` are the associated types its own argument list fixed
    /// (`dyn Iterator<Item = u8>`), which is what tells an iterator object what it
    /// hands.
    Dyn(Box<DynTy>),
    /// `impl Trait`: an opaque type — in return position, the concrete type
    /// of the body's tail, settled when that body is checked; in parameter
    /// position it never reaches here (it becomes an anonymous generic
    /// parameter at signature lowering). Anywhere else resolution refuses it
    /// by name, as rustc does.
    ImplTrait { bounds: Vec<BoundTree> },
    /// `(A, B)`: a tuple type. `()` is [`TySrc::Unit`] and never a zero-element
    /// tuple; `(A,)` is a one-element tuple, as rustc reads the trailing comma.
    Tuple(Vec<TySrc>),
    Unsupported(String),
}

/// The payload of [`TySrc::Dyn`], boxed so the common type shapes stay small.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DynTy {
    pub path: Vec<String>,
    pub args: Vec<TySrc>,
    pub bounds: Vec<DynBound>,
    pub bindings: Vec<(String, TySrc)>,
}

/// The payload of [`TySrc::Qualified`], boxed so the common type shapes stay small.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct QualifiedTy {
    pub self_ty: Box<TySrc>,
    pub trait_path: Vec<String>,
    pub trait_args: Vec<TySrc>,
    pub name: String,
}

/// One `+ …` bound beside a `dyn Trait`, in the order it was written.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum DynBound {
    /// `+ 'static` or `+ 'a`. Lifetimes are erased everywhere in this build, so the
    /// bound promises nothing here; it is carried so a refusal quotes what the
    /// source wrote rather than a shortened type, and so both front ends build one
    /// tree.
    Lifetime(String),
    /// `+ Send`, `+ Sync`: a bound that names a trait. A marker bound renders the
    /// object it qualifies no different — every type this build names holds
    /// `Send`/`Sync`, so the object keeps the one vtable it has — and any other
    /// trait written in second position asks for a table entry this build does not
    /// have, which resolution refuses by name.
    Trait(Vec<String>),
}

impl DynBound {
    /// The bound as the source wrote it, for a display or a refusal.
    pub fn spelling(&self) -> String {
        match self {
            DynBound::Lifetime(name) => format!("'{name}"),
            DynBound::Trait(segments) => segments.join("::"),
        }
    }
}

/// One `+ …` bound after a `dyn Trait`'s object trait: a lifetime, or a trait with
/// no arguments. The two shapes this build does not carry — `?Trait` and a bound
/// with an argument list — answer `None`, and the caller refuses the whole object
/// by its own spelling rather than dropping a bound the source wrote.
#[cfg(feature = "syn-frontend")]
fn dyn_bound(bound: &syn::TypeParamBound) -> Option<DynBound> {
    match bound {
        syn::TypeParamBound::Lifetime(lifetime) => Some(DynBound::Lifetime(lifetime.ident.to_string())),
        syn::TypeParamBound::Trait(trait_bound)
            if matches!(trait_bound.modifier, syn::TraitBoundModifier::None)
                && trait_bound.lifetimes.is_none()
                && trait_bound.path.segments.iter().all(|segment| matches!(segment.arguments, syn::PathArguments::None)) =>
        {
            Some(DynBound::Trait(path_segments(&trait_bound.path)))
        }
        _ => None,
    }
}

/// One `dyn Trait + …` bound list, as the source wrote it: the trait's own path
/// with each `+ …` bound after it, which is the spelling a reader of a refusal
/// compares against their line.
fn dyn_spelling(path: &[String], args: &[TySrc], bounds: &[DynBound]) -> String {
    let mut text = format!("dyn {}{}", path.join("::"), args_of(args));
    for bound in bounds {
        text.push_str(" + ");
        text.push_str(&bound.spelling());
    }
    text
}

/// The arguments a qualified path's trait carries, spelled for a diagnostic:
/// `""` for none, `<u8>` for one, `<u8, u16>` for two.
fn args_of(args: &[TySrc]) -> String {
    match args.is_empty() {
        true => String::new(),
        false => format!("<{}>", args.iter().map(TySrc::spelling).collect::<Vec<_>>().join(", ")),
    }
}

impl TySrc {
    /// How a refusal names this type: the source's own spelling.
    pub fn describe(&self) -> String {
        match self {
            TySrc::Unit => "the unit type `()`".to_owned(),
            TySrc::Never => "the never type `!`".to_owned(),
            TySrc::Int(int) => format!("the type `{}`", int.name()),
            TySrc::Float(float) => format!("the type `{}`", float.name()),
            TySrc::Bool => "the type `bool`".to_owned(),
            TySrc::Char => "the type `char`".to_owned(),
            TySrc::Str => "the type `str`".to_owned(),
            TySrc::Named(name) => format!("the type `{name}`"),
            TySrc::Path(segments) => format!("the type `{}`", segments.join("::")),
            TySrc::Const(value) => format!("the constant `{value}`"),
            TySrc::ConstParam(name) => format!("the const parameter `{name}`"),
            TySrc::ConstExpr(expr) => format!("the constant expression `{}`", expr.spelling()),
            TySrc::App { name, args } => {
                let args: Vec<String> = args.iter().map(|arg| arg.spelling()).collect();
                format!("the type `{name}<{}>`", args.join(", "))
            }
            TySrc::Ref { mutable: false, of } => format!("the type `&{}`", of.spelling()),
            TySrc::Fn { unsafety, params, ret } => {
                let params: Vec<String> = params.iter().map(|param| param.spelling()).collect();
                format!("the type `{}fn({}) -> {}`", if *unsafety { "unsafe " } else { "" }, params.join(", "), ret.spelling())
            }
            TySrc::Ref { mutable: true, of } => format!("the type `&mut {}`", of.spelling()),
            TySrc::Qualified(q) => {
                let QualifiedTy { self_ty, trait_path, trait_args, name } = &**q;
                format!("the type `<{} as {}{}>::{name}`", self_ty.spelling(), trait_path.join("::"), args_of(trait_args))
            }
            TySrc::Array { elem, len } => format!("the type `[{}; {}]`", elem.spelling(), len.describe()),
            TySrc::Slice { bare: true, of, .. } => format!("the type `[{}]`", of.spelling()),
            TySrc::Slice { bare: false, mutable: false, of } => format!("the type `&[{}]`", of.spelling()),
            TySrc::Slice { bare: false, mutable: true, of } => format!("the type `&mut [{}]`", of.spelling()),
            TySrc::Ptr { mutable: false, of } => format!("the type `*const {}`", of.spelling()),
            TySrc::Ptr { mutable: true, of } => format!("the type `*mut {}`", of.spelling()),
            TySrc::Dyn(d) => {
                let DynTy { path, args, bounds, .. } = &**d;
                format!("the type `{}`", dyn_spelling(path, args, bounds))
            }
            TySrc::ImplTrait { .. } => "the type `impl Trait`".to_owned(),
            TySrc::Tuple(elements) => {
                let listed: Vec<String> = elements.iter().map(|element| element.spelling()).collect();
                // rustc writes a one-element tuple with the trailing comma that
                // makes it one: `(u8,)`, never `(u8)`.
                match listed.len() {
                    1 => format!("the type `({},)`", listed[0]),
                    _ => format!("the type `({})`", listed.join(", ")),
                }
            }
            TySrc::Unsupported(text) => text.clone(),
        }
    }
}

/// The length of an array type: the literal the source wrote, or an associated
/// constant read through a type, which is how a crate sizes a buffer by the trait
/// it implements (`[MaybeUninit<u8>; I::MAX_STR_LEN]`, `[u8; Self::N]`).
///
/// The path is kept as written, not folded here: its value lives in an impl
/// registration reads, and a length whose value that impl does not settle is
/// refused by name rather than guessed.
#[derive(Clone, Debug)]
pub enum ArrayLen {
    Lit(u64),
    /// `[T; N]` where `N` is a const parameter of the item: a length the
    /// instantiation folds, not a value registration can read.
    Param(String),
    /// `[T; Self::N]`, `[T; Prim::N]`, `[T; P::N]` and `[T; <T as Trait>::N]`. The
    /// optional trait path is the qualified spelling's; the rest search the
    /// bounds in scope, exactly as the same path in an expression does.
    Assoc(Box<ArrayAssoc>),
    /// Any other constant expression: `[T; N]` for a module-level `const`,
    /// `[u8; 2 + 1]`, `[u8; BITS / 8]`, `[u8; size_of::<u64>()]`. The expression
    /// is carried as source shapes and folded where a `const` item's value lives —
    /// registration, which reads the constants — because a length that names one
    /// has no value at parse time. It is built with no spans: a length's refusal
    /// points at the type or field that wrote it, never inside the expression.
    Expr(Box<ExprTree>),
}

/// The payload of [`ArrayLen::Assoc`], boxed to keep every type node small.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ArrayAssoc {
    pub self_ty: Box<TySrc>,
    pub trait_path: Option<Vec<String>>,
    pub name: String,
}

impl ArrayLen {
    /// How a refusal names this length: the source's own spelling.
    pub fn describe(&self) -> String {
        match self {
            ArrayLen::Lit(len) => len.to_string(),
            ArrayLen::Param(name) => name.clone(),
            ArrayLen::Assoc(a) => {
                let ArrayAssoc { self_ty, trait_path, name } = &**a;
                let base = self_ty.spelling();
                match trait_path {
                    Some(path) => format!("<{base} as {}>::{name}", path.join("::")),
                    None => format!("{base}::{name}"),
                }
            }
            ArrayLen::Expr(expr) => len_expr_spelling(expr),
        }
    }
}

/// Two lengths are one length when they are written the same way: an expression's
/// nodes carry floats (which are no `Eq`), so the comparison is on the spelling a
/// refusal would print rather than on the tree.
impl PartialEq for ArrayLen {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (ArrayLen::Lit(left), ArrayLen::Lit(right)) => left == right,
            (ArrayLen::Assoc(_), ArrayLen::Assoc(_)) | (ArrayLen::Expr(_), ArrayLen::Expr(_)) => {
                self.describe() == other.describe()
            }
            _ => false,
        }
    }
}

impl Eq for ArrayLen {}

/// A carried length expression as source would write it, for a refusal that
/// quotes what it could not fold.
fn len_expr_spelling(expr: &ExprTree) -> String {
    match &expr.kind {
        ExprKind::Int { value, suffix } => match suffix {
            Some(int) => format!("{}{}", value.get(), int.name()),
            None => value.to_string(),
        },
        ExprKind::Bool(value) => value.to_string(),
        ExprKind::Path(path) => path.segments.join("::"),
        ExprKind::Unary(op, inner) => format!("{}{}", op.symbol(), len_expr_spelling(inner)),
        ExprKind::Binary(op, left, right) => {
            format!("{} {} {}", len_expr_spelling(left), op.symbol(), len_expr_spelling(right))
        }
        ExprKind::Cast(cast) => {
            format!("{} as {}", len_expr_spelling(&cast.value), cast.ty.spelling())
        }
        // A call names the function the source called: the turbofish only when the
        // source wrote one, so `count()` does not print as `count::<>()`.
        ExprKind::Call(call) => {
            let name = call.callee.join("::");
            match call.type_args.is_empty() {
                true => format!("{name}()"),
                false => {
                    let args: Vec<String> = call.type_args.iter().map(TySrc::spelling).collect();
                    format!("{name}::<{}>()", args.join(", "))
                }
            }
        }
        ExprKind::Block(body) => len_body_spelling(body),
        ExprKind::If(if_expr) => {
            let cond = len_expr_spelling(&if_expr.cond);
            let then = len_body_spelling(&if_expr.then);
            match &if_expr.otherwise {
                None => format!("if {cond} {{ {then} }}"),
                Some(otherwise) => format!("if {cond} {{ {then} }} else {{ {} }}", len_expr_spelling(otherwise)),
            }
        }
        other => format!("{other:?}"),
    }
}

/// A `len_expr` body as source would write it, for the same refusal: statements the
/// carried set does not have render as `…`, because the refusal has already said
/// which statement it is.
fn len_body_spelling(body: &BodyTree) -> String {
    let mut parts: Vec<String> = Vec::with_capacity(body.stmts.len() + 1);
    for stmt in &body.stmts {
        match &stmt.form {
            StmtForm::Expr(expr) => parts.push(format!("{};", len_expr_spelling(expr))),
            StmtForm::Let(let_stmt) => match &let_stmt.init {
                Some(init) => parts.push(format!("let {} = {};", let_stmt.name, len_expr_spelling(init))),
                None => parts.push(format!("let {};", let_stmt.name)),
            },
            _ => parts.push("…".to_owned()),
        }
    }
    if let Some(tail) = &body.tail {
        parts.push(len_expr_spelling(tail));
    }
    parts.join(" ")
}

impl TySrc {
    /// The type as the source would write it, with no "the type `…`" wrapper: one
    /// name, one segment (`u8`, `Self`, `Pair`, `a::B`), for a caller that embeds
    /// it in a larger spelling.
    pub fn spelling(&self) -> String {
        match self {
            TySrc::Unit => "()".to_owned(),
            TySrc::Never => "!".to_owned(),
            TySrc::Int(int) => int.name().to_owned(),
            TySrc::Float(float) => float.name().to_owned(),
            TySrc::Bool => "bool".to_owned(),
            TySrc::Char => "char".to_owned(),
            TySrc::Str => "str".to_owned(),
            TySrc::Named(name) => name.clone(),
            TySrc::ImplTrait { .. } => "impl Trait".to_owned(),
            TySrc::Path(segments) => segments.join("::"),
            TySrc::Const(value) => value.to_string(),
            TySrc::ConstParam(name) => name.clone(),
            TySrc::ConstExpr(expr) => format!("{{{}}}", expr.spelling()),
            TySrc::App { name, args } => {
                let args: Vec<String> = args.iter().map(|arg| arg.spelling()).collect();
                format!("{name}<{}>", args.join(", "))
            }
            TySrc::Ref { mutable: false, of } => format!("&{}", of.spelling()),
            TySrc::Ref { mutable: true, of } => format!("&mut {}", of.spelling()),
            TySrc::Slice { bare: true, of, .. } => format!("[{}]", of.spelling()),
            TySrc::Slice { bare: false, mutable: false, of } => format!("&[{}]", of.spelling()),
            TySrc::Slice { bare: false, mutable: true, of } => format!("&mut [{}]", of.spelling()),
            TySrc::Ptr { mutable: false, of } => format!("*const {}", of.spelling()),
            TySrc::Ptr { mutable: true, of } => format!("*mut {}", of.spelling()),
            TySrc::Fn { unsafety, params, ret } => {
                let params: Vec<String> = params.iter().map(|param| param.spelling()).collect();
                format!("{}fn({}) -> {}", if *unsafety { "unsafe " } else { "" }, params.join(", "), ret.spelling())
            }
            TySrc::Array { elem, len } => format!("[{}; {}]", elem.spelling(), len.describe()),
            // rustc writes a one-element tuple with the trailing comma that makes
            // it one: `(u8,)`, never `(u8)`.
            TySrc::Tuple(elements) => {
                let written: Vec<String> = elements.iter().map(|element| element.spelling()).collect();
                match written.len() {
                    1 => format!("({},)", written[0]),
                    _ => format!("({})", written.join(", ")),
                }
            }
            TySrc::Qualified(q) => {
                let QualifiedTy { self_ty, trait_path, trait_args, name } = &**q;
                format!("<{} as {}{}>::{name}", self_ty.spelling(), trait_path.join("::"), args_of(trait_args))
            }
            TySrc::Dyn(d) => {
                let DynTy { path, args, bounds, .. } = &**d;
                dyn_spelling(path, args, bounds)
            }
            TySrc::Unsupported(text) => text.clone(),
        }
    }
}

/// Whether a written type leaves a hole: `_`, or a name with one inside
/// (`Vec<_>`, `(&str, _)`). A hole is not a demand — rustc infers it from the
/// position or the body — so every position that has to decide what a written
/// type asks asks this one question: the turbofish consumer that settles nothing
/// for a `collect::<Vec<_>>()`, the body annotation that answers an inference
/// variable for `let v: Vec<_> = vec![1u8]`, and an item signature, which is
/// where rustc refuses a hole instead (`E0121`).
pub fn names_a_hole(src: &TySrc) -> bool {
    match src {
        TySrc::Named(name) => name == "_",
        TySrc::Path(segments) => segments.iter().any(|segment| segment == "_"),
        TySrc::App { args, .. } | TySrc::Tuple(args) => args.iter().any(names_a_hole),
        TySrc::Ref { of, .. } | TySrc::Slice { of, .. } | TySrc::Ptr { of, .. } => names_a_hole(of),
        TySrc::Array { elem, .. } => names_a_hole(elem),
        TySrc::Fn { params, ret, .. } => params.iter().any(names_a_hole) || names_a_hole(ret),
        TySrc::Qualified(q) => names_a_hole(&q.self_ty) || q.trait_args.iter().any(names_a_hole),
        _ => false,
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

/// The ABI a signature names. `extern "C"` is the calling convention this build
/// emits for another object's symbol, and a bare `extern` is `"C"` in Rust; every
/// other spelling is carried so the refusal can name what it met rather than
/// calling it "an `extern` function".
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum Abi {
    #[default]
    Rust,
    C,
    Named(Box<String>),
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
    /// Whether a reference written in return position names a lifetime —
    /// `-> &'a [u8]` and `-> &'static str` do, and `-> &[u8]` does not. The
    /// lifetime itself is erased everywhere downstream (this build checks none),
    /// so its *presence* is the one fact left, and it is the fact rustc's elision
    /// rule turns on: a returned reference with no lifetime written and no
    /// parameter to elide from is E0106.
    pub ret_written_lifetime: bool,
    /// Whether the return type's outermost reference is **elided** — `-> &T`, `-> &mut T`
    /// or `-> &'_ T`. That is not the complement of [`FnTree::ret_written_lifetime`]: a
    /// `'_` is spelled and rustc's rule still treats it as elided (rustc answers
    /// `E0106` for `fn f<'a>(x: &'a u32, y: &'a u32) -> &'_ u32`), and a lifetime
    /// written inside a trait object is neither the outermost reference's nor elided.
    pub ret_elided: bool,
    /// How many lifetime positions each parameter's type writes, one entry per [`FnTree::params`]
    /// position: its `&`/`&mut`s and the lifetimes the inside of the type mentions (`Ref<'a>`,
    /// `Ref<'_>`). rustc gives an elided output lifetime the input's only when the input list
    /// writes **exactly one** such position, counting a `&self`/`&mut self` receiver as one, and
    /// refuses `E0106` otherwise — two `&` parameters are two positions however few lifetime
    /// names they share. Carried per parameter so a refusal can name the parameters it counted.
    pub param_lifetimes: Option<Box<[usize]>>,
    /// Generic parameters, lifetimes included.
    pub generics: GenericsTree,
    /// A `where` clause. It is not a parameter, and it constrains the item just as
    /// hard — the review found `fn main() where Vec<u8>: Copy` compiling and
    /// printing, which rustc rejects with E0277 — so it is carried too.
    pub where_clause: bool,
    /// Attributes on the item, counted. `#[cfg]` decides whether an item exists at
    /// all, so an attribute this front end drops is not a missing feature but a
    /// wrong program: they are carried and refused, never discarded.
    pub attrs: Attrs,
    /// `unsafe fn`. Carried for the same reason.
    pub unsafety: bool,
    /// The ABI the signature names: `extern "…" fn` (an ABI or a bare `extern`).
    /// `extern "C"` is the one this build calls a C symbol with, and any other
    /// spelling is carried by name so a refusal can say which it met.
    pub abi: Abi,
    /// A declaration in an `extern` block: no body, and the name written here is
    /// the linker symbol another object provides. Its `abi` is therefore `C` and
    /// its `unsafety` is set — an item in an `extern` block is unsafe to call
    /// however it is written.
    pub foreign: bool,
    /// `const fn`.
    pub constness: bool,
    /// `async fn`.
    pub asyncness: bool,
    /// `...` in the parameter list. Carried because it changes what a call
    /// means and the def row's signature byte has no bit left for it, so it is
    /// refused before resolution rather than dropped.
    pub variadic: bool,
    pub body: BodyTree,
    /// Where this function's body lives in its file, when the front end stripped
    /// it out before parsing (see [`strip_fn_bodies`]). `body` is then the empty
    /// tree and the bytes at `file[lo..hi]` are the `{ ... }` to re-parse with
    /// [`parse_body`] when the item pass reaches this item — one body at a time,
    /// never the crate's. `None` means the tree in `body` is the body: a body a
    /// macro or a derive wrote has no source bytes, and a `const fn` is parsed
    /// eagerly because its evaluator runs before the item pass. Twelve bytes,
    /// and the scratch copy of the source is gone for the rest of the compile.
    pub body_span: Option<Box<BodySpan>>,
}

/// A block: its statements, and the tail expression that is its value.
/// One closure parameter: the pattern it binds, and the type it was annotated
/// with. rustc infers a closure's parameter types from its call sites; this build
/// takes them from the annotation or from the expected `Fn(..)` signature, and
/// refuses a parameter neither supplies (E0282) instead of guessing one.
///
/// The parameter is a pattern like any other — `(a, b)`, `S { x, .. }`, `mut x`,
/// `ref x`, `&x` — and is read here by the same pattern parser every `match` arm
/// and `let` goes through, so a shape that parser learns is a shape a closure
/// parameter takes.
#[derive(Clone, Debug)]
pub struct ClosureParamTree {
    pub pattern: PatTree,
    pub ty: Option<TySrc>,
    pub span: Span,
}

#[derive(Clone, Default)]
pub struct BodyTree(Option<Box<BodyInner>>);

impl std::fmt::Debug for BodyTree {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            Some(inner) if !inner.stmts.is_empty() || inner.tail.is_some() => {
                f.debug_tuple("BodyTree").field(inner).finish()
            }
            _ => f.debug_tuple("BodyTree").field(&Option::<BodyInner>::None).finish(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct BodyInner {
    pub stmts: Vec<StmtTree>,
    pub tail: Option<Box<ExprTree>>,
}

static EMPTY_BODY: SharedCell<std::sync::OnceLock<BodyInner>> = SharedCell(std::sync::OnceLock::new());

impl std::ops::Deref for BodyTree {
    type Target = BodyInner;
    fn deref(&self) -> &BodyInner {
        self.0.as_deref().unwrap_or_else(|| EMPTY_BODY.0.get_or_init(BodyInner::default))
    }
}

impl std::ops::DerefMut for BodyTree {
    fn deref_mut(&mut self) -> &mut BodyInner {
        self.0.get_or_insert_with(|| Box::new(BodyInner::default()))
    }
}

impl BodyTree {
    pub fn new(inner: BodyInner) -> BodyTree {
        if inner.stmts.capacity() == 0 && inner.tail.is_none() { BodyTree(None) } else { BodyTree(Some(Box::new(inner))) }
    }

    /// What this tree's own storage costs, in the capacity basis the budget uses —
    /// a **lower bound**, and labelled as one.
    ///
    /// A `StmtTree` carries its expression inline, so the statement vector's
    /// capacity counts every statement row. What it does not follow is a `Vec` or a
    /// `Box` nested *inside* an expression (a call's arguments, a block's
    /// statements), so the real figure is at or above this one.
    pub fn capacity_bytes(&self) -> u64 {
        busty_span::vec_capacity_bytes(&self.stmts)
            + self.tail.as_ref().map(|tail| std::mem::size_of_val(&**tail) as u64).unwrap_or(0)
    }
}

/// Release every item's token stream, and its modules' too.
///
/// An item keeps its own `to_token_stream()` from the parse onward because a
/// `macro_rules!` matcher reads token trees and nothing reads source text. Once
/// expansion is over, no phase looks at an item's source again — lowering reads the
/// typed tree, registration reads signatures — so what is left is a second copy of
/// the crate held to the end of the compile for no reader.
/// The byte range one function body occupies in its file: twelve bytes that
/// stand in for a [`BodyTree`]'s worth of boxes. The source itself is retained
/// by the driver for the whole compile (diagnostics read it), so the range
/// stays valid from the parse to the item pass, and the body is rebuilt from
/// it — [`parse_body`] — only when its item is checked, then dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BodySpan {
    pub file: FileId,
    pub lo: u32,
    pub hi: u32,
}

impl BodySpan {
    /// The span of the body's braces, as the store writes spans: an eight-byte
    /// [`Span`] over `{ ... }`, width clamped the way every span is.
    pub fn span(&self) -> Span {
        Span::new(self.file, self.lo, (self.hi.saturating_sub(self.lo)).min(u16::MAX as u32) as u16)
    }
}

/// Release every item's macro scope. Lowering clones each item's scope
/// into its body's table slot (`LoweredBody::scope`), which is the copy the
/// item pass expands under; the tree's own copy is then dead weight — a
/// `Vec<String>` module path per item, held through registration beside
/// the resolver it duplicates. Registration never reads `ItemTree::scope`.
pub fn drop_scopes(items: &mut [ItemTree]) {
    for item in items.iter_mut() {
        item.scope = None;
        if let ItemData::Mod(tree) = &mut item.data {
            if let Some(inner) = &mut tree.items {
                drop_scopes(inner);
            }
        }
    }
}

/// Release the source locations `proc_macro2` kept for every text this front end
/// has parsed.
///
/// `proc_macro2`'s fallback lexer records each parsed string in a thread-local
/// `SourceMap` so a span can answer `start()`/`end()`, and nothing ever removes an
/// entry: one file's parse leaves its whole text plus a line table resident for the
/// life of the thread. On `tier:100k` that is 859 file parses (2,508 kB) plus one
/// entry per body the item pass re-reads through the `syn` fallback (262 B each) —
/// retained forever, at the peak.
///
/// The truncation drops every entry but the dummy, so **spans taken before it
/// become unreadable**: calling `start()`/`end()` on one afterwards panics in
/// `SourceMap::find`. The contract is therefore that this is called only when every
/// span the front end still holds has already been converted to a [`Span`] of this
/// crate's own — which every parse does before it returns, and which nothing in
/// expansion or lowering reverses. `drop_tokens` is the boundary where the last
/// proc-macro2 token stream of the parse goes, and the item pass is a sequence of
/// parse-and-rebase steps, so both are safe points.
pub fn release_parsed_spans() {
    proc_macro2::extra::invalidate_current_thread_spans();
}

pub fn drop_tokens(items: &mut [ItemTree]) {
    for item in items.iter_mut() {
        item.tokens = None;
        match &mut item.data {
            ItemData::Mod(tree) => {
                if let Some(inner) = &mut tree.items {
                    drop_tokens(inner);
                }
            }
            // An `impl` block's invocations are token streams for the same
            // reason an item-level call is: a matcher reads them, and nothing
            // the expansion pass leaves behind does.
            ItemData::Impl(tree) => {
                for invocation in &mut tree.macro_items {
                    invocation.tokens = proc_macro2::TokenStream::new();
                }
            }
            _ => {}
        }
    }
}

/// Inline bytes of the token streams this item list still holds: the whole crate's
/// source, kept as token trees.
///
/// Every item parsed from a file keeps its own `to_token_stream()`, because a
/// `macro_rules!` matcher reads token trees and nothing reads source text. That is
/// a second copy of the crate — one token tree per token, each of them wider than
/// the token it spells — held from the parse until the item list is dropped. This
/// prices it on the same basis as [`body_bytes`]: one `size_of` per token tree and
/// per group, with the payload a `Literal` or an `Ident` owns left out, so it is a
/// **lower bound**.
pub fn token_bytes(items: &[ItemTree]) -> u64 {
    let mut total = 0;
    for item in items {
        if let Some(tokens) = &item.tokens { total += stream_bytes(tokens); }
        match &item.data {
            ItemData::Mod(tree) => {
                if let Some(inner) = &tree.items {
                    total += token_bytes(inner);
                }
            }
            ItemData::Impl(tree) => {
                for invocation in &tree.macro_items {
                    total += stream_bytes(&invocation.tokens);
                }
            }
            _ => {}
        }
    }
    total
}

fn stream_bytes(stream: &proc_macro2::TokenStream) -> u64 {
    let mut total = 0;
    for tree in stream.clone() {
        total += std::mem::size_of::<proc_macro2::TokenTree>() as u64;
        if let proc_macro2::TokenTree::Group(group) = tree {
            // The group's own vector of inner streams is a heap allocation this
            // walk does not follow; the trees inside it are counted.
            total += stream_bytes(&group.stream());
        }
    }
    total
}

/// Capacity bytes of every statement tree this item list still holds, bodies in
/// inline modules included.
///
/// This is the row that says whether the parsed tree is still resident: lowering
/// is what turns these trees into the body table, so a run that copies them and
/// keeps the originals holds this twice, and a run that moves them holds it once
/// until each body is checked. A module-level `const`'s initialiser is an
/// expression, not a body, and is left out rather than priced by a subtler rule.
pub fn body_bytes(items: &[ItemTree]) -> u64 {
    let mut total = 0;
    for item in items {
        match &item.data {
            ItemData::Fn(f) => total += f.body.capacity_bytes(),
            ItemData::Impl(tree) => {
                for method in &tree.methods {
                    total += method.body.capacity_bytes();
                }
            }
            ItemData::Trait(tree) => {
                for method in &tree.methods {
                    total += method.f.body.capacity_bytes();
                }
            }
            ItemData::Mod(tree) => {
                if let Some(inner) = &tree.items {
                    total += body_bytes(inner);
                }
            }
            _ => {}
        }
    }
    total
}

/// One statement of a body, before expansion.
#[derive(Clone, Debug)]
pub struct StmtTree {
    pub span: Span,
    pub form: StmtForm,
}

#[derive(Clone, Debug)]
pub enum StmtForm {
    /// `let [mut] name [: ty] [= init];`. `init` is `None` for `let x;`, whose
    /// value an assignment in a later statement supplies.
    Let(Box<LetStmt>),
    /// A `let` whose binding is a pattern rather than one name: `let [a, b] = …;`,
    /// or a refutable one with an `else` clause (`let Some(x) = … else { … };`).
    /// The checker decides which of those it is: a pattern that does not cover
    /// every value without an `else` is rustc's `E0005` rather than this layer's
    /// refusal.
    LetPat(Box<LetPatStmt>),
    /// A `use` written inside a block, flattened to one leaf per path it brings
    /// in. Its names belong to the block, not to the module: rustc hoists them to
    /// the whole block, and they go out of scope with it.
    Use(Vec<UseLeaf>),
    /// An expression in statement position.
    Expr(ExprTree),
    /// An item declared inside a block (`enum WordMode { … }` in a function
    /// body): the definition the driver hoists to the enclosing module, so the
    /// name resolves there and this statement itself computes nothing. A hoist
    /// that missed one leaves its uses unresolved rather than silently accepted.
    Item(Box<ItemTree>),
    /// A statement this front end will not lower yet, named so the refusal says
    /// which one (`"a nested item"`, `"a `let`-`else` binding"`, …).
    Unsupported(String),
}

/// [`StmtForm::Let`]: `let [mut] name [: ty] [= init];`.
#[derive(Clone, Debug)]
pub struct LetStmt {
    pub name: String,
    pub name_span: Span,
    pub mutable: bool,
    pub ty: Option<TySrc>,
    pub init: Option<ExprTree>,
    pub is_const: bool,
}

/// [`StmtForm::LetPat`]: a `let` whose binding is a pattern rather than one name.
#[derive(Clone, Debug)]
pub struct LetPatStmt {
    pub pattern: PatTree,
    /// A written type, which is the pattern's type as much as the initialiser's:
    /// `let None: Option<u8> = a;` is a pattern over `Option<u8>` whatever `a`
    /// happens to be, and rustc reads it that way (`E0005` here, `E0308` when the
    /// type is not the constructor's).
    pub ty: Option<TySrc>,
    pub init: ExprTree,
    pub otherwise: Option<ExprTree>,
}

/// One expression, with the span of the source it came from.
#[derive(Clone, Debug)]
pub struct ExprTree {
    pub span: Span,
    pub kind: ExprKind,
}

/// An integer literal's value, as two 64-bit words.
///
/// An inline `i128` aligns to 16 bytes, and an enum is as wide as its widest
/// variant: one `i128` variant made every expression node 160 B and every
/// statement node 496 B, of which the literal is 16 B once per literal. Two
/// words hold the same value at 8-byte alignment, so the whole node fits in
/// the pointer width it shares with every other variant.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct IntValue {
    hi: u64,
    lo: u64,
}

impl IntValue {
    pub const fn from_i128(value: i128) -> IntValue {
        let bits = value as u128;
        IntValue { hi: (bits >> 64) as u64, lo: bits as u64 }
    }

    pub const fn get(self) -> i128 {
        (((self.hi as u128) << 64) | self.lo as u128) as i128
    }
}

impl std::fmt::Debug for IntValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(self, f)
    }
}

impl std::fmt::Display for IntValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.get())
    }
}

impl From<i128> for IntValue {
    fn from(value: i128) -> IntValue {
        IntValue::from_i128(value)
    }
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    Int { value: IntValue, suffix: Option<IntTy> },
    Float { value: f64, suffix: Option<FloatTy> },
    Bool(bool),
    /// `'a'`, `'\u{80}'`: a Unicode scalar value as its own type.
    Char(u32),
    /// A string literal `"…"`. Its type is `&str`, which this build carries as a
    /// pointer and a length: the same two words a slice is, read as text. It is
    /// what a path argument and a file's contents are read back as, what a
    /// formatter writes, and the one place a `str` meets source. A byte-string
    /// literal is still refused by name.
    Str(String),
    /// A byte-string literal `b"…"`. Its type is `&[u8; N]`, exactly as rustc's:
    /// the bytes are the array's, and the value is a reference to it.
    ByteStr(Vec<u8>),
    /// `()`: the unit value. The same value an empty block evaluates to, written
    /// out so that `Ok(())` and a unit-typed argument are source this parser can
    /// read rather than a tuple it refuses.
    Unit,
    /// A path: a local (`x`), an item (`helper`, `Point::new`), or a unit struct
    /// or variant (`Point`, `Color::Red`). One segment is a bare name; two are
    /// `Type::item`, which is the only qualified form this layer has. A turbofish
    /// on the last segment (`helper::<u8>`) is the instantiation the path names,
    /// which in a value position is one function item's address.
    Path(Box<PathExpr>),
    /// `<T as Trait>::N`: an associated constant named through the trait that
    /// declares it, which is how a crate reads a constant a generic bound
    /// promises (`const M: usize = <u64 as Integer>::MAX_STR_LEN;`).
    QualifiedPath(Box<QualifiedPathExpr>),
    Unary(UnOp, Box<ExprTree>),
    Binary(BinOp, Box<ExprTree>, Box<ExprTree>),
    /// `f(args)`, and `f::<T>(args)` when the caller names the type arguments
    /// itself. `type_args` is what the turbofish wrote: a crate that needs one
    /// specific instantiation of a generic it cannot infer from the arguments —
    /// `size_of::<[u8; 24]>()`, `f::<u8>()` — has no other way to say so.
    Call(Box<CallExpr>),
    /// `(self.call)(args)`: a call whose callee is a value rather than a name — a
    /// field, an index, a dereference, a parenthesised expression. The callee is
    /// read as an ordinary expression and the call happens at the signature the
    /// value has: a function pointer, a function item or a closure.
    CallValue(Box<CallValueExpr>),
    /// `base.field`. `base` may be a field access itself: `p.inner.x` reads the
    /// inner struct by value first, which is what this build's copy semantics say.
    Field(Box<FieldExpr>),
    /// `Point { x: 1, y: 2 }`, `Color::Rgb { r: 1, g: 2, b: 3 }`.
    StructLit(Box<StructLitExpr>),
    /// `&place` / `&mut place`. The operand must be a place; a borrow of a
    /// temporary is refused by name rather than given a lifetime it does not have.
    Ref { mutable: bool, inner: Box<ExprTree> },
    /// `ptr::addr_of!(place)` / `addr_of_mut!(place)`: the address of a place as
    /// a raw pointer of the pointee's own type. It is its own shape rather than a
    /// `Ref` under a cast because the whole point of rustc's macro is that no
    /// reference is formed — a place that may be unaligned or uninitialised can
    /// still have its address taken — and because its type cannot be written: the
    /// macro has no turbofish, so the pointer's pointee is whatever the place's
    /// type is.
    AddrOfRaw { mutable: bool, inner: Box<ExprTree> },
    /// `[a, b, c]`: every element written out.
    Array { elements: Vec<ExprTree> },
    /// `(a, b, c)`: a tuple value. `()` is [`ExprKind::Unit`], not an empty tuple.
    Tuple(Vec<ExprTree>),
    /// `[value; len]`: one value repeated. `len_span` is where the refusal names
    /// a length this build cannot fold.
    Repeat { value: Box<ExprTree>, len: Box<ExprTree>, len_span: Span },
    /// `vec![a, b, c]` / `vec![x; n]`: a vector literal. `repeat` is the count
    /// for the semicolon form; `elements` holds the one value then.
    VecLit { elements: Vec<ExprTree>, repeat: Option<Box<ExprTree>> },
    /// `base[index]`. The index is an integer expression or a range, and which
    /// of the two it is decides whether the result is an element or a subslice.
    Index { base: Box<ExprTree>, index: Box<ExprTree> },
    /// `base[index] = value`: a write through an index, which is the shape a
    /// buffer is filled in.
    IndexAssign { base: Box<ExprTree>, index: Box<ExprTree>, value: Box<ExprTree> },
    /// `*p = value`: a write through a raw pointer or a `&mut` this build cannot
    /// name as a place. The checker refuses it when what it writes through is not
    /// an address.
    DerefAssign { place: Box<ExprTree>, value: Box<ExprTree> },
    /// `base.field = value` where the base is a value rather than a named place:
    /// a call returning `&mut T` (`last_mut().unwrap().arguments = …`) or a
    /// temporary whose field a store writes and discards.
    FieldAssign(Box<FieldAssignExpr>),
    /// `unsafe { … }`. It is a scope and nothing else: the checker stops policing
    /// raw-pointer reads and writes inside it, and the block's value is its
    /// body's.
    Unsafe(Box<ExprTree>),
    /// `value as T`. The checker only admits the conversions it lowers: between
    /// numbers, from a number to a pointer, from a pointer to a number, and
    /// between pointers.
    Cast(Box<CastExpr>),
    /// `a..b`, `a..=b`, `a..`, `..b`, `..`. A range is not a value here: it is
    /// read where it means something, by a `for` loop or an index.
    Range { start: Option<Box<ExprTree>>, end: Option<Box<ExprTree>>, inclusive: bool },
    /// `for pattern in iter { body }`. The pattern is a binding `i`/`mut i`, or
    /// `_` for an element the body ignores — or, over a `HashMap`, the pair
    /// `(k, v)` both bindings of which are simple names.
    For(Box<ForExpr>),
    /// `receiver.name(args…)`, and `receiver.name::<T>(args…)` when the turbofish
    /// names the method's own parameters.
    MethodCall(Box<MethodCallExpr>),
    /// `|x: i64| x + 1`, `move || n`. `by_move` is the `move` keyword: the
    /// captures are then moved into the environment instead of borrowed for it.
    Closure(Box<ClosureExpr>),
    /// `match scrutinee { pattern => body, … }`.
    Match(Box<MatchExpr>),
    /// `cond { then } else { … }`. An `else if` is an `If` in the `otherwise`
    /// slot; a block is a `Block`.
    If(Box<IfExpr>),
    While(Box<WhileExpr>),
    Loop(Box<LoopExpr>),
    Block(Box<BodyTree>),
    Return(Option<Box<ExprTree>>),
    /// `break` / `break 'a`: the label names the loop it leaves, and dropping it
    /// would leave the innermost one instead — a different program that still
    /// compiles, which is why the name is carried rather than folded away.
    Break { label: Option<String> },
    Continue { label: Option<String> },
    /// `operand?`: unwrap a `Result<T, E>`, returning its `Err` from the enclosing
    /// body when it is one. This build has no `From` conversion, so the error type
    /// must be the enclosing body's own.
    Try(Box<ExprTree>),
    /// `place = value`. A place is a local with a chain of field projections;
    /// `*p = …` needs a dereference this layer does not write, and is refused at
    /// the parser.
    Assign(Box<AssignExpr>),
    /// `_ = value`: evaluate and discard, as `let _ = value` does.
    Discard(Box<ExprTree>),
    /// A macro invocation as written, with its tokens parsed as far as they can
    /// be: a leading string literal is the format, the rest are arguments.
    ///
    /// `leading_colon` is carried because `::println!` is a different path from
    /// `println!`: keeping only the segments made the two one path, and the
    /// absolute one compiled where rustc says E0433.
    Macro(Box<MacroExpr>),
    /// A formatting macro after expansion: where it writes, and the literal text
    /// and checked arguments, in order.
    Fmt(Box<FmtExpr>),
    /// A panic after expansion: `panic!("…")`, and the failing branch of an
    /// `assert!`/`assert_eq!`/`debug_assert*`. The program writes the message to
    /// stderr, unwinds through the frames' drop glue and ends with rustc's panic
    /// status (101). The message here is static text — a panic format with
    /// arguments is a different node — so this one carries no pieces.
    Panic { message: String },
    /// An expression this compiler does not implement, named.
    Unsupported(String),
    /// `=` whose left side is not a place (`1 = 2`, `f() = x`). Kept as its own
    /// shape rather than a named refusal so the checker can report rustc's own
    /// `E0070` for it.
    NotAValue,
}

// The payloads of the shapes whose fields do not fit in one expression node's
// remaining bytes. Each is reached through a `Box` in [`ExprKind`] for the reason
// [`IntValue`] exists: an enum is as wide as its widest variant, so a `Vec`, a
// `String` or a body kept inline in one shape is paid for by every node of every
// other shape. The shapes themselves are unchanged — a box is where the payload
// lives, not what it means — and `size_of::<ExprTree>()` is pinned by a test in
// `census.rs`.

/// [`ExprKind::Path`]: the segments of a path, the span the whole path covers,
/// and — for `f::<T>` in value position — the type arguments its last segment
/// was written with.
#[derive(Clone, Debug)]
pub struct PathExpr {
    pub segments: Vec<String>,
    /// The turbofish's types: `object_drop::<BoxedError>` is the instantiation
    /// this path stands for, and one address per instantiation is what a value
    /// position needs. Empty for a path written with no type arguments.
    pub type_args: Vec<TySrc>,
    /// Arguments written on a type segment before the last slot — `Punctuated::<
    /// Self, Token![,]>::parse_terminated`. They instantiate the qualifier the
    /// associated item is read from.
    pub qualifier_type_args: Vec<TySrc>,
    pub span: Span,
}

/// [`ExprKind::QualifiedPath`]: `<T as Trait>::N`, or with a tail —
/// `<<V as Vector>::Eq as CmpEq>::Mask::first_offset`.
///
/// `trait_path` fixes the *first* item, which is the associated type the rest of
/// the path walks through: `<T as Trait>::Mask::first_offset` reads `Mask` through
/// `Trait` and then `first_offset` on whatever type `Mask` settled to. Every item
/// but the last names an associated type; the last is the constant or function the
/// expression reads.
#[derive(Clone, Debug)]
pub struct QualifiedPathExpr {
    pub self_ty: TySrc,
    pub trait_path: Vec<String>,
    pub items: Vec<String>,
    pub span: Span,
}

/// `base.field = value` where the base is a value rather than a named place, so
/// the write goes through a statement temporary or a reference it returned.
#[derive(Clone, Debug)]
pub struct FieldAssignExpr {
    pub base: Box<ExprTree>,
    pub field: FieldName,
    pub field_span: Span,
    pub value: Box<ExprTree>,
}

/// [`ExprKind::Call`]: `f(args)`, and `f::<T>(args)` when the caller names the
/// type arguments itself.
#[derive(Clone, Debug)]
pub struct CallExpr {
    pub callee: Vec<String>,
    pub callee_span: Span,
    pub type_args: Vec<TySrc>,
    pub args: Vec<ExprTree>,
}

/// [`ExprKind::CallValue`]: `(base.field)(args)`, a call through a value.
#[derive(Clone, Debug)]
pub struct CallValueExpr {
    pub callee: Box<ExprTree>,
    pub args: Vec<ExprTree>,
}

/// [`ExprKind::Field`]: `base.field`.
#[derive(Clone, Debug)]
pub struct FieldExpr {
    pub base: Box<ExprTree>,
    pub field: FieldName,
    pub field_span: Span,
}

/// [`ExprKind::StructLit`]: `Point { x: 1, y: 2 }`.
#[derive(Clone, Debug)]
pub struct StructLitExpr {
    pub path: Vec<String>,
    pub path_span: Span,
    /// The type arguments a turbofish writes on the template:
    /// `Wrap::<i64> { v: 0 }` names one instantiation rather than one the
    /// fields and the expected type have to settle between them.
    pub type_args: Vec<TySrc>,
    pub fields: Vec<(FieldName, ExprTree, Span)>,
    /// The base of a functional update: `S { a: 1, ..base }`. It is evaluated
    /// after every field the literal writes, and every field the literal leaves
    /// out is taken from it, which is what `..` means.
    pub rest: Option<Box<ExprTree>>,
}

/// [`ExprKind::Cast`]: `value as T`.
#[derive(Clone, Debug)]
pub struct CastExpr {
    pub value: Box<ExprTree>,
    pub ty: TySrc,
}

/// [`ExprKind::For`]: `for pattern in iter { body }`.
#[derive(Clone, Debug)]
pub struct ForExpr {
    /// The loop's label, `for`'s name without its quote: `'a: for … in …`.
    pub label: Option<String>,
    /// The head: a pattern, exactly as `match`'s arms take one. `for &b in
    /// bytes` destructures the reference and `for (i, &b) in it` takes the pair
    /// apart, so the head is a [`PatTree`] and the checker's binder is what
    /// lowers it; the loop surfaces that bind a bare name read one out of it.
    pub head: PatTree,
    pub iter: Box<ExprTree>,
    pub body: BodyTree,
}

/// [`ExprKind::MethodCall`]: `receiver.name(args…)`.
#[derive(Clone, Debug)]
pub struct MethodCallExpr {
    pub receiver: Box<ExprTree>,
    pub name: String,
    pub name_span: Span,
    pub type_args: Vec<TySrc>,
    pub args: Vec<ExprTree>,
}

/// [`ExprKind::Closure`]: `|x: i64| x + 1`, `move || n`.
#[derive(Clone, Debug)]
pub struct ClosureExpr {
    pub params: Vec<ClosureParamTree>,
    pub body: Box<ExprTree>,
    pub by_move: bool,
    pub ret: Option<TySrc>,
}

/// [`ExprKind::Match`]: `match scrutinee { pattern => body, … }`.
#[derive(Clone, Debug)]
pub struct MatchExpr {
    pub scrutinee: Box<ExprTree>,
    pub arms: Vec<ArmTree>,
    /// Whether this `match` is the arm a `for` head was desugared into. rustc
    /// asks the same question of both — does the pattern cover every value the
    /// scrutinee can be — but names the answer differently: a `for` binding
    /// that leaves a value out is `E0005` ("refutable pattern in `for` loop
    /// binding"), never the `E0004` an exhaustive `match` earns. Only the
    /// desugaring in the checker sets it; every `match` a program writes is
    /// `false`.
    pub for_head: bool,
}

/// [`ExprKind::If`]: `cond { then } else { … }`.
#[derive(Clone, Debug)]
pub struct IfExpr {
    pub cond: Box<ExprTree>,
    pub then: BodyTree,
    pub otherwise: Option<Box<ExprTree>>,
}

/// [`ExprKind::While`]: `while cond { body }`.
#[derive(Clone, Debug)]
pub struct WhileExpr {
    /// The loop's label, if it has one.
    pub label: Option<String>,
    pub cond: Box<ExprTree>,
    pub body: BodyTree,
}

/// [`ExprKind::Loop`]: `loop { body }`.
#[derive(Clone, Debug)]
pub struct LoopExpr {
    /// The loop's label, if it has one.
    pub label: Option<String>,
    pub body: BodyTree,
}

/// [`ExprKind::Assign`]: `place = value`.
#[derive(Clone, Debug)]
pub struct AssignExpr {
    pub place: PlaceTree,
    /// The operator a compound assignment wrote (`+=` is `Add`), when the source
    /// wrote one. `value` is the desugared `place op rhs` either way, because that
    /// is the program's meaning for every type whose operator is built in; the
    /// operator is carried so the checker can call `AddAssign::add_assign(&mut
    /// place, rhs)` for a type whose impl the crate wrote, which is rustc's rule
    /// and takes a place rather than a value.
    pub compound: Option<BinOp>,
    pub value: Box<ExprTree>,
}

/// The invocation's tokens, with every token's span brought to the call site.
///
/// A retained stream is read back as tokens — a `macro_rules!` matcher matches
/// token trees and a fold reads the text a literal spells — and a token's span is
/// `proc_macro2`'s, held in a source map that grows with every parse on the
/// thread. Such a span therefore names an offset in whatever was parsed before
/// this file, and it moves when the same file is parsed twice: the same literal
/// reads `bytes(34..44)` in one reading of a file and `bytes(81..91)` in the next.
///
/// Nothing this build reports comes from those spans. The invocation is placed by
/// the expression's own [`Span`], which the reader above converted, so the stream
/// keeps its text and loses a position it cannot carry honestly — the same rule
/// [`OffsetLines::span_of`] applies to a span it cannot map.
#[cfg(feature = "syn-frontend")]
fn retained(tokens: proc_macro2::TokenStream) -> proc_macro2::TokenStream {
    tokens.into_iter().map(retained_tree).collect()
}

#[cfg(feature = "syn-frontend")]
fn retained_tree(mut tree: proc_macro2::TokenTree) -> proc_macro2::TokenTree {
    if let proc_macro2::TokenTree::Group(group) = &tree {
        let mut inner = proc_macro2::Group::new(group.delimiter(), retained(group.stream()));
        inner.set_span(proc_macro2::Span::call_site());
        tree = proc_macro2::TokenTree::Group(inner);
    }
    tree.set_span(proc_macro2::Span::call_site());
    tree
}

/// [`ExprKind::Macro`]: a macro invocation as written, with its tokens parsed as
/// far as they can be.
#[derive(Clone, Debug)]
pub struct MacroExpr {
    pub path: Vec<String>,
    pub leading_colon: bool,
    pub format: Option<String>,
    /// The leading expression of a writer macro: `write!(f, "…")` carries `f`
    /// here, because the string after it is the format and the two are not
    /// interchangeable.
    pub first: Option<Box<ExprTree>>,
    pub args: Vec<ExprTree>,
    /// The invocation's own tokens, kept because a `macro_rules!` matcher matches
    /// token trees and the parsed arguments cannot stand in for them:
    /// `my_macro!(a b)` has no expression list at all.
    pub tokens: TokenStream,
    /// Why the arguments are not a comma-separated list of expressions, when they
    /// are not: `println!` is the one macro here whose grammar this front end
    /// reads, and it says so with this text.
    pub arguments_error: Option<String>,
    /// Whether these tokens were parsed out of a `macro_rules!` expansion. An
    /// inline format argument in them is written in the transcriber, where rustc's
    /// hygiene puts it in the macro's own syntax context, invisible to the
    /// caller's locals; this build has no contexts, so it refuses that shape
    /// instead of resolving a name rustc would not.
    pub from_expansion: bool,
    /// Whether the invocation was written with braces. In a block tail a
    /// brace-delimited macro is rustc's statement-position spelling and may
    /// expand to items/statements ending in an expression.
    pub brace_delimited: bool,
}

/// [`ExprKind::Fmt`]: a formatting macro after expansion, where it writes and the
/// literal text and checked arguments in order.
#[derive(Clone, Debug)]
pub struct FmtExpr {
    pub target: FmtTarget,
    pub pieces: Vec<FmtPiece>,
    /// One spec per [`FmtPiece::Arg`], in the order the placeholders appear: what
    /// each placeholder asked for beyond `Display`, as the runtime's leaves read
    /// it. A spec reaches no leaf yet — the phases that lay the record and call
    /// it are still landing — so this is the whole of what the front end decides,
    /// and a phase that reads it must not re-parse the format string.
    pub specs: Vec<FmtSpec>,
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
    /// `format_args!`: the same buffer, wrapped as `core::fmt::Arguments` — with
    /// the one fact the buffer does not carry, whether a `Display` impl answered
    /// `Err` while it was being filled, which `fmt::write` answers as its
    /// `Result`.
    Args,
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

/// One placeholder's format spec — `{:>8}`, `{:#04x}`, `{:.2}` — as the runtime's
/// `busty_spec` record reads it.
///
/// The record is twelve `int32_t`s laid side by side in this order: `width,
/// precision, fill, align, sign, alt, zero, radix, upper, exp, debug, bits`
/// (`compiler/crates/busty-driver/src/std_runtime.c`). This type carries the
/// eleven a format string can name, and [`FmtSpec::record`] lays them out in that
/// order. `bits` is the twelfth and is not here: it is the value's own width
/// (`8`, `16`, `32`, `64`, or `0` for an `i64`), which the checker knows by type
/// and a format string cannot say. The runtime reads it as
/// `bits > 0 && bits < 64 ? bits : 64`, so `0` and `64` are the same request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FmtSpec {
    /// What the placeholder asked the value to render as: the type character of a
    /// spec, or `Display` when it wrote none.
    pub kind: FmtKind,
    /// The field width in columns, or `-1` when the spec named none.
    pub width: i32,
    /// The precision, or `-1` when the spec named none. For an integer this
    /// counts digits rather than decimals and the runtime ignores it, as `rustc`
    /// does.
    pub precision: i32,
    /// The pad byte: `b' '` unless the spec wrote a fill character.
    pub fill: u8,
    /// Which side the padding goes on, when the spec named one.
    pub align: FmtAlign,
    /// `+` where a sign would be, when the spec named one. The record's alphabet
    /// has a space there too, and [`FmtSign::Space`] records it, but no spec
    /// produces one: trailing spaces are trimmed and a space before anything else
    /// is not a spec.
    pub sign: FmtSign,
    /// The `#` flag: `0x`/`0o`/`0b` before a radix other than ten.
    pub alt: bool,
    /// The `0` flag: sign-aware zero padding, which outranks an explicit
    /// alignment for a number.
    pub zero: bool,
    /// `10`, or `16`/`8`/`2` when the spec named `x`/`X`/`o`/`b`.
    pub radix: u32,
    /// The digits above nine and an exponent letter in upper case (`X`, `E`).
    pub upper: bool,
    /// Exponent form for a float (`e`/`E`).
    pub exp: bool,
    /// The `?` rendering.
    pub debug: bool,
}

impl FmtSpec {
    /// The twelve `int32_t`s of the runtime's `busty_spec` record, in the order it
    /// reads them, at the width `bits` names — the value's own, which is the
    /// caller's to supply, with `0` and `64` both meaning an `i64`.
    pub fn record(&self, bits: u8) -> [i32; 12] {
        [
            self.width,
            self.precision,
            i32::from(self.fill),
            self.align.code(),
            self.sign.code(),
            i32::from(self.alt),
            i32::from(self.zero),
            self.radix as i32,
            i32::from(self.upper),
            i32::from(self.exp),
            i32::from(self.debug),
            i32::from(bits),
        ]
    }

    /// Whether the spec asks for nothing beyond `{}` or `{:?}`: the shapes this
    /// build printed before it could read a spec, plus the empty `{:}`, which
    /// names nothing at all. The checker asks this to refuse a spec it reads but
    /// cannot print yet, so the two agree on which specs are printable.
    /// Whether the spec's only flag is `#`: `{:#}` or `{:#?}`, the alternate form
    /// of a rendering this build already has. It prints the same value as
    /// `{}`/`{:?}` at the shape the flag selects — a container breaks its elements
    /// onto indented lines — so nothing about it is refused and nothing about it
    /// is a width to pad at.
    pub fn is_alt_only(&self) -> bool {
        self.width == -1
            && self.precision == -1
            && self.fill == b' '
            && self.align == FmtAlign::None
            && self.sign == FmtSign::None
            && self.alt
            && !self.zero
            && self.radix == 10
            && !self.upper
            && !self.exp
    }

    #[cfg(feature = "syn-frontend")]
    pub fn is_plain(&self) -> bool {
        self.width == -1
            && self.precision == -1
            && self.fill == b' '
            && self.align == FmtAlign::None
            && self.sign == FmtSign::None
            && !self.alt
            && !self.zero
            && self.radix == 10
            && !self.upper
            && !self.exp
    }
}

/// A spec's type character: which rendering of the value the placeholder asked
/// for. `{}` and `{:?}` are the two this build printed first; the rest are the
/// radix, exponent and debug forms `rustc` spells in the same slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FmtKind {
    /// No type character, or the empty one: the value's `Display`.
    Display,
    /// `?`.
    Debug,
    /// `x`, and `x?` for the same digits under `Debug`.
    LowerHex,
    /// `X`, and `X?` for the same digits under `Debug`.
    UpperHex,
    /// `o`.
    Octal,
    /// `b`.
    Binary,
    /// `e`.
    LowerExp,
    /// `E`.
    UpperExp,
}

/// Where a spec puts the padding. `None` is a spec that named no alignment, and
/// the runtime then picks the type's own default: right for a number, left for a
/// string or a `bool`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FmtAlign {
    #[default]
    None,
    /// `<`.
    Left,
    /// `>`.
    Right,
    /// `^`, which splits the padding with the smaller half on the left.
    Center,
}

impl FmtAlign {
    fn code(self) -> i32 {
        match self {
            FmtAlign::None => 0,
            FmtAlign::Left => 1,
            FmtAlign::Right => 2,
            FmtAlign::Center => 3,
        }
    }
}

/// The sign a spec asked for where a number would write a `-`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FmtSign {
    /// No sign flag, or `-`, which prints nothing extra: a negative value's own
    /// `-` is written either way.
    #[default]
    None,
    /// `+`: a plus on a non-negative value.
    Plus,
    /// A space, which the record's fourth field holds as `2`. No spec produces it:
    /// a lone space is trimmed to nothing and a space before anything else is not a
    /// spec, so the grammar here never sets it. It stays for the record's sake, and
    /// because `rustc` prints nothing where a space was written.
    Space,
}

impl FmtSign {
    fn code(self) -> i32 {
        match self {
            FmtSign::None => 0,
            FmtSign::Plus => 1,
            FmtSign::Space => 2,
        }
    }
}

impl Default for FmtSpec {
    /// The spec of a placeholder that named none: no width, no precision, a space
    /// fill, no flags, radix ten.
    fn default() -> Self {
        FmtSpec {
            kind: FmtKind::Display,
            width: -1,
            precision: -1,
            fill: b' ',
            align: FmtAlign::None,
            sign: FmtSign::None,
            alt: false,
            zero: false,
            radix: 10,
            upper: false,
            exp: false,
            debug: false,
        }
    }
}

/// One assignable place: a local, then zero or more field projections.
#[derive(Clone, Debug)]
pub struct PlaceTree {
    pub base: String,
    pub base_span: Span,
    /// Written type arguments on the base: `f::<u8> = 4`. A place is storage and
    /// an instantiation of a function is not, so the door that writes refuses
    /// them, with rustc's `E0109`. The tree keeps them rather than dropping them
    /// at the name, which is what let the write door accept the program.
    pub type_args: Vec<TySrc>,
    /// Leading `*`s: `*b = v` writes the value `b` points at, and `(*b).x` its
    /// field. A box and a reference both dereference this way.
    pub derefs: u32,
    pub fields: Vec<FieldName>,
    pub span: Span,
}

/// The name a `rest @ ..` binds: the subslice the elided elements are, with the
/// written `mut` and where it is written.
#[derive(Clone, Debug)]
pub struct SliceRest {
    pub name: String,
    pub mutable: bool,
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
    /// A name, and how it is bound: `x` takes the value, `mut x` takes it into a
    /// mutable binding, `ref x` borrows the place it is matched against, and
    /// `ref mut x` borrows it mutably. `by_ref` carries the last two — `Some(false)`
    /// for `ref x`, `Some(true)` for `ref mut x` — and `mutable` is the binding's
    /// own mutability, which `ref mut x`'s reference does not give it.
    Binding { name: String, mutable: bool, by_ref: Option<bool>, span: Span },
    /// `name @ P`: the whole value is bound to `name` and the same value is
    /// matched against `P` — `ch @ ('\n' | '\r')`, `p @ (a, b)`. The sub-pattern
    /// is a pattern like any other and is parsed by the same path, so a
    /// parenthesised, or-pattern, tuple or range sub-pattern all arrive here as
    /// themselves rather than as a case of their own.
    At { name: String, mutable: bool, by_ref: Option<bool>, pattern: Box<PatTree>, span: Span },
    /// `0`, `1`, `true`, `false`, `'a'`, `b'a'`, `-1`. Anything else is
    /// [`PatTree::Unsupported`].
    Literal(ExprTree),
    /// `lo ..= hi` / `lo .. hi`: a literal range, both ends as written, and
    /// `lo ..` / `..= hi` / `.. hi`: the open forms, where the end that is absent
    /// is the type's own first or last value. The checker reads a written end as
    /// one scalar each and the test is a pair of comparisons.
    Range { lo: Option<Box<PatTree>>, hi: Option<Box<PatTree>>, inclusive: bool, span: Span },
    /// `E::A(p, q)` / `P(p, q)`: a variant's or tuple struct's fields, in order.
    /// `rest` is where a `..` stands, counted in fields bound before it — the
    /// pattern may leave out a run of fields anywhere, so `P(a, ..)` and
    /// `P(a, .., b)` are the same `rest` shape a slice pattern is.
    Variant { path: Vec<String>, path_span: Span, args: Vec<PatTree>, parens: bool, rest: Option<usize> },
    /// `[a, b]`, `[a, .., b]`, `[]`: a slice or array pattern. `elems` are the
    /// element patterns in source order and `rest` is the index the `..` stands
    /// at, which is the number of elements bound before it.
    Slice { elems: Vec<PatTree>, rest: Option<usize>, bound: Option<SliceRest>, span: Span },
    /// `P { x, y: only, .. }`: a named-field struct or struct-variant pattern.
    /// `as_written` keeps the path's spelling for the diagnostic; `rest` says the
    /// pattern ended with `..`, so the fields it does not name are left alone.
    Struct { path: Vec<String>, path_span: Span, fields: Vec<(String, PatTree)>, rest: bool },
    /// `(a, b)`: a tuple pattern, elements in source order.
    Tuple { elems: Vec<PatTree>, span: Span },
    /// `&P` / `&mut P`: a reference pattern. The value is a reference and `P`
    /// matches what it names, so `Some(&byte)` over an `Option<&u8>` binds the
    /// byte rather than the pointer. `mutable` is the written `mut`, which rustc
    /// requires to agree with the reference it matches.
    Reference { pattern: Box<PatTree>, mutable: bool, span: Span },
    /// `A | B`: the value matches when any alternative does. Every alternative
    /// binds the same names, so an arm's body has one set of bindings. `span`
    /// covers the alternatives, which is where a pattern they disagree about is
    /// reported.
    Or { alternatives: Vec<PatTree>, span: Span },
    /// A pattern this layer does not implement, named, with the span it is at: a
    /// refusal has to point at the pattern a reader can see.
    Unsupported { what: String, span: Span },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UnOp {
    Neg,
    Not,
    /// `*place`: the value the place points at. Over a reference it reads the
    /// pointee, over a raw pointer it is the read an `unsafe` block exists to
    /// permit. The operand must be a place — a box or a reference — which is the
    /// checker's question, not the parser's.
    Deref,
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
    /// `&`: the bitwise and, which every bit-scan a crate writes is made of.
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
}

impl BinOp {
    /// The operator's index in the enum, which is how a flat node stores it.
    ///
    /// The match is exhaustive, so an operator added without a row here is a
    /// compile error rather than a node that decodes as some other operator;
    /// [`BinOp::from_code`] is the other half of the same table.
    pub fn code(self) -> u8 {
        match self {
            BinOp::Add => 0,
            BinOp::Sub => 1,
            BinOp::Mul => 2,
            BinOp::Div => 3,
            BinOp::Rem => 4,
            BinOp::Eq => 5,
            BinOp::Ne => 6,
            BinOp::Lt => 7,
            BinOp::Le => 8,
            BinOp::Gt => 9,
            BinOp::Ge => 10,
            BinOp::And => 11,
            BinOp::Or => 12,
            BinOp::BitAnd => 13,
            BinOp::BitOr => 14,
            BinOp::BitXor => 15,
            BinOp::Shl => 16,
            BinOp::Shr => 17,
        }
    }

    pub fn from_code(code: u8) -> Option<BinOp> {
        Some(match code {
            0 => BinOp::Add,
            1 => BinOp::Sub,
            2 => BinOp::Mul,
            3 => BinOp::Div,
            4 => BinOp::Rem,
            5 => BinOp::Eq,
            6 => BinOp::Ne,
            7 => BinOp::Lt,
            8 => BinOp::Le,
            9 => BinOp::Gt,
            10 => BinOp::Ge,
            11 => BinOp::And,
            12 => BinOp::Or,
            13 => BinOp::BitAnd,
            14 => BinOp::BitOr,
            15 => BinOp::BitXor,
            16 => BinOp::Shl,
            17 => BinOp::Shr,
            _ => return None,
        })
    }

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
            BinOp::BitAnd => "&",
            BinOp::BitOr => "|",
            BinOp::BitXor => "^",
            BinOp::Shl => "<<",
            BinOp::Shr => ">>",
        }
    }

    /// Whether this operator is an arithmetic one, which is what the refusal of a
    /// non-numeric operand is worded around.
    pub fn is_arithmetic(self) -> bool {
        matches!(self, BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem)
    }

    /// Whether this operator combines two integers bit by bit.
    pub fn is_bitwise(self) -> bool {
        matches!(self, BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor)
    }

    /// Whether this operator is a shift, whose count may be a different integer
    /// type than the value it shifts.
    pub fn is_shift(self) -> bool {
        matches!(self, BinOp::Shl | BinOp::Shr)
    }

    /// Whether this operator yields `bool` from two operands of one type.
    pub fn is_comparison(self) -> bool {
        matches!(self, BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge)
    }
}

impl UnOp {
    /// The operator's index, for the flat node's operator slot.
    pub fn code(self) -> u8 {
        match self {
            UnOp::Neg => 0,
            UnOp::Not => 1,
            UnOp::Deref => 2,
        }
    }

    pub fn from_code(code: u8) -> Option<UnOp> {
        Some(match code {
            0 => UnOp::Neg,
            1 => UnOp::Not,
            2 => UnOp::Deref,
            _ => return None,
        })
    }

    pub fn symbol(self) -> &'static str {
        match self {
            UnOp::Neg => "-",
            UnOp::Not => "!",
            UnOp::Deref => "*",
        }
    }
}

pub struct ParsedFile {
    pub file: FileId,
    pub items: Vec<ItemTree>,
    /// The dotted path of every inner attribute (`#![…]`) at the head of the
    /// file, in source order. `#![cfg(…)]` decides which items exist and
    /// `#![no_std]` decides what a path means, so the front end carries the names
    /// rather than counting them and the driver decides one at a time — a count
    /// cannot tell an attribute this build honours from one it must refuse.
    ///
    /// A `doc` attribute is not one of these: `//!` at the top of a file is
    /// documentation to `syn` (`#![doc = "…"]`) and decides nothing.
    pub attrs: Vec<String>,
}

impl Footprint for ParsedFile {
    fn resident_bytes(&self) -> u64 {
        // A token tree is 32 B (measured, `experiments/syn-cost`); the item row is
        // 32 B of span/kind/token-stream header.
        busty_span::vec_capacity_bytes(&self.items)
            + busty_span::vec_capacity_bytes(&self.attrs)
            + self.attrs.iter().map(|path| path.capacity() as u64).sum::<u64>()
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
    /// Expand the file's item-level macro calls in place: each invocation is
    /// replaced by the items its arm wrote, in the module and the position the
    /// program wrote it in. Nested modules are walked, so a macro invoked inside
    /// one produces items inside it.
    ///
    /// A call this engine cannot expand has a coded diagnostic and produces no
    /// items, so lowering never sees a half-expanded invocation; the driver stops
    /// the phase on that diagnostic rather than compiling what the macro did not
    /// finish answering for.
    fn expand_file(&mut self, items: &mut Vec<ItemTree>, diags: &mut Diags);

    /// Expand one body's macro invocations, refusing the ones this engine does not
    /// implement by name. A refusal returns `None`: a body with a macro this
    /// compiler cannot expand must not reach a later phase half-expanded.
    fn expand_body(&mut self, body: &BodyTree, diags: &mut Diags) -> Option<BodyTree>;

    /// Expand the item-position macro invocations inside the `impl` blocks of
    /// these items. The item walk does this for every item it reaches; an item
    /// hoisted out of a body a macro wrote arrives after that walk, and its
    /// block's invocations would otherwise reach lowering unexpanded.
    fn expand_impl_items(&mut self, _items: &mut [ItemTree], _diags: &mut Diags) {}

    /// The same expansion, asked as a question rather than as the phase's own
    /// work: the driver reads a body it is about to hoist items out of, and the
    /// item pass still has to report a refusal in its own words, at the item that
    /// wrote the macro. So a refusal here leaves no trace — the bounds an engine
    /// keeps (`halted`, the expansion counts) are exactly what a refusal spends,
    /// and spending them here would silence the pass that owns the diagnostic.
    /// An engine that keeps no state between calls needs no override.
    fn probe_body(&mut self, body: &BodyTree, diags: &mut Diags) -> Option<BodyTree> {
        self.expand_body(body, diags)
    }

    /// Point the engine at the item whose body it is about to expand: a call in a
    /// body is in the scope the item was written or produced in, and an item a
    /// macro wrote carries that scope from the walk that wrote it.
    fn set_scope(&mut self, scope: Option<MacroScope>);

    /// Name the file `expand_file` is handed. A relative `include!` in it resolves
    /// beside that file, which is rustc's rule, and the crate root is a file like
    /// any other: `[lib] path = "other/lib.rs"` puts it outside `src/`. An engine
    /// that is never told (a unit test's, `default()`) keeps the package-root
    /// search `resolve_include` documents.
    fn set_crate_root(&mut self, _file: Option<&std::path::Path>) {}

    /// Point the engine at the directory the item whose body it is about to expand
    /// was read from, when that is not the directory of the file its span names —
    /// an item spliced out of another file by `include!`, which keeps the
    /// fragment's own relative paths. `None` for an item written in its own file.
    fn set_item_dir(&mut self, _dir: Option<&std::path::Path>) {}

    /// The `#[macro_export]` definitions this crate wrote, by the name a dependent
    /// invokes one by, as the token text of the arms a dependent re-reads.
    ///
    /// This is what the metadata image carries, and it is answered after the whole
    /// walk rather than while an item is visited: a definition written below its
    /// use in the defining file is still one a dependent can invoke, so the image
    /// must not depend on the order the file wrote them in.
    fn exported_macros(&self) -> Vec<(String, String)> {
        Vec::new()
    }

    /// Hand the engine a dependency's exported macros, as the token text its
    /// metadata image carried: `use dep::name;` binds one, and the arms of one of
    /// `dep`'s macros may invoke another of `dep`'s by name, which is the scope
    /// the definition was written in.
    fn import_macros(&mut self, _krate: &str, _macros: &[(String, String)]) {}

    /// Hand the engine the macros a dependency re-exported out of a crate this
    /// build ships, by the path inside that dependency and the shipped macro each
    /// expands as: `__private::format` is `format`. A dependency's own macro body
    /// reaches a path like `::dep::__private::format_args!` — anyhow's `bail!`
    /// writes exactly that — and there is no definition to look up, only a macro
    /// this build already expands by name.
    fn import_macro_reexports(&mut self, _krate: &str, _paths: &[(String, String)]) {}

    /// The id the next file this walk reads is handed. A `mod name;` a macro wrote
    /// names a real file, and the items in it have that file's offsets rather than
    /// the invocation's — one span per item, which is what pairs a body's items with
    /// the body that declared them. The caller owns the source map, so it registers
    /// the text under the id after the walk ([`Expand::read_files`]).
    fn set_file_base(&mut self, _base: Option<u16>) {}

    /// Name the file a `FileId` stands for, so an invocation whose answer is a
    /// source position — `line!()` — can read the file it sits in. An engine
    /// that is never told refuses that invocation by name rather than answering
    /// a position it does not know.
    fn set_file_path(&mut self, _file: busty_span::FileId, _path: &std::path::Path) {}

    /// The files this walk read on its own, in the order their ids were minted:
    /// the name a diagnostic quotes and the text the id stands for.
    fn read_files(&mut self) -> Vec<(String, String, Vec<String>)> {
        Vec::new()
    }
}

/// The v1 front end.
///
/// It carries the crate's `cfg` set, because a `#[cfg]` is decided here: an item
/// whose predicate does not hold does not exist, and dropping it before the item
/// tree is built is what makes an item this build never sees equal to an item the
/// source did not write. Synchronously, `SynFrontend::default()` is the host's
/// target cfgs with no `--cfg` flags, which is what a test that parses one snippet
/// wants.
#[cfg(feature = "syn-frontend")]
pub struct SynFrontend {
    pub cfg: CfgSet,
}

#[cfg(feature = "syn-frontend")]
impl Default for SynFrontend {
    fn default() -> SynFrontend {
        SynFrontend { cfg: CfgSet::host() }
    }
}

#[cfg(feature = "syn-frontend")]
impl SynFrontend {
    /// A front end whose cfg table is exactly the lines it is handed:
    /// `--print cfg`'s list for the crate being built. No host table is prepended,
    /// because the list is the whole answer — a `-C debug-assertions=off` build has
    /// removed a key from it, and re-adding the host's would put it back.
    pub fn from_lines(lines: &[String]) -> SynFrontend {
        SynFrontend { cfg: CfgSet::new(lines) }
    }

    /// A front end for a crate built with these `--cfg` values on this host.
    pub fn new(specs: &[String]) -> SynFrontend {
        SynFrontend { cfg: CfgSet::for_target(specs) }
    }

    /// The source, item by item.
    ///
    /// The source is cut at its top-level items (see [`split_pieces`]) and each
    /// piece is parsed on its own, so the `syn` tree of one item is converted into
    /// the store and dropped before the next is parsed. A `mod` is a container:
    /// its own shell is parsed and its items are parsed in turn, so a prelude that
    /// is one `pub mod core { … }` costs its widest leaf item and not the whole
    /// module. The parse's transient peak is then a leaf's tree rather than every
    /// item's at once.
    ///
    /// `None` means this source is not one to cut up: a shape the split does not
    /// read, a piece `syn` rejects, or an unreadable header. The caller then
    /// parses the file whole. Nothing is reported from here, so a file that fails
    /// is diagnosed by the whole-file path and its message cannot drift.
    ///
    /// A source holding a macro is cut up like any other. It used to be the one
    /// shape refused here, because a macro's tokens are read back after the parse
    /// and were said to carry the piece's positions rather than the file's. Neither
    /// half of that holds now: an invocation's stream is stamped at the call site
    /// ([`retained`]) and an item's own stream is matched as token trees, never read
    /// as source text. `tests/piece_parse_diff.rs` pins the tree and the spans of
    /// every shipped source both ways, and the corpus's macro cases are where that
    /// claim would fail first.
    fn parse_pieces(&self, file: FileId, src: &str) -> Option<ParsedFile> {
        let end = src.len() as u32;
        let (header, pieces) = {
            let lexed = fast::lex(src, file, 0).ok()?;
            let Region { header, items } = split_pieces(&lexed, end)?;
            (header, items)
        };
        let mut resolved = Vec::new();
        if let Some((lo, hi)) = header {
            let header: syn::File = syn::parse_str(&src[lo as usize..hi as usize]).ok()?;
            if push_attrs(&header.attrs, &self.cfg, &mut resolved).is_none() {
                return Some(ParsedFile { file, items: Vec::new(), attrs: Vec::new() });
            }
        }
        let attrs: Vec<String> = resolved.into_iter().map(|attr| attr.path).collect();
        let items = self.parse_region(file, src, &pieces)?;
        Some(ParsedFile { file, items, attrs })
    }

    /// Every piece of a region, one `syn` tree at a time.
    fn parse_region(&self, file: FileId, src: &str, pieces: &[Piece]) -> Option<Vec<ItemTree>> {
        let mut items = Vec::with_capacity(pieces.len());
        for piece in pieces {
            items.extend(self.parse_piece(file, src, piece)?);
        }
        Some(items)
    }

    /// One item, parsed on its own.
    ///
    /// A `mod name { … }` is a container: its own shell is parsed — the file's
    /// bytes up to the opening brace and a closing one, so the module's name,
    /// attributes and visibility are `syn`'s answer at the file's own positions —
    /// and then its items are parsed from the real text, one at a time.
    fn parse_piece(&self, file: FileId, src: &str, piece: &Piece) -> Option<Vec<ItemTree>> {
        let text = &src[piece.lo as usize..piece.hi as usize];
        let shell;
        let (item, anchored) = match piece.body {
            Some((open, _)) => {
                // `open` is the byte after the module's `{`, so the header this
                // shell needs ends *at* it. Reaching one byte further was harmless
                // for a body that begins with whitespace and fatal for one that is
                // empty, where that byte is the module's own `}`: the prelude's
                // `pub mod usize {}` produced `pub mod usize {}}`, `syn` refused
                // the shell, and every compile fell back to a whole-file parse.
                shell = format!("{}}}", &text[..(open - piece.lo) as usize]);
                (syn::parse_str::<syn::Item>(&shell).ok()?, shell.as_str())
            }
            None => (syn::parse_str::<syn::Item>(text).ok()?, text),
        };
        let positioned = OffsetLines { lines: LineIndex::new(anchored).with_cfg(self.cfg.clone()), base: piece.lo };
        // An `extern` block's declarations are items of their own, so the piece
        // reads as many items as the block declares — the same reading the
        // whole-file parse gives it.
        if let syn::Item::ForeignMod(block) = &item {
            return Some(foreign_trees(block, &positioned, file, &self.cfg));
        }
        let mut tree = item_tree(&item, &positioned, file, &self.cfg)?;
        let Some((open, close)) = piece.body else { return Some(vec![tree]) };
        // The shell closes where it opens, so the module's own span is written
        // from the file: its first token to the brace the file closed it with.
        let width = (piece.end.saturating_sub(tree.span.lo)).min(u16::MAX as u32) as u16;
        tree.span = Span::new(file, tree.span.lo, width);
        let lexed = fast::lex(&src[open as usize..close as usize], file, open).ok()?;
        let Region { header, items } = split_pieces(&lexed, close)?;
        drop(lexed);
        // A body's own `#![…]` attributes are the module's header, and this build
        // reads a module's items, not its header: falling back keeps the
        // whole-file parse's answer for a module written with one.
        if header.is_some() {
            return None;
        }
        let inner = self.parse_region(file, src, &items)?;
        match &mut tree.data {
            ItemData::Mod(module) => module.items = Some(inner),
            _ => return None,
        }
        Some(vec![tree])
    }
}

/// A region's line index shifted by the byte offset of the text it was built from.
///
/// A piece's positions are its own, and the tree built from it must carry the
/// file's: this adds the piece's offset back to every span the item mapper reads.
/// The delegated answers are the inner index's own — the padding check that
/// recognises a stripped body reads the slice's text, which is the file's text at
/// that offset.
#[cfg(feature = "syn-frontend")]
struct OffsetLines<'a> {
    lines: LineIndex<'a>,
    base: u32,
}

#[cfg(feature = "syn-frontend")]
impl SpanSource for OffsetLines<'_> {
    fn span_of(&self, span: proc_macro2::Span, file: FileId) -> Span {
        let own = self.lines.span_of(span, file);
        if own.is_dummy() {
            return own;
        }
        Span::new(own.file, own.lo.saturating_add(self.base), own.width)
    }

    fn stripped_body_span(&self, block: &syn::Block, file: FileId) -> Option<BodySpan> {
        let body = self.lines.stripped_body_span(block, file)?;
        Some(BodySpan { file: body.file, lo: body.lo.saturating_add(self.base), hi: body.hi.saturating_add(self.base) })
    }

    fn eager_bodies(&self) -> bool {
        self.lines.eager_bodies()
    }

    fn cfg_holds(&self, cfg: &Cfg) -> bool {
        self.lines.cfg_holds(cfg)
    }

    fn cfg_set(&self) -> Option<&CfgSet> {
        self.lines.cfg_set()
    }
}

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


/// Blank one function/method body at a time out of a file's text, in place of
/// handing the whole file to `syn` with its bodies in it.
///
/// The returned string has the same length as `src` — every byte of every
/// stripped body becomes a space, except newlines, which stay, so a span's
/// line and column are the source's own — and each body is replaced by `{}`
/// with the sentinel comment inside. What `syn` then builds carries no
/// statement tree for a body at all: no `TokenBuffer`, no `RcVec`, no
/// `syn::Stmt` for code the item pass has not reached. The bytes stay where
/// they were, in the driver's `SourceMap`, and [`parse_body`] reads them back
/// one body at a time.
///
/// Only `fn` bodies are stripped: a free function, an `impl` or trait method,
/// and a `const fn` (whose body is re-read eagerly by the driver for its
/// evaluator, and deferred like any other until then). Everything else with
/// braces — a `struct`'s fields, an `enum`'s variants, a `mod`'s items, a
/// `macro_rules!` definition, an item macro's token trees, a `const`'s block
/// value, a closure — is left exactly as written. The scanner is a tokeniser,
/// not a parser: it knows where literals and comments end, where a `macro_rules!`
/// body begins and ends, and where a `fn` signature's parameter list closes;
/// it does not know what a path means. Where it cannot tell why a `{` is
/// there, it strips nothing — a body kept is a body parsed, which is the
/// honest failure mode.
#[cfg(feature = "syn-frontend")]
pub fn strip_fn_bodies(src: &str) -> String {
    let bytes = src.as_bytes();
    let mut out = bytes.to_vec();
    // Start positions of the braces that open a stripped body, innermost-out is
    // irrelevant: the blanks are disjoint by construction (a stripped body is
    // jumped over whole, so nothing inside it is ever a candidate).
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut i = 0usize;
    // Braces the scanner is inside but does not strip: a `mod { }`, an item
    // macro's delimited group, a struct literal in a const, `macro_rules!`.
    // A `fn` is recognised at any of these depths except inside a macro group.
    let mut depth: Vec<Block> = Vec::new();
    while i < bytes.len() {
        if let Some(next) = skip_literal(bytes, i) {
            // A string inside a stripped body is skipped the same way; literals
            // never open a body the scanner may strip (a closure's is one).
            i = next;
            continue;
        }
        match bytes[i] {
            b'{' => {
                depth.push(Block::Other);
                i += 1;
            }
            b'}' => {
                depth.pop();
                i += 1;
            }
            b'f' if ident_at(bytes, i, b"fn") && !in_macro_group(&depth) => {
                match fn_body_at(bytes, i) {
                    Some((open, close)) => {
                        spans.push((open, close));
                        i = close + 1;
                    }
                    None => {
                        i += 2;
                    }
                }
            }
            b'm' if ident_at(bytes, i, b"macro_rules") => {
                // A definition's `{ ... }` is token trees, not items: a `fn`
                // written inside one is text for the transcriber, and stripping
                // it would rewrite the macro. Jump the whole item.
                i = skip_macro_rules(bytes, i).unwrap_or(i + 1);
            }
            b'!' => {
                // An item-level macro call `name!{ ... }` (brace-delimited) is
                // token trees too: the same jump, keyed on the `!{` that closes
                // the path. Paren/bracket calls hold no item braces.
                i = skip_item_macro(bytes, i).unwrap_or(i + 1);
            }
            _ => {
                i += 1;
            }
        }
    }
    for (open, close) in spans {
        for b in out[open + 1..close].iter_mut() {
            if *b != b'\n' && *b != b'\r' {
                *b = b' ';
            }
        }
        // `{}` with the sentinel inside, padded to the body's own width minus
        // the braces: two braces, one space run, and the comment the front
        // end recognises. The bytes after the comment stay spaces.
        let inner = &mut out[open + 1..close];
        if inner.len() >= BODY_SENTINEL.len() {
            inner[..BODY_SENTINEL.len()].copy_from_slice(BODY_SENTINEL.as_bytes());
        }
    }
    // SAFETY of the text: only ASCII spaces and the ASCII sentinel were
    // written, and only over bytes that were ASCII or inside a literal the
    // scanner skipped whole — a multi-byte character inside a string or a
    // comment is inside a body that was jumped over, and its bytes were
    // blanked to spaces, which is valid UTF-8 of the same length.
    String::from_utf8(out).expect("blanking ASCII over ASCII keeps the text valid")
}

/// One inner attribute a block opens with: `#![allow(unused_variables)]` written as
/// the first thing in a function's body.
///
/// rustc permits it there — the attribute governs the block — and `syn`'s `Block`
/// has no field to carry one, so the parser cannot see it at all. It is stripped
/// before the body is parsed and decided by the caller, which is why the path and
/// the span come back rather than the attribute's effect.
#[derive(Clone, Debug)]
pub struct BlockAttr {
    /// The attribute's path, as written: `allow`, `cfg`, `no_std`.
    pub path: String,
    /// The whole `#![…]` group in the file's own bytes.
    pub span: Span,
}

/// `src` with the inner attributes that open its block blanked to spaces, and one
/// [`BlockAttr`] per attribute removed.
///
/// The block a body slice is — `{ … }` at `file`, starting at `base` — is where this
/// build takes them, because it is the one place rustc takes them unconditionally: a
/// `fn`'s body, a method's body.
///
/// Everywhere else the answer is `syn`'s parse, and measured on rustc 1.99 it is not
/// rustc's answer. A closure body, a match arm, an `unsafe` block and a nested block
/// statement are all **taken** here — the attribute is blanked by `syn`'s own block
/// parse and the built program runs (`let f = || { #![allow(unused)] 1i64 };` prints
/// `1`) — where rustc refuses each of them with E0658 "attributes on expressions are
/// experimental". An `if` arm is refused the other way round: `syn` says "expected
/// square brackets" where rustc says "an inner attribute is not permitted in this
/// context", which is also what a late attribute inside a body gets here.
///
/// A body-level `#![cfg(..)]` is refused by name rather than removing the body the way
/// rustc does (the crate would then have no `main`: E0601), and a crate-level
/// `#![cfg(..)]` reaches that same E0601 here, because this build does evaluate a
/// crate attribute.
///
/// The bytes blanked become spaces and newlines stay, so every span in the tree the
/// parser builds is still the source's own; only the body's opening does this, so a
/// `#!` inside a string, a comment or a macro's token trees is never touched.
#[cfg(feature = "syn-frontend")]
pub fn strip_block_inner_attrs(src: &str, file: FileId, base: u32) -> (String, Vec<BlockAttr>) {
    let bytes = src.as_bytes();
    let mut attrs: Vec<BlockAttr> = Vec::new();
    let mut out = bytes.to_vec();
    if bytes.first() != Some(&b'{') {
        return (src.to_owned(), attrs);
    }
    let mut at = 1usize;
    loop {
        let start = skip_ws(bytes, at);
        if bytes.get(start) != Some(&b'#') || bytes.get(start + 1) != Some(&b'!') {
            break;
        }
        let bracket = skip_ws(bytes, start + 2);
        if bytes.get(bracket) != Some(&b'[') {
            break;
        }
        let Some(close) = match_delim(bytes, bracket, b'[', b']') else {
            break;
        };
        let path = {
            let mut i = skip_ws(bytes, bracket + 1);
            let lo = i;
            while bytes.get(i).is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_') {
                i += 1;
            }
            String::from_utf8_lossy(&bytes[lo..i]).into_owned()
        };
        for byte in out[start..=close].iter_mut() {
            if *byte != b'\n' && *byte != b'\r' {
                *byte = b' ';
            }
        }
        let width = (close + 1 - start).min(u16::MAX as usize) as u16;
        attrs.push(BlockAttr { path, span: Span::new(file, base + start as u32, width) });
        at = close + 1;
    }
    match attrs.is_empty() {
        true => (src.to_owned(), attrs),
        // SAFETY of the text: only ASCII spaces were written, over bytes that were
        // ASCII (the `#`, `[`, `]` and the attribute's own path), and every newline
        // kept. A multi-byte character inside the attribute's arguments — a
        // `#![doc = "…"]` — is blanked byte by byte to spaces, which is valid UTF-8
        // of the same length.
        false => (String::from_utf8(out).expect("blanking ASCII over ASCII keeps the text valid"), attrs),
    }
}

/// The heading every packed constant array carries: long enough that a byte
/// string a program wrote never begins with it by accident, and the decoder
/// additionally requires the whole string to decode before it believes it.
#[cfg(feature = "syn-frontend")]
const ARRAY_PACK_MAGIC: &[u8] = b"BUSTYARR1\x01";

/// A literal value inside a `const`/`static` initialiser, as the packer reads
/// it back off the text: an integer, a tuple of such, or an array of such.
#[cfg(feature = "syn-frontend")]
#[derive(Clone)]
enum PackedVal {
    Int(i128),
    Tuple(Vec<PackedVal>),
    Array(Vec<PackedVal>),
}

/// Pack every large literal array in a `const`/`static` initialiser into one
/// byte-string literal, in place, before `syn` sees the file.
///
/// A real crate's lookup table is ten thousand integer literals (`tables.rs`
/// in unicode-ident is 66 kB of them). Handed to `syn` whole, that is ten
/// thousand `ExprLit` nodes and a token stream to match, and the parse peak
/// carries both; the same table as one `b"…"` is a few hundred bytes of token
/// stream, decoded back into the ordinary array tree by
/// [`decode_packed_array`] when the item is lowered. Only initialisers are
/// packed: function bodies were already blanked by [`strip_fn_bodies`], and a
/// body is re-read from the original text, so nothing a body holds changes.
///
/// The packed text has exactly the source's length and its newlines at
/// exactly their offsets — the replacement is written into the array's own
/// span, skipping the span's newline slots, which stay newline — so every
/// span the parser reports afterwards is still a span of the source. An
/// array that does not fit its own span packed (a table of 64-bit pairs
/// written in decimal is barely wider than its packing), or holds anything
/// but integer literals, tuples and nested arrays, is left as written.
#[cfg(feature = "syn-frontend")]
pub fn pack_big_const_arrays(src: &str) -> String {
    let bytes = src.as_bytes();
    let mut replacements: Vec<(usize, usize, Vec<u8>)> = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if let Some(next) = skip_literal(bytes, i) {
            i = next;
            continue;
        }
        if ident_at(bytes, i, b"macro_rules") {
            i = skip_macro_rules(bytes, i).unwrap_or(i + 1);
            continue;
        }
        let kw = if ident_at(bytes, i, b"static") {
            6
        } else if ident_at(bytes, i, b"const") {
            5
        } else {
            0
        };
        if kw == 0 {
            i += 1;
            continue;
        }
        // The name after the keyword. `static mut X` reads its name as `mut`
        // and still finds the one `=`; `const fn` reads `fn`, and the `{` of
        // its body stops the search below. A lifetime's `'static` has no
        // identifier after it and is skipped here.
        let name_at = skip_ws(bytes, i + kw);
        if name_at >= bytes.len() || !(bytes[name_at].is_ascii_alphabetic() || bytes[name_at] == b'_') {
            i += kw;
            continue;
        }
        let mut j = name_at;
        while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
            j += 1;
        }
        // The initialiser's `=`: the first one at bracket depth zero, before
        // any `;` or `{` at that depth.
        let mut depth = 0i32;
        let mut eq = None;
        let mut k = j;
        while k < bytes.len() {
            if let Some(next) = skip_literal(bytes, k) {
                k = next;
                continue;
            }
            match bytes[k] {
                b'(' | b'[' => depth += 1,
                b'{' => {
                    if depth == 0 {
                        break;
                    }
                    depth += 1;
                }
                b')' | b']' | b'}' => {
                    if depth == 0 {
                        break;
                    }
                    depth -= 1;
                }
                b';' if depth == 0 => break,
                b'=' if depth == 0 => {
                    if matches!(bytes.get(k + 1), Some(b'=') | Some(b'>')) {
                        k += 1;
                    } else {
                        eq = Some(k);
                        break;
                    }
                }
                _ => {}
            }
            k += 1;
        }
        let Some(eq) = eq else {
            i = j;
            continue;
        };
        // The initialiser runs to its `;` at bracket depth zero.
        let mut depth = 0i32;
        let mut end = bytes.len();
        let mut k = eq + 1;
        while k < bytes.len() {
            if let Some(next) = skip_literal(bytes, k) {
                k = next;
                continue;
            }
            match bytes[k] {
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => {
                    if depth == 0 {
                        end = k;
                        break;
                    }
                    depth -= 1;
                }
                b';' if depth == 0 => {
                    end = k;
                    break;
                }
                _ => {}
            }
            k += 1;
        }
        let mut p = eq + 1;
        while p < end {
            if let Some(next) = skip_literal(bytes, p) {
                p = next;
                continue;
            }
            if bytes[p] == b'[' {
                if let Some((values, after)) = pack_parse_list(bytes, p, b']') {
                    if values.len() >= 64 && after <= end {
                        if let Some(text) = pack_encode_array(&values, &bytes[p..after]) {
                            replacements.push((p, after, text));
                            p = after;
                            continue;
                        }
                    }
                }
            }
            p += 1;
        }
        i = end.max(eq + 1);
    }
    if replacements.is_empty() {
        return src.to_owned();
    }
    let mut out = bytes.to_vec();
    for (lo, hi, text) in &replacements {
        out[*lo..*hi].copy_from_slice(text);
    }
    // Only ASCII was written, and only over spans whose own newlines were
    // preserved in place, so the text stays valid UTF-8 at the same length.
    String::from_utf8(out).expect("packing ASCII over a span keeps the text valid")
}

/// One comma-separated list of packed values inside `open`, through its
/// matching `close`: `(values, byte after the close)`.
#[cfg(feature = "syn-frontend")]
fn pack_parse_list(bytes: &[u8], at: usize, close: u8) -> Option<(Vec<PackedVal>, usize)> {
    let mut values = Vec::new();
    let mut pos = at + 1;
    loop {
        pos = skip_ws(bytes, pos);
        if bytes.get(pos) == Some(&close) {
            return Some((values, pos + 1));
        }
        if !values.is_empty() {
            if bytes.get(pos) != Some(&b',') {
                return None;
            }
            pos = skip_ws(bytes, pos + 1);
            if bytes.get(pos) == Some(&close) {
                return Some((values, pos + 1));
            }
        }
        let (value, next) = pack_parse_value(bytes, pos)?;
        values.push(value);
        pos = next;
    }
}

/// One packed value at `at`: an integer literal, a tuple of them, or a
/// nested array of them. Anything else — a name, a float, a call — refuses,
/// and the array holding it is left exactly as written.
#[cfg(feature = "syn-frontend")]
fn pack_parse_value(bytes: &[u8], at: usize) -> Option<(PackedVal, usize)> {
    let pos = skip_ws(bytes, at);
    match *bytes.get(pos)? {
        b'[' => {
            let (values, next) = pack_parse_list(bytes, pos, b']')?;
            Some((PackedVal::Array(values), next))
        }
        b'(' => {
            let (values, next) = pack_parse_list(bytes, pos, b')')?;
            match values.len() {
                1 => Some((values.into_iter().next().unwrap(), next)),
                _ => Some((PackedVal::Tuple(values), next)),
            }
        }
        b'-' => {
            let (magnitude, next) = pack_parse_int(bytes, pos + 1)?;
            Some((PackedVal::Int(0u128.wrapping_sub(magnitude) as i128), next))
        }
        b'0'..=b'9' => {
            let (magnitude, next) = pack_parse_int(bytes, pos)?;
            Some((PackedVal::Int(magnitude as i128), next))
        }
        _ => None,
    }
}

/// An integer literal's unsigned magnitude and its end: decimal, hex, binary
/// or octal, underscores anywhere, and an integer suffix or none. A float
/// spelling or an unknown suffix refuses, so `1e5` can never pack as `1`.
#[cfg(feature = "syn-frontend")]
fn pack_parse_int(bytes: &[u8], at: usize) -> Option<(u128, usize)> {
    let start = at;
    let (radix, digits_at) = if bytes.get(start..start + 2) == Some(b"0x") {
        (16, start + 2)
    } else if bytes.get(start..start + 2) == Some(b"0b") {
        (2, start + 2)
    } else if bytes.get(start..start + 2) == Some(b"0o") {
        (8, start + 2)
    } else {
        (10, start)
    };
    let mut pos = digits_at;
    while pos < bytes.len() {
        let b = bytes[pos];
        let digit = (b as char).to_digit(radix).is_some();
        if digit || b == b'_' {
            pos += 1;
        } else {
            break;
        }
    }
    // The token ends where identifier bytes end; the suffix is what follows
    // the digits, and only a known integer suffix may follow.
    let mut end = pos;
    while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
        end += 1;
    }
    let suffix = std::str::from_utf8(&bytes[pos..end]).ok()?;
    if !suffix.is_empty()
        && !matches!(
            suffix,
            "u8" | "u16" | "u32" | "u64" | "u128" | "usize" | "i8" | "i16" | "i32" | "i64" | "i128" | "isize"
        )
    {
        return None;
    }
    let digits: String = bytes[digits_at..pos].iter().filter(|b| **b != b'_').map(|b| *b as char).collect();
    if digits.is_empty() {
        return None;
    }
    Some((u128::from_str_radix(&digits, radix).ok()?, end))
}

/// The replacement text for one array span: a byte-string literal holding
/// the packed values, written into a copy of the span that keeps its
/// newlines, or `None` when the packing is wider than the span it replaces.
#[cfg(feature = "syn-frontend")]
fn pack_encode_array(values: &[PackedVal], region: &[u8]) -> Option<Vec<u8>> {
    let mut blob = Vec::with_capacity(ARRAY_PACK_MAGIC.len() + 16);
    blob.extend_from_slice(ARRAY_PACK_MAGIC);
    // A flat array of small integers packs densest as raw little-endian
    // words: a tagged varint per element costs more text than the span
    // holds for a table of bytes (three bytes a byte, escaped), where one
    // raw byte an element fits it twice over.
    let flat: Option<Vec<u128>> = values
        .iter()
        .map(|v| match v {
            PackedVal::Int(x) if *x >= 0 => Some(*x as u128),
            _ => None,
        })
        .collect();
    match flat {
        Some(ints) if ints.iter().all(|v| *v <= 0xFF) => {
            blob.push(b'B');
            pack_push_varint(ints.len() as u128, &mut blob);
            blob.extend(ints.iter().map(|v| *v as u8));
        }
        Some(ints) if ints.iter().all(|v| *v <= 0xFFFF) => {
            blob.push(b'W');
            pack_push_varint(ints.len() as u128, &mut blob);
            for v in &ints {
                blob.extend_from_slice(&(*v as u16).to_le_bytes());
            }
        }
        Some(ints) if ints.iter().all(|v| *v <= 0xFFFF_FFFF) => {
            blob.push(b'D');
            pack_push_varint(ints.len() as u128, &mut blob);
            for v in &ints {
                blob.extend_from_slice(&(*v as u32).to_le_bytes());
            }
        }
        _ => pack_encode_value(&PackedVal::Array(values.to_vec()), &mut blob),
    }
    // The stream layer: the decoder must be able to tell a newline the
    // replacement borrowed from the span from a byte of the packing, so the
    // packing itself never carries a newline or carriage return byte — each
    // becomes a two-byte escape under 0x1E, which escapes itself the same way.
    let mut stream = Vec::with_capacity(blob.len());
    for byte in &blob {
        match byte {
            b'\n' => stream.extend_from_slice(&[0x1E, 0]),
            b'\r' => stream.extend_from_slice(&[0x1E, 2]),
            b' ' => stream.extend_from_slice(&[0x1E, 3]),
            0x1E => stream.extend_from_slice(&[0x1E, 1]),
            other => stream.push(*other),
        }
    }
    // The literal's text, one escape unit at a time: a unit is one printable
    // byte or one `\xNN`, and a unit is never split by a borrowed newline —
    // a lexer meeting `\` at a line's end reads the newline as its escape.
    // A unit that would straddle a newline waits for the next line, and the
    // rest of its own line stays padding space — the packing carries no
    // space bytes of its own (the stream layer above), so the decoder drops
    // padding spaces with the borrowed newlines.
    let newlines: Vec<usize> = region.iter().enumerate().filter(|(_, b)| **b == b'\n').map(|(at, _)| at).collect();
    let mut writer = PackWriter { out: vec![b' '; region.len()], slot: 0 };
    for at in &newlines {
        writer.out[*at] = b'\n';
    }
    writer.unit(b"b\"")?;
    let mut unit = [0u8; 4];
    for byte in &stream {
        let len = match byte {
            b'"' => { unit[..4].copy_from_slice(b"\\x22"); 4 }
            b'\\' => { unit[..4].copy_from_slice(b"\\x5C"); 4 }
            b' ' => { unit[..4].copy_from_slice(b"\\x20"); 4 }
            0x21..=0x7e => { unit[0] = *byte; 1 }
            other => {
                unit[0] = b'\\';
                unit[1] = b'x';
                unit[2] = b"0123456789ABCDEF"[(other >> 4) as usize];
                unit[3] = b"0123456789ABCDEF"[(other & 0xF) as usize];
                4
            }
        };
        writer.unit(&unit[..len])?;
    }
    writer.unit(b"\"")?;
    Some(writer.out)
}

/// Writes a packed literal into its span's non-newline slots, space-padded.
#[cfg(feature = "syn-frontend")]
struct PackWriter {
    out: Vec<u8>,
    slot: usize,
}

#[cfg(feature = "syn-frontend")]
impl PackWriter {
    fn unit(&mut self, unit: &[u8]) -> Option<()> {
        loop {
            while self.slot < self.out.len() && self.out[self.slot] == b'\n' {
                self.slot += 1;
            }
            if self.slot + unit.len() > self.out.len() {
                return None;
            }
            if self.out[self.slot..self.slot + unit.len()].iter().all(|b| *b != b'\n') {
                break;
            }
            while self.slot < self.out.len() && self.out[self.slot] != b'\n' {
                self.slot += 1;
            }
            if self.slot >= self.out.len() {
                return None;
            }
        }
        self.out[self.slot..self.slot + unit.len()].copy_from_slice(unit);
        self.slot += unit.len();
        Some(())
    }
}

#[cfg(feature = "syn-frontend")]
fn pack_encode_value(value: &PackedVal, blob: &mut Vec<u8>) {
    match value {
        PackedVal::Int(v) => {
            blob.push(b'i');
            let zigzag = ((*v << 1) ^ (*v >> 127)) as u128;
            pack_push_varint(zigzag, blob);
        }
        PackedVal::Tuple(fields) => {
            blob.push(b't');
            pack_push_varint(fields.len() as u128, blob);
            for field in fields {
                pack_encode_value(field, blob);
            }
        }
        PackedVal::Array(elements) => {
            blob.push(b'a');
            pack_push_varint(elements.len() as u128, blob);
            for element in elements {
                pack_encode_value(element, blob);
            }
        }
    }
}

#[cfg(feature = "syn-frontend")]
fn pack_push_varint(mut value: u128, out: &mut Vec<u8>) {
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

#[cfg(feature = "syn-frontend")]
fn pack_read_varint(blob: &[u8], pos: &mut usize) -> Option<u128> {
    let mut value: u128 = 0;
    let mut shift = 0u32;
    loop {
        let byte = *blob.get(*pos)?;
        *pos += 1;
        if shift >= 128 {
            return None;
        }
        value |= ((byte & 0x7f) as u128) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
        shift += 7;
        if shift > 126 {
            return None;
        }
    }
}

/// Decode a packed byte string back into the array tree it replaced, or
/// `None` when `bytes` is not one — every ordinary byte string a program
/// wrote, included. The newline bytes a replacement borrowed from its span
/// are dropped before the stream layer is undone; the packing carries none
/// of its own.
#[cfg(feature = "syn-frontend")]
fn decode_packed_array(bytes: &[u8], span: Span) -> Option<ExprKind> {
    // The borrowed newlines and padding spaces come out first: an escape
    // pair the writer placed either side of one is adjacent again only
    // once they are gone.
    let stream: Vec<u8> = bytes.iter().copied().filter(|b| !matches!(b, b'\n' | b'\r' | b' ')).collect();
    let mut blob = Vec::with_capacity(stream.len());
    let mut escaped = stream.iter();
    while let Some(byte) = escaped.next() {
        match byte {
            0x1E => match escaped.next() {
                Some(0) => blob.push(b'\n'),
                Some(1) => blob.push(0x1E),
                Some(2) => blob.push(b'\r'),
                Some(3) => blob.push(b' '),
                _ => return None,
            },
            other => blob.push(*other),
        }
    }
    if !blob.starts_with(ARRAY_PACK_MAGIC) {
        return None;
    }
    let mut pos = ARRAY_PACK_MAGIC.len();
    let kind = pack_decode_value(&blob, &mut pos, span, 0)?;
    if pos != blob.len() {
        return None;
    }
    Some(kind)
}

#[cfg(feature = "syn-frontend")]
fn pack_decode_value(blob: &[u8], pos: &mut usize, span: Span, depth: u32) -> Option<ExprKind> {
    if depth > 64 {
        return None;
    }
    match *blob.get(*pos)? {
        b'B' | b'W' | b'D' => {
            let tag = blob[*pos];
            *pos += 1;
            let count = pack_read_varint(blob, pos)? as usize;
            let width = match tag { b'B' => 1, b'W' => 2, _ => 4 };
            if count > blob.len() / width {
                return None;
            }
            let mut elements = Vec::with_capacity(count);
            for _ in 0..count {
                let mut value: u128 = 0;
                for (at, byte) in blob[*pos..*pos + width].iter().enumerate() {
                    value |= (*byte as u128) << (8 * at);
                }
                *pos += width;
                elements.push(ExprTree { span, kind: ExprKind::Int { value: (value as i128).into(), suffix: None } });
            }
            Some(ExprKind::Array { elements })
        }
        b'i' => {
            *pos += 1;
            let zigzag = pack_read_varint(blob, pos)?;
            let value = ((zigzag >> 1) as i128) ^ (-((zigzag & 1) as i128));
            Some(ExprKind::Int { value: value.into(), suffix: None })
        }
        b'a' | b't' => {
            let tag = blob[*pos];
            *pos += 1;
            let count = pack_read_varint(blob, pos)? as usize;
            if count > blob.len() {
                return None;
            }
            let mut elements = Vec::with_capacity(count);
            for _ in 0..count {
                let kind = pack_decode_value(blob, pos, span, depth + 1)?;
                elements.push(ExprTree { span, kind });
            }
            Some(if tag == b'a' { ExprKind::Array { elements } } else { ExprKind::Tuple(elements) })
        }
        _ => None,
    }
}

/// What a `{` the stripper is inside stands for. Only the macro question
/// matters: a `fn` inside a macro's token trees is the macro's text.
#[cfg(feature = "syn-frontend")]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Block {
    /// A brace the scanner does not interpret: an item's group, a module, a
    /// struct body, a const's block.
    Other,
    /// An item macro's braced group, jumped as a whole, so this is reachable
    /// only when the jump failed — the conservative shape.
    Macro,
}

#[cfg(feature = "syn-frontend")]
fn in_macro_group(depth: &[Block]) -> bool {
    depth.iter().any(|b| *b == Block::Macro)
}

/// Whether `word` sits at `at` as a whole identifier: bounded by non-identifier
/// bytes (or the ends), so `fnord` is not `fn` and `my_macro_rules` is not a
/// definition. `_` and alphanumerics continue an identifier; a raw identifier
/// `r#fn` begins at `r`, which this reads as the word `r` — and `r#fn` as a
/// function name is `fn r#fn`, whose keyword is still the plain `fn` before it.
#[cfg(feature = "syn-frontend")]
fn ident_at(bytes: &[u8], at: usize, word: &[u8]) -> bool {
    if bytes.get(at..at + word.len()) != Some(word) {
        return false;
    }
    let before_ok = at == 0 || !(bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_');
    let after = at + word.len();
    let after_ok = after >= bytes.len() || !(bytes[after].is_ascii_alphanumeric() || bytes[after] == b'_');
    before_ok && after_ok
}

/// The text one literal, comment or char literal occupies, or `None` if this
/// byte does not start one — the same skip `source_shape` uses, shared so the
/// two scanners cannot disagree about where a literal ends. A lifetime is not
/// a literal (`'a` with no closing quote) and returns `None`.
#[cfg(feature = "syn-frontend")]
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
            if bytes.get(i + 1) == Some(&b'\'') {
                return Some(i + 2);
            }
            None
        }
        _ => None,
    }
}

#[cfg(feature = "syn-frontend")]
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

/// Skip whitespace and comments: the distance between a signature and its body
/// may hold a doc comment, and none of it is structure.
#[cfg(feature = "syn-frontend")]
fn skip_ws(bytes: &[u8], mut i: usize) -> usize {
    loop {
        while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n') {
            i += 1;
        }
        match bytes.get(i).and_then(|b| if *b == b'/' { skip_literal(bytes, i) } else { None }) {
            Some(next) if bytes[i] == b'/' => i = next,
            _ => return i,
        }
    }
}

/// The `(open, close)` byte pair of the body of the `fn` whose keyword is at
/// `at`, or `None` when this `fn` has no inline body (a trait declaration, a
/// foreign item) or the signature's end cannot be told from its colon.
///
/// The signature is walked, not parsed: past the name, an optional generic
/// parameter list (angle brackets nest, and a `<` in a default is a bound,
/// never a body), a parenthesised parameter list (which may hold a closure
/// type's braces? — a parameter type cannot: `fn(x: &dyn Fn() -> u8)` has no
/// `{`), an optional return type, and an optional `where` clause. The first
/// `{` outside every one of those, or a `;`, decides: `{` opens the body and
/// its match is the body's end; `;` means there is none. A `where` clause is
/// the one trap — `fn f() where u8: F { }` — and the walk handles it by
/// treating the clause as signature text until its `{`, which is exactly the
/// rule: nothing between the parameter list and the body's `{` can contain a
/// `{` of its own in a signature, because a bound is a path. A `{` inside a
/// string or comment in that span is skipped as a literal.
#[cfg(feature = "syn-frontend")]
fn fn_body_at(bytes: &[u8], at: usize) -> Option<(usize, usize)> {
    let mut i = skip_ws(bytes, at + 2);
    // The name (possibly a raw identifier). No name, no signature: `fn(u8)`
    // is a function *type*, and a type in a parameter or a binding is not a
    // body to strip — the `{` after it, if any, belongs to something else.
    let name_at = i;
    if bytes.get(i) == Some(&b'r') && bytes.get(i + 1) == Some(&b'#') {
        i += 2;
    }
    let name_start = i;
    while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
        i += 1;
    }
    if i == name_start {
        let _ = name_at;
        return None;
    }
    i = skip_ws(bytes, i);
    // A generic parameter list: `<...>` with nesting, literals skipped. A
    // `>` that ends it is the first unmatched one; `>=`/`>>` in a const
    // default (`const N: usize = 3`) cannot appear — a default is an
    // expression, and `=>` is not in one. Shift operators do not occur in
    // bounds, so an unmatched `>` closes the list.
    if bytes.get(i) == Some(&b'<') {
        let mut depth = 0usize;
        while i < bytes.len() {
            if let Some(next) = skip_literal(bytes, i) {
                i = next;
                continue;
            }
            match bytes[i] {
                b'<' => depth += 1,
                b'>' => {
                    depth = depth.saturating_sub(1);
                    i += 1;
                    if depth == 0 {
                        break;
                    }
                    continue;
                }
                _ => {}
            }
            i += 1;
        }
        i = skip_ws(bytes, i);
    }
    // The parameter list. A `fn` whose next token is not `(` is not a
    // function signature this scanner reads (a `fn` type in a bound reaches
    // here only through a parameter the walk already passed whole).
    if bytes.get(i) != Some(&b'(') {
        return None;
    }
    i = skip_delimited(bytes, i, b'(', b')')?;
    // Return type and where clause, until the body's `{` or a `;`.
    loop {
        i = skip_ws(bytes, i);
        match bytes.get(i) {
            Some(b'{') => {
                let close = match_delim(bytes, i, b'{', b'}')?;
                return Some((i, close));
            }
            Some(b';') | None => return None,
            Some(_) => {
                // Signature text: a `->` type, a `where` predicate, a bound.
                // None of it holds a bare `{`; literals are skipped whole, and
                // a parenthesised or bracketed group is jumped as one piece so
                // a `{` inside it (a const-generic block `{ N + 1 }` in a
                // return type's argument) is not mistaken for the body.
                if let Some(next) = skip_literal(bytes, i) {
                    i = next;
                    continue;
                }
                match bytes[i] {
                    b'(' => i = skip_delimited(bytes, i, b'(', b')')?,
                    b'[' => i = skip_delimited(bytes, i, b'[', b']')?,
                    b'<' => {
                        // An angle-bracketed argument list in a bound or a
                        // return type: jump it whole for the same reason.
                        let mut depth = 0usize;
                        while i < bytes.len() {
                            if let Some(next) = skip_literal(bytes, i) {
                                i = next;
                                continue;
                            }
                            match bytes[i] {
                                b'<' => depth += 1,
                                b'>' => {
                                    depth = depth.saturating_sub(1);
                                    i += 1;
                                    if depth == 0 {
                                        break;
                                    }
                                    continue;
                                }
                                _ => {}
                            }
                            i += 1;
                        }
                    }
                    _ => i += 1,
                }
            }
        }
    }
}

/// Jump a `(...)`/`[...]` group starting at `open`; the byte just past the
/// matching close, or `None` if the text runs out first.
#[cfg(feature = "syn-frontend")]
fn skip_delimited(bytes: &[u8], open: usize, lo: u8, hi: u8) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = open;
    while i < bytes.len() {
        if let Some(next) = skip_literal(bytes, i) {
            i = next;
            continue;
        }
        match bytes[i] {
            c if c == lo => depth += 1,
            c if c == hi => {
                depth -= 1;
                if depth == 0 {
                    return Some(i + 1);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// The index of the `}` matching the opener at `open`, with literals
/// skipped. `None` when the delimiters never balance — malformed source,
/// which the real parser refuses in its own words, and a stripper that
/// cannot find a body's end strips nothing.
#[cfg(feature = "syn-frontend")]
fn match_delim(bytes: &[u8], open: usize, lo: u8, hi: u8) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = open;
    while i < bytes.len() {
        if let Some(next) = skip_literal(bytes, i) {
            i = next;
            continue;
        }
        match bytes[i] {
            c if c == lo => depth += 1,
            c if c == hi => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Jump a `macro_rules! name { ... }` (or its parenthesised form) whose
/// `macro_rules` starts at `at`: the byte just past the definition, so a `fn`
/// in an arm is never seen as an item. `None` when the shape is not one this
/// scanner reads — the caller then advances one byte and the definition's
/// braces are walked as ordinary groups, whose `fn`s are skipped only if no
/// `fn` keyword matches there... which they would. That is why the jump is
/// keyed on the delimiter the definition opens with, found the same way a
/// macro call's is.
#[cfg(feature = "syn-frontend")]
fn skip_macro_rules(bytes: &[u8], at: usize) -> Option<usize> {
    let mut i = skip_ws(bytes, at + b"macro_rules".len());
    if bytes.get(i) != Some(&b'!') {
        return None;
    }
    i = skip_ws(bytes, i + 1);
    // The macro's name.
    if bytes.get(i) == Some(&b'r') && bytes.get(i + 1) == Some(&b'#') {
        i += 2;
    }
    while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
        i += 1;
    }
    i = skip_ws(bytes, i);
    match bytes.get(i) {
        Some(b'{') => match_delim(bytes, i, b'{', b'}').map(|close| close + 1),
        Some(b'(') => skip_delimited(bytes, i, b'(', b')'),
        Some(b'[') => skip_delimited(bytes, i, b'[', b']'),
        _ => None,
    }
}

/// Jump an item macro call's braced group when the `!` at `at` opens one:
/// `name!{ ... }`, with a path (`a::b!{ ... }`) allowed before it. Only the
/// braced form hides item braces; a parenthesised call's arguments are
/// expressions or token trees with no item `fn` the stripper could reach,
/// because the walk that finds `fn`s runs at item level — and a `fn` inside
/// parentheses is a closure-less token the parser refuses there anyway, so
/// leaving it is honest. `None` for any other `!` (a logical not, a macro in
/// expression position whose group the walk does not enter either way: the
/// walk enters every `{` it meets, and an expression macro's `{ fn` is not a
/// signature — `fn_body_at` demands a parameter list, which is the guard).
#[cfg(feature = "syn-frontend")]
fn skip_item_macro(bytes: &[u8], at: usize) -> Option<usize> {
    // Only a macro path's `!` jumps: the byte before it (over whitespace) is
    // an identifier byte, `_`, `>` (a generic path's close) or `:` (the
    // second colon of `::`). A logical not's `!` follows an operator or an
    // opener, and its `{` — a struct literal operand, say — is walked.
    let mut prev = at;
    while prev > 0 && matches!(bytes[prev - 1], b' ' | b'\t' | b'\r' | b'\n') {
        prev -= 1;
    }
    if prev == 0 {
        return None;
    }
    let before = bytes[prev - 1];
    if !(before.is_ascii_alphanumeric() || before == b'_' || before == b'>' || before == b':') {
        return None;
    }
    let i = skip_ws(bytes, at + 1);
    // A macro call's open may be preceded by nothing but its path; the `!{`
    // adjacency is what this jump keys on, with whitespace allowed.
    if bytes.get(i) != Some(&b'{') {
        return None;
    }
    // Guard against `!= {` and `! {` in expression position at item level —
    // there is no such item shape: an item cannot start with `!`. What can
    // reach here at any depth is a macro path, and its group is token trees.
    match_delim(bytes, i, b'{', b'}').map(|close| close + 1)
}

/// The struct literal a `for`/`if`/`while` head put where its block belongs, as
/// `(start, end)` in `slice`: the path the brace follows and the brace's own
/// close. `at` is the failing byte inside the braces the head mistook for the
/// block — the `:` of its first field. `None` when the text before the brace is
/// not a path, which is the case for every head whose block really is a block.
#[cfg(feature = "syn-frontend")]
fn struct_literal_head(slice: &str, at: usize) -> Option<(usize, usize)> {
    let bytes = slice.as_bytes();
    let mut depth = 0i32;
    let mut open = None;
    let mut i = at;
    while i > 0 {
        i -= 1;
        match bytes[i] {
            b'}' => depth += 1,
            b'{' if depth == 0 => {
                open = Some(i);
                break;
            }
            b'{' => depth -= 1,
            _ => {}
        }
    }
    let open = open?;
    let close = match_delim(bytes, open, b'{', b'}')?;
    // The brace closes a path: `Foo {`, `a::Foo {`, and nothing else. Whitespace
    // between the two is the only thing allowed, so an expression head
    // (`if f(x) {`) and a parenthesised literal both fall out here.
    let mut j = open;
    while j > 0 && bytes[j - 1].is_ascii_whitespace() {
        j -= 1;
    }
    let end = j;
    while j > 0 && (bytes[j - 1].is_ascii_alphanumeric() || bytes[j - 1] == b'_' || bytes[j - 1] == b':') {
        j -= 1;
    }
    if j == end {
        return None;
    }
    Some((j, close + 1))
}

/// Parse and expand nothing: read one stripped body back into its tree.
///
/// The slice is the body's own bytes — `{ ... }` at `file` in the driver's
/// source map, or a synthetic file's text — and `base` is the byte offset the
/// slice starts at in that file, so every span in the tree is the file's own
/// and a diagnostic points where it pointed when the body was parsed whole.
/// `None` when the slice does not parse: the refusal is reported here, at
/// `base` plus the failing byte, because the item pass never reads body text —
/// this parse is the first one these bytes get, so the program's own syntax is
/// what the diagnostic names.
#[cfg(feature = "syn-frontend")]
pub fn parse_body(file: FileId, slice: &str, base: u32, diags: &mut Diags) -> Option<BodyTree> {
    parse_body_in(file, slice, base, &CfgSet::host(), diags)
}

/// [`parse_body`] against the crate's own cfg set: a `#[cfg]` on a call
/// argument is decided here, exactly as one on an item is decided by
/// [`Frontend::parse_file`]. The driver passes the set its invocation was
/// built with (`--cfg` features included), so a gated argument — ryu's
/// `#[cfg(feature = "small")]` table beside its `#[cfg(not(...))]` twin —
/// exists in exactly one arm, as rustc writes it.
#[cfg(feature = "syn-frontend")]
pub fn parse_body_in(file: FileId, slice: &str, base: u32, cfg: &CfgSet, diags: &mut Diags) -> Option<BodyTree> {
    // The same take the fast parser does, for the same reason: `syn::Block` has no
    // field for a body's inner attributes, so the two front ends would disagree
    // about a body that opens with one unless both blank it. What the attribute
    // *means* is decided by the driver before this point.
    let stripped = strip_block_inner_attrs(slice, file, base);
    let slice = stripped.0.as_str();
    // A body is a block: `syn::parse_str::<syn::Block>` reads `{ ... }` and
    // nothing else, which is the slice's shape by construction. The tree's
    // spans are relative to the slice (`LineIndex` over the slice, eager: a
    // nested block here is the program's, never a stripper's padding), and
    // the caller rebases them by the slice's offset in its file with
    // [`rebase_body`] — one caller, one base, every span the tree carries.
    let lines = LineIndex::at(slice, true).with_cfg(cfg.clone());
    match syn::parse_str::<syn::Block>(slice) {
        Ok(block) => Some(block_tree(&block, &lines, file)),
        Err(err) => {
            let start = err.span().start();
            let lo = lines.offset(start.line, start.column);
            let at = base as usize + lo;
            // A `for`/`if`/`while` head ends at its brace, so a struct literal
            // in one is read as the head's own block and the failing token is
            // the first `field:` inside it. rustc refuses that program at the
            // literal, by name; the message this build gives for it is rustc's.
            let (at, width, message) = match (err.to_string().as_str(), slice.as_bytes().get(lo)) {
                ("unexpected token, expected `;`", Some(b':')) => match struct_literal_head(slice, lo) {
                    Some((start_at, end_at)) => (base as usize + start_at, end_at - start_at, "struct literals are not allowed here".to_owned()),
                    None => (at, 1, err.to_string()),
                },
                _ => (at, 1, err.to_string()),
            };
            diags.error(busty_diag::Code::UNSUPPORTED, Span::new(file, at as u32, width.min(u16::MAX as usize) as u16), message);
            None
        }
    }
}

/// Add `base` to every span in a body re-read from a slice of its file.
///
/// `parse_body` builds spans relative to the slice; the file's spans are the
/// slice's plus the offset it was cut at. One walk, every span the tree
/// carries — statements, expressions, patterns, types — because a diagnostic
/// in a re-read body must point at the program's line, not the slice's.
#[cfg(feature = "syn-frontend")]
pub fn rebase_body(body: &mut BodyTree, base: u32) {
    if base == 0 {
        return;
    }
    fn shift(span: &mut Span, base: u32) {
        if !span.is_dummy() {
            span.lo = span.lo.saturating_add(base);
        }
    }
    fn expr(e: &mut ExprTree, base: u32) {
        shift(&mut e.span, base);
        match &mut e.kind {
            ExprKind::Path(p) => shift(&mut p.span, base),
            ExprKind::QualifiedPath(p) => shift(&mut p.span, base),
            ExprKind::Call(c) => {
                shift(&mut c.callee_span, base);
                for a in c.args.iter_mut() {
                    expr(a, base);
                }
            }
            ExprKind::Field(f) => {
                shift(&mut f.field_span, base);
                expr(&mut f.base, base);
            }
            ExprKind::StructLit(s) => {
                shift(&mut s.path_span, base);
                for (_, value, fspan) in s.fields.iter_mut() {
                    shift(fspan, base);
                    expr(value, base);
                }
                if let Some(value) = s.rest.as_mut() {
                    expr(value, base);
                }
            }
            ExprKind::Unary(_, inner) => expr(inner, base),
            ExprKind::Binary(_, l, r) => {
                expr(l, base);
                expr(r, base);
            }
            ExprKind::Ref { inner, .. } | ExprKind::AddrOfRaw { inner, .. } => expr(inner, base),
            ExprKind::Array { elements } => {
                for a in elements.iter_mut() {
                    expr(a, base);
                }
            }
            ExprKind::Tuple(items) => {
                for a in items.iter_mut() {
                    expr(a, base);
                }
            }
            ExprKind::Repeat { value, len, len_span } => {
                shift(len_span, base);
                expr(value, base);
                expr(len, base);
            }
            ExprKind::Index { base: b, index } => {
                expr(b, base);
                expr(index, base);
            }
            ExprKind::IndexAssign { base: b, index, value } => {
                expr(b, base);
                expr(index, base);
                expr(value, base);
            }
            ExprKind::DerefAssign { place, value } => {
                expr(place, base);
                expr(value, base);
            }
            ExprKind::FieldAssign(payload) => {
                expr(&mut payload.base, base);
                expr(&mut payload.value, base);
            }
            ExprKind::Unsafe(inner) => expr(inner, base),
            ExprKind::Cast(c) => expr(&mut c.value, base),
            ExprKind::Range { start, end, .. } => {
                if let Some(x) = start {
                    expr(x, base);
                }
                if let Some(x) = end {
                    expr(x, base);
                }
            }
            ExprKind::For(f) => {
                pat(&mut f.head, base);
                expr(&mut f.iter, base);
                rebase(&mut f.body, base);
            }
            ExprKind::MethodCall(m) => {
                shift(&mut m.name_span, base);
                expr(&mut m.receiver, base);
                for a in m.args.iter_mut() {
                    expr(a, base);
                }
            }
            ExprKind::Closure(c) => {
                for param in c.params.iter_mut() {
                    shift(&mut param.span, base);
                }
                expr(&mut c.body, base);
            }
            ExprKind::Match(m) => {
                expr(&mut m.scrutinee, base);
                for arm in m.arms.iter_mut() {
                    shift(&mut arm.span, base);
                    pat(&mut arm.pattern, base);
                    if let Some(guard) = &mut arm.guard {
                        expr(guard, base);
                    }
                    expr(&mut arm.body, base);
                }
            }
            ExprKind::If(i) => {
                expr(&mut i.cond, base);
                rebase(&mut i.then, base);
                if let Some(otherwise) = &mut i.otherwise {
                    expr(otherwise, base);
                }
            }
            ExprKind::While(w) => {
                expr(&mut w.cond, base);
                rebase(&mut w.body, base);
            }
            ExprKind::Loop(l) => rebase(&mut l.body, base),
            ExprKind::Block(b) => rebase(b, base),
            ExprKind::Return(Some(inner)) => expr(inner, base),
            ExprKind::Try(inner) => expr(inner, base),
            ExprKind::Assign(a) => {
                shift(&mut a.place.span, base);
                shift(&mut a.place.base_span, base);
                expr(&mut a.value, base);
            }
            ExprKind::Macro(m) => {
                if let Some(first) = &mut m.first {
                    expr(first, base);
                }
                for a in m.args.iter_mut() {
                    expr(a, base);
                }
            }
            ExprKind::Fmt(f) => {
                match &mut f.target {
                    FmtTarget::Writer(inner) => expr(inner, base),
                    _ => {}
                }
                for piece in f.pieces.iter_mut() {
                    if let FmtPiece::Arg { expr: inner, .. } = piece {
                        expr(inner, base);
                    }
                }
            }
            _ => {}
        }
    }
    fn pat(p: &mut PatTree, base: u32) {
        match p {
            PatTree::Binding { span, .. } => shift(span, base),
            PatTree::At { span, pattern, .. } => {
                shift(span, base);
                pat(pattern, base);
            }
            PatTree::Literal(e) => expr(e, base),
            PatTree::Range { lo, hi, span, .. } => {
                shift(span, base);
                if let Some(lo) = lo {
                    pat(lo, base);
                }
                if let Some(hi) = hi {
                    pat(hi, base);
                }
            }
            PatTree::Variant { path_span, args, .. } => {
                shift(path_span, base);
                for a in args.iter_mut() {
                    pat(a, base);
                }
            }
            PatTree::Slice { elems, span, .. } => {
                shift(span, base);
                for a in elems.iter_mut() {
                    pat(a, base);
                }
            }
            PatTree::Tuple { elems, span } => {
                shift(span, base);
                for a in elems.iter_mut() {
                    pat(a, base);
                }
            }
            PatTree::Reference { pattern, span, .. } => {
                shift(span, base);
                pat(pattern, base);
            }
            PatTree::Struct { path_span, fields, .. } => {
                shift(path_span, base);
                for (_, sub) in fields.iter_mut() {
                    pat(sub, base);
                }
            }
            PatTree::Unsupported { span, .. } => shift(span, base),
            PatTree::Or { alternatives, span } => {
                shift(span, base);
                for a in alternatives.iter_mut() {
                    pat(a, base);
                }
            }
            PatTree::Wild => {}
        }
    }
    fn rebase(b: &mut BodyTree, base: u32) {
        for stmt in b.stmts.iter_mut() {
            shift(&mut stmt.span, base);
            match &mut stmt.form {
                StmtForm::Let(l) => {
                    shift(&mut l.name_span, base);
                    if let Some(init) = &mut l.init {
                        expr(init, base);
                    }
                }
                StmtForm::LetPat(l) => {
                    pat(&mut l.pattern, base);
                    expr(&mut l.init, base);
                    if let Some(otherwise) = &mut l.otherwise {
                        expr(otherwise, base);
                    }
                }
                StmtForm::Expr(e) => expr(e, base),
                StmtForm::Item(item) => item_tree(item, base),
                _ => {}
            }
        }
        if let Some(tail) = &mut b.tail {
            expr(tail, base);
        }
    }
    fn generics(g: &mut GenericsTree, base: u32) {
        for param in g.params.iter_mut() {
            shift(&mut param.span, base);
        }
        for pred in g.where_preds.iter_mut() {
            shift(&mut pred.span, base);
        }
    }
    fn const_tree(c: &mut ConstTree, base: u32) {
        shift(&mut c.name_span, base);
        shift(&mut c.span, base);
        if let Some(value) = &mut c.value {
            expr(std::rc::Rc::make_mut(value), base);
        }
    }
    fn fn_tree(f: &mut FnTree, base: u32) {
        shift(&mut f.name_span, base);
        if let Some(receiver) = &mut f.receiver {
            shift(&mut receiver.span, base);
        }
        for param in f.params.iter_mut() {
            shift(&mut param.span, base);
        }
        generics(&mut f.generics, base);
        rebase(&mut f.body, base);
        if let Some(span) = &mut f.body_span {
            span.lo = span.lo.saturating_add(base);
            span.hi = span.hi.saturating_add(base);
        }
    }
    fn item_tree(item: &mut ItemTree, base: u32) {
        shift(&mut item.span, base);
        match &mut item.data {
            ItemData::Fn(f) => fn_tree(f, base),
            ItemData::Struct(s) => {
                shift(&mut s.name_span, base);
                for field in s.fields.iter_mut() {
                    shift(&mut field.span, base);
                }
                generics(&mut s.generics, base);
                for derive in s.derives.iter_mut() {
                    shift(&mut derive.span, base);
                }
            }
            ItemData::Enum(e) => {
                shift(&mut e.name_span, base);
                for variant in e.variants.iter_mut() {
                    shift(&mut variant.name_span, base);
                    for field in variant.fields.iter_mut() {
                        shift(&mut field.span, base);
                    }
                }
                generics(&mut e.generics, base);
                for derive in e.derives.iter_mut() {
                    shift(&mut derive.span, base);
                }
            }
            ItemData::Trait(t) => {
                shift(&mut t.name_span, base);
                generics(&mut t.generics, base);
                for method in t.methods.iter_mut() {
                    fn_tree(&mut method.f, base);
                }
                for konst in t.consts.iter_mut() {
                    const_tree(konst, base);
                }
                for assoc in t.assoc_types.iter_mut() {
                    shift(&mut assoc.name_span, base);
                    shift(&mut assoc.span, base);
                }
            }
            ItemData::Impl(t) => {
                shift(&mut t.self_ty_span, base);
                generics(&mut t.generics, base);
                for method in t.methods.iter_mut() {
                    fn_tree(method, base);
                }
                for konst in t.consts.iter_mut() {
                    const_tree(konst, base);
                }
                for assoc in t.assoc_types.iter_mut() {
                    shift(&mut assoc.span, base);
                }
            }
            ItemData::Mod(m) => {
                shift(&mut m.name_span, base);
                if let Some(items) = &mut m.items {
                    for nested in items.iter_mut() {
                        item_tree(nested, base);
                    }
                }
            }
            ItemData::Use(u) => {
                for leaf in u.leaves.iter_mut() {
                    shift(&mut leaf.span, base);
                }
            }
            ItemData::Const(c) => const_tree(c, base),
            ItemData::TypeAlias(a) => {
                shift(&mut a.name_span, base);
                generics(&mut a.generics, base);
            }
            ItemData::Union(s) => {
                shift(&mut s.name_span, base);
                for field in s.fields.iter_mut() {
                    shift(&mut field.span, base);
                }
                generics(&mut s.generics, base);
                for derive in s.derives.iter_mut() {
                    shift(&mut derive.span, base);
                }
            }
            ItemData::Macro(_) | ItemData::ExternCrate { .. } | ItemData::Other => {}
        }
    }
    rebase(body, base);
}

/// One top-level item, as the bytes of the source it covers.
///
/// `body` is the range between the braces of a `mod name { … }`, whose items are
/// parsed one at a time in turn. Nothing else is a container: a function's body
/// is already padding by the time this runs, and an `impl`'s items are signatures.
#[cfg(feature = "syn-frontend")]
struct Piece {
    /// Where the piece's text begins: the end of the piece before it, so the
    /// comments written before an item travel with it.
    lo: u32,
    /// Where the piece's text ends. For the last piece of a region this is the
    /// region's end, so text no item owns still reaches `syn`.
    hi: u32,
    /// Where the item's own tokens end — its `;` or its closing brace.
    end: u32,
    body: Option<(u32, u32)>,
}

/// A region of a source — a whole file, or the inside of one `mod` — split at its
/// own items.
#[cfg(feature = "syn-frontend")]
struct Region {
    /// The `#![…]` header's range, when the region opens with one. It is the
    /// region's attributes, not an item.
    header: Option<(u32, u32)>,
    items: Vec<Piece>,
}

/// What the item at token `i` is, as far as its terminator is concerned.
#[cfg(feature = "syn-frontend")]
struct Head {
    /// The index of the first token after the outer attributes and the
    /// visibility, so a delimiter inside either is never read as the item's own.
    body: usize,
    /// Whether a top-level `{ … }` block ends the item (`fn`, `impl`, `mod {`),
    /// rather than only a `;` (`use`, `static`, `mod ;`).
    braced: bool,
    /// Whether the item is a `mod`, whose braced body is parsed as a region of
    /// its own.
    module: bool,
}

/// The index just past the group that opens at `i`.
#[cfg(feature = "syn-frontend")]
fn skip_group(tokens: &[fast::Token], mut i: usize) -> Option<usize> {
    let mut depth = 0usize;
    loop {
        match tokens.get(i)?.kind {
            fast::Kind::Open(_) => depth += 1,
            fast::Kind::Close(_) => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(i + 1);
                }
            }
            fast::Kind::Eof => return None,
            _ => {}
        }
        i += 1;
    }
}

/// Where the item at token `i` stops, as far as its own keywords say.
///
/// This never decides whether an item is valid Rust (`syn` decides that, one
/// piece at a time) — only which token ends it. A shape it does not recognise
/// answers `None`, and the caller parses the region whole.
#[cfg(feature = "syn-frontend")]
fn item_head(lexed: &fast::Lexed<'_>, mut i: usize) -> Option<Head> {
    use fast::{Delim, Kind};
    let tokens = &lexed.tokens;
    loop {
        match tokens.get(i)?.kind {
            Kind::Punct if lexed.text(&tokens[i]) == "#" => {
                if !matches!(tokens.get(i + 1).map(|t| t.kind), Some(Kind::Open(Delim::Bracket))) {
                    return None;
                }
                i = skip_group(tokens, i + 1)?;
            }
            Kind::Ident if lexed.text(&tokens[i]) == "pub" => {
                i += 1;
                if matches!(tokens.get(i).map(|t| t.kind), Some(Kind::Open(Delim::Paren))) {
                    i = skip_group(tokens, i)?;
                }
            }
            _ => break,
        }
    }
    let body = i;
    let Kind::Ident = tokens.get(i)?.kind else { return None };
    let word = lexed.text(&tokens[i]);
    let module = word == "mod";
    let braced = match word {
        "fn" | "mod" | "impl" | "trait" | "struct" | "enum" | "union" | "macro" | "macro_rules" => true,
        // `const fn` is a function; every other `const` is a binding.
        "const" => matches!(tokens.get(i + 1).map(|t| t.kind), Some(Kind::Ident))
            && matches!(lexed.text(&tokens[i + 1]), "fn" | "unsafe" | "async" | "extern"),
        "unsafe" | "async" | "default" | "auto" => return item_head(lexed, i + 1),
        // `extern crate x;` is a binding; `extern "C" { … }` and `extern fn` are
        // braced items.
        "extern" => {
            let mut j = i + 1;
            if matches!(tokens.get(j).map(|t| t.kind), Some(Kind::Str)) {
                j += 1;
            }
            match tokens.get(j).map(|t| t.kind) {
                Some(Kind::Ident) => match lexed.text(&tokens[j]) {
                    "crate" => false,
                    "fn" => true,
                    _ => return None,
                },
                Some(Kind::Open(Delim::Brace)) => true,
                _ => return None,
            }
        }
        "use" | "type" | "static" => false,
        // `name!` is a macro invocation: the group it names is the item's own
        // delimiter, and a braced one needs no `;`.
        _ => {
            let bang = matches!(tokens.get(i + 1).map(|t| t.kind), Some(Kind::Punct))
                && lexed.text(&tokens[i + 1]) == "!";
            if !bang {
                return None;
            }
            match tokens.get(i + 2)?.kind {
                Kind::Open(Delim::Brace) => true,
                Kind::Open(_) => false,
                _ => return None,
            }
        }
    };
    Some(Head { body, braced, module })
}

/// A region's header and its top-level items, as byte ranges of the source.
///
/// `end` is the last byte the region covers — the source's length for a file, the
/// closing brace of a `mod` for its body. The last item's range reaches it, so
/// text no item owns reaches `syn` exactly as it does in the whole-region parse.
///
/// `None` is "not a shape this split reads": the caller then parses the region
/// whole, which always works, and nothing here decides validity.
#[cfg(feature = "syn-frontend")]
fn split_pieces(lexed: &fast::Lexed<'_>, end: u32) -> Option<Region> {
    use fast::{Delim, Kind};
    let tokens = &lexed.tokens;

    // The header: `#![…]` groups at the head of the region.
    let mut i = 0usize;
    let mut header: Option<(u32, u32)> = None;
    while i + 2 < tokens.len()
        && matches!(tokens[i].kind, Kind::Punct)
        && lexed.text(&tokens[i]) == "#"
        && matches!(tokens[i + 1].kind, Kind::Punct)
        && lexed.text(&tokens[i + 1]) == "!"
        && matches!(tokens[i + 2].kind, Kind::Open(Delim::Bracket))
    {
        let lo = header.map(|(lo, _)| lo).unwrap_or(tokens[i].lo);
        let mut j = i + 2;
        let mut depth = 0usize;
        loop {
            match tokens.get(j)?.kind {
                Kind::Open(_) => depth += 1,
                Kind::Close(_) => {
                    depth = depth.checked_sub(1)?;
                    if depth == 0 {
                        break;
                    }
                }
                Kind::Eof => return None,
                _ => {}
            }
            j += 1;
        }
        header = Some((lo, tokens[j].hi));
        i = j + 1;
    }

    // A piece runs from the end of the piece before it, so the comments between
    // two items travel with the item they are written on: `///` becomes the
    // `#[doc]` attribute `syn` attaches to the next item, and an item's own span
    // begins where the whole-region parse says it does.
    let mut items: Vec<Piece> = Vec::new();
    let mut cursor = header.map(|(_, hi)| hi).unwrap_or(lexed.base);
    let mut k = i;
    while k < tokens.len() {
        match tokens[k].kind {
            Kind::Eof => break,
            // A `;` written after a braced item (`m! { };`) belongs to no item.
            Kind::Punct if lexed.text(&tokens[k]) == ";" => {
                k += 1;
                continue;
            }
            _ => {}
        }
        let head = item_head(lexed, k)?;
        let start = cursor;
        let mut depth = 0usize;
        let mut open = None;
        let mut j = head.body;
        let mut end_at = None;
        while let Some(token) = tokens.get(j) {
            match token.kind {
                Kind::Eof => break,
                Kind::Open(open_delim) => {
                    if depth == 0 && head.module && open_delim == Delim::Brace {
                        open = Some(token.hi);
                    }
                    depth += 1;
                }
                Kind::Close(close) => {
                    depth = depth.checked_sub(1)?;
                    if depth == 0 && head.braced && close == Delim::Brace {
                        end_at = Some(token.hi);
                        j += 1;
                        break;
                    }
                }
                Kind::Punct if depth == 0 && lexed.text(&tokens[j]) == ";" => {
                    end_at = Some(token.hi);
                    j += 1;
                    break;
                }
                _ => {}
            }
            j += 1;
        }
        let hi = end_at?;
        cursor = hi;
        let body = match open {
            Some(open) if cursor >= 2 => Some((open, tokens[j - 1].lo)),
            _ => None,
        };
        items.push(Piece { lo: start, hi, end: hi, body });
        k = j;
    }
    if let Some(last) = items.last_mut() {
        last.hi = last.hi.max(end);
    }
    Some(Region { header, items })
}

impl Frontend for SynFrontend {
    fn parse_file(&self, file: FileId, src: &str, diags: &mut Diags) -> Option<ParsedFile> {
        self.check_shape(file, src, diags)?;
        // One pass strips every function body to padding before the parser
        // sees the file, so the tree this returns carries signatures and
        // headers only — the bodies are the driver's to re-read, one item at
        // a time, from the source it keeps. The stripped text is the same
        // length as the source and newlines stay put, so every span the
        // parser reports is a span of the source the caller retries nothing
        // against. A file with no `fn` body strips to itself.
        let stripped = strip_fn_bodies(src);
        // A `const`/`static` table is ten thousand literals the parser would
        // otherwise build nodes for; packed into one byte string it is one
        // token, decoded back when the item lowers. Same length, same
        // newlines: every span that follows still names the source's own byte.
        let packed = pack_big_const_arrays(&stripped);
        let src = &packed;
        // One item at a time where the token split reads the file's shape: each
        // item's `syn` tree is converted into the store and dropped before the
        // next is parsed, so the transient peak belongs to the widest item and not
        // to the file. The preludes are 150 kB of source parsed on every compile;
        // held whole, their tree is the largest single allocation the parse makes.
        // A shape the split does not read, or a piece `syn` rejects, falls through
        // to the whole-file parse below, which diagnoses exactly as it always has.
        if let Some(parsed) = self.parse_pieces(file, src) {
            return Some(parsed);
        }
        self.parse_whole(file, src, diags)
    }
}

/// The same file parsed as one `syn::File` — the reference the item-at-a-time
/// path is checked against.
#[cfg(feature = "syn-frontend")]
impl SynFrontend {
    /// What [`Frontend::parse_file`] did before it cut a file into items, and what
    /// that method still falls back to. `tests/piece_parse_diff.rs` runs both over
    /// every `.rs` file this repository ships and requires the same tree: the split
    /// is an allocation change or it is not a legitimate one.
    pub fn parse_file_whole(&self, file: FileId, src: &str, diags: &mut Diags) -> Option<ParsedFile> {
        self.check_shape(file, src, diags)?;
        let stripped = strip_fn_bodies(src);
        let packed = pack_big_const_arrays(&stripped);
        self.parse_whole(file, &packed, diags)
    }

    /// The shape guards: the recursions `syn`'s parser and the AST's drop both
    /// follow, refused before the parser sees them. Both entry points run them, so
    /// a file the reference refuses is refused by the split path in the same words.
    fn check_shape(&self, file: FileId, src: &str, diags: &mut Diags) -> Option<()> {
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
        Some(())
    }

    fn parse_whole(&self, file: FileId, src: &str, diags: &mut Diags) -> Option<ParsedFile> {
        match syn::parse_file(src) {
            Ok(ast) => {
                let lines = LineIndex::new(src);
                // An item whose `#[cfg]` does not hold is not an item: it is
                // filtered here, before anything is lowered, so the tree holds only
                // what the crate is built with.
                let items = ast.items.iter().flat_map(|item| item_trees(item, &lines, file, &self.cfg)).collect();
                // The header goes through the same `cfg`/`cfg_attr` evaluation an
                // item's attributes get, because a real crate's root uses it:
                // semver opens with `#![cfg_attr(not(feature = "std"), no_std)]`,
                // which is `no_std` when the feature is off and nothing when it is
                // on. What survives is carried by name for the driver to judge. A
                // doc comment (`//!`) decides nothing and is dropped by the same
                // pass.
                let mut resolved = Vec::new();
                let attrs: Vec<String> = match push_attrs(&ast.attrs, &self.cfg, &mut resolved) {
                    Some(()) => resolved.into_iter().map(|attr| attr.path).collect(),
                    // A `#![cfg(…)]` that does not hold is the file's verdict, not
                    // its header: rustc compiles the file as empty, so a module file
                    // contributes no items to the module that declared it and a
                    // crate root is a crate with none — `log 0.4.22`'s
                    // `src/serde.rs` opens with `#![cfg(feature = "serde")]` and is
                    // exactly that. Nothing is carried to the driver, because the
                    // items the attribute governed never existed.
                    None => return Some(ParsedFile { file, items: Vec::new(), attrs: Vec::new() }),
                };
                Some(ParsedFile { file, items, attrs })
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

/// Parse one function body — the braced `{ … }` block of a `fn` — from a source
/// string and hand back both the `syn` front end's tree and the byte range the
/// block occupies in `src`.
///
/// This is the reference seam the zero-`syn` differential test
/// (`tests/fast_body_diff.rs`) compares against: it parses the whole file to find
/// each function's body, builds the `syn` front end's [`BodyTree`] for it exactly
/// as the real pipeline would, and reports the block's `[lo, hi)` so the test can
/// slice the same bytes and run them through [`fast::body::parse_body`].
#[cfg(feature = "syn-frontend")]
pub fn reference_bodies(file: FileId, src: &str) -> Vec<(u32, u32, BodyTree)> {
    let Ok(ast) = syn::parse_file(src) else { return Vec::new() };
    let lines = LineIndex::new(src);
    let mut out = Vec::new();
    for item in &ast.items {
        collect_reference_bodies(item, &lines, file, &mut out);
    }
    out
}

#[cfg(feature = "syn-frontend")]
fn collect_reference_bodies(
    item: &syn::Item,
    lines: &LineIndex,
    file: FileId,
    out: &mut Vec<(u32, u32, BodyTree)>,
) {
    use syn::spanned::Spanned;
    let mut push_block = |block: &syn::Block| {
        // The `[lo, hi)` from the `syn` span, **unclamped**: `Span::hi` clamps the
        // width to `u16::MAX`, but the differential test slices the raw source and
        // needs the true byte range even for a body wider than 64 KiB. `LineIndex`
        // converts the span's line/column start and end straight to byte offsets.
        let raw = block.span();
        let start = raw.start();
        let end = raw.end();
        let lo = lines.offset(start.line, start.column);
        let hi = lines.offset(end.line, end.column).max(lo);
        out.push((lo as u32, hi as u32, block_tree(block, lines, file)));
    };
    match item {
        syn::Item::Fn(f) => push_block(&f.block),
        syn::Item::Impl(i) => {
            for item in &i.items {
                if let syn::ImplItem::Fn(f) = item {
                    push_block(&f.block);
                }
            }
        }
        syn::Item::Trait(t) => {
            for item in &t.items {
                if let syn::TraitItem::Fn(f) = item {
                    if let Some(block) = &f.default {
                        push_block(block);
                    }
                }
            }
        }
        syn::Item::Mod(m) => {
            if let Some((_, items)) = &m.content {
                for item in items {
                    collect_reference_bodies(item, lines, file, out);
                }
            }
        }
        _ => {}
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
    /// A per-body re-parse (`parse_body`): the slice is one body, its content
    /// is real code, and nothing in it may be deferred again.
    eager: bool,
    /// The build's cfg set, when the caller knows it (a per-body re-parse
    /// through [`parse_body_in`]): a `#[cfg]` on a call argument is decided
    /// against it there, exactly as one on an item is. Host by default, which
    /// is the answer a macro's output and a differential test want.
    cfg: CfgSet,
}

/// The comment `strip_fn_bodies` leaves inside every padded body. It is the
/// marker that tells a stripped `{ }` from a written one, and it costs syn
/// nothing: a comment is whitespace.
const BODY_SENTINEL: &str = "/*busty-body*/";

#[cfg(feature = "syn-frontend")]
impl<'a> LineIndex<'a> {
    fn new(src: &'a str) -> LineIndex<'a> {
        LineIndex::at(src, false)
    }

    fn at(src: &'a str, eager: bool) -> LineIndex<'a> {
        let mut starts = vec![0];
        for (i, b) in src.bytes().enumerate() {
            if b == b'\n' {
                starts.push(i + 1);
            }
        }
        LineIndex { starts, src, eager, cfg: CfgSet::host() }
    }

    fn with_cfg(mut self, cfg: CfgSet) -> LineIndex<'a> {
        self.cfg = cfg;
        self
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
/// One function's tree, from a signature and a body. It is shared by a free
/// function and a method so the two cannot drift: an `impl` method is a function
/// with a receiver, and nothing else differs.
///
/// Whether a return type's outermost reference leaves its lifetime to elision: `&T`,
/// `&mut T` and `&'_ T` do, `&'a T` does not. Rust's rule is grammatical — it is the
/// *written* lifetime that decides — so `'_` is elided even though it is spelled.
#[cfg(feature = "syn-frontend")]
fn outermost_lifetime_elided(ty: &syn::Type) -> bool {
    match ty {
        syn::Type::Reference(reference) => match &reference.lifetime {
            None => true,
            Some(lifetime) => lifetime.ident == "_",
        },
        syn::Type::Paren(paren) => outermost_lifetime_elided(&paren.elem),
        syn::Type::Group(group) => outermost_lifetime_elided(&group.elem),
        _ => false,
    }
}

/// The lifetime **positions** one written parameter type carries, counted the way
/// rustc's elision rule counts them: distinct lifetimes, not their occurrences.
///
/// Each elided borrow is a lifetime parameter of its own (`&u32, &u32` is two), and a
/// named lifetime is one however many times the type writes it — `fn f<'a>(x: &'a
/// (u32, &'a u32)) -> &u32` and `fn f<'a>(xs: &'a [&'a str]) -> &str` are one position
/// each and rustc builds them, while `fn f<'a, 'b>(x: &'a &'b u32) -> &u32` is two.
/// The sum over the parameter list is what decides an elided output lifetime, so a
/// count of occurrences refuses the shapes rustc accepts.
///
/// Not counted: a lifetime bound on a trait object (`dyn Trait + 'a`) or on an `impl
/// Trait` parameter. Those are shapes this front end erases with every other lifetime,
/// and counting them would refuse programs whose elision question this build cannot
/// read.
#[cfg(feature = "syn-frontend")]
fn lifetime_positions(ty: &syn::Type) -> usize {
    let mut distinct = Distinct::default();
    collect_lifetimes(ty, &mut distinct);
    distinct.count()
}

/// The lifetimes one type writes, kept apart: an elided one is a parameter of its own
/// each time, and a named one is one parameter per name.
#[cfg(feature = "syn-frontend")]
#[derive(Default)]
struct Distinct {
    elided: usize,
    named: Vec<String>,
}

#[cfg(feature = "syn-frontend")]
impl Distinct {
    fn count(&self) -> usize {
        let mut named: Vec<&str> = self.named.iter().map(String::as_str).collect();
        named.sort_unstable();
        named.dedup();
        self.elided + named.len()
    }
}

#[cfg(feature = "syn-frontend")]
fn collect_lifetimes(ty: &syn::Type, found: &mut Distinct) {
    use syn::Type;
    match ty {
        Type::Reference(reference) => {
            match &reference.lifetime {
                // A spelled `'_` is elided exactly as the omitted one is.
                None => found.elided += 1,
                Some(lifetime) if lifetime.ident == "_" => found.elided += 1,
                Some(lifetime) => found.named.push(lifetime.ident.to_string()),
            }
            // The pointee's own lifetimes are positions of this parameter too: `&'a &'b
            // u32` writes two, and rustc refuses an elided return over it.
            collect_lifetimes(&reference.elem, found);
        }
        Type::Slice(slice) => collect_lifetimes(&slice.elem, found),
        Type::Array(array) => collect_lifetimes(&array.elem, found),
        Type::Ptr(pointer) => collect_lifetimes(&pointer.elem, found),
        Type::Paren(paren) => collect_lifetimes(&paren.elem, found),
        Type::Group(group) => collect_lifetimes(&group.elem, found),
        Type::Tuple(tuple) => {
            for element in &tuple.elems {
                collect_lifetimes(element, found);
            }
        }
        Type::Path(path) => {
            for segment in &path.path.segments {
                match &segment.arguments {
                    syn::PathArguments::AngleBracketed(args) => {
                        for arg in &args.args {
                            match arg {
                                syn::GenericArgument::Lifetime(lifetime) if lifetime.ident == "_" => {
                                    found.elided += 1;
                                }
                                syn::GenericArgument::Lifetime(lifetime) => {
                                    found.named.push(lifetime.ident.to_string());
                                }
                                syn::GenericArgument::Type(inner) => collect_lifetimes(inner, found),
                                syn::GenericArgument::AssocType(binding) => collect_lifetimes(&binding.ty, found),
                                _ => {}
                            }
                        }
                    }
                    syn::PathArguments::Parenthesized(args) => {
                        for input in &args.inputs {
                            collect_lifetimes(input, found);
                        }
                    }
                    syn::PathArguments::None => {}
                }
            }
        }
        _ => {}
    }
}

/// `block` is `None` for a declaration with no body — an item in an `extern`
/// block. That is the one shape a signature has without a body here, so it is
/// also how [`FnTree::foreign`] is set.
#[cfg(feature = "syn-frontend")]

/// Whether a return type writes a lifetime anywhere a reader of it can see one:
/// on its own `&`, or inside the trait object it points at — `&(dyn StdError +
/// Send + Sync + 'static)` writes its lifetime in the object, and the parentheses
/// a source puts around the object are not part of what it means.
fn return_writes_a_lifetime(ty: &syn::Type) -> bool {
    match ty {
        syn::Type::Reference(reference) => {
            reference.lifetime.is_some() || return_writes_a_lifetime(&reference.elem)
        }
        syn::Type::Paren(paren) => return_writes_a_lifetime(&paren.elem),
        syn::Type::Group(group) => return_writes_a_lifetime(&group.elem),
        syn::Type::TraitObject(object) => {
            object.bounds.iter().any(|bound| matches!(bound, syn::TypeParamBound::Lifetime(_)))
        }
        _ => false,
    }
}

fn fn_tree_of_sig(
    sig: &syn::Signature,
    attrs: Attrs,
    visibility: Vis,
    block: Option<&syn::Block>,
    lines: &dyn SpanSource,
    file: FileId,
) -> FnTree {
    // A stripped body arrives as `{}` at its real address (`stripped_body_span`
    // is the front end's word for that); a macro's output arrives whole, because
    // its text has no file to re-read. The eager tree is built only in the
    // second case, so the common case costs no `TokenBuffer` for the body at all.
    let cfg = lines.cfg_set();
    let stripped_body = block.and_then(|block| lines.stripped_body_span(block, file));
    use syn::spanned::Spanned;
    let mut receiver = None;
    let mut params = Vec::with_capacity(sig.inputs.len());
    // `impl Trait` in parameter position is an anonymous type parameter with the
    // written bounds (`fn f(g: impl FnOnce() -> i64)` is
    // `fn f<T: FnOnce() -> i64>(g: T)`), so each one becomes a generic parameter
    // appended after the written list and its position is replaced by that
    // parameter's name. It is lowered here rather than carried as a type kind
    // because nothing downstream then has to know the difference: registration,
    // the call-site instantiation and the body all see one more parameter.
    let mut anonymous: Vec<GenericParamTree> = Vec::new();
    // An `impl Trait` nested inside a bound (`impl IntoIterator<Item = impl
    // Into<OsString>>`) is a second anonymous parameter of its own, exactly
    // as in the parameter position itself: the binding names the fresh
    // parameter and the nested bounds move onto it. Applied-bound arguments
    // nest the same way. The span is the outer `impl`'s: bounds carry no
    // spans of their own here, and the parameter is only ever named by a
    // diagnostic about the bound as a whole.
    fn rewrite_bound(bound: BoundTree, anonymous: &mut Vec<GenericParamTree>, span: Span, cfg: Option<&CfgSet>) -> BoundTree {
        match bound {
            BoundTree::Assoc { name, bindings } => {
                let bindings = bindings
                    .into_iter()
                    .map(|(n, ty)| (n, rewrite_type(ty, anonymous, span, cfg)))
                    .collect();
                BoundTree::Assoc { name, bindings }
            }
            BoundTree::Applied { name, args, bindings } => {
                let args = args.into_iter().map(|ty| rewrite_type(ty, anonymous, span, cfg)).collect();
                let bindings = bindings.into_iter().map(|(n, ty)| (n, rewrite_type(ty, anonymous, span, cfg))).collect();
                BoundTree::Applied { name, args, bindings }
            }
            other => other,
        }
    }
    // The type a binding (or an applied-bound argument) was written with, with
    // every `impl Trait` it nests anywhere — `Item = (impl Into<Id>, impl
    // Into<OsStr>)` — turned into an anonymous parameter the same way. rustc
    // allows `impl Trait` in argument position, and a bound written on a
    // parameter *is* argument position: the tuple inside the binding is not a
    // second kind of place, only a deeper one, so the rewrite descends through
    // it rather than leaving resolve to refuse a tree it could have lowered.
    fn rewrite_type(ty: TySrc, anonymous: &mut Vec<GenericParamTree>, span: Span, cfg: Option<&CfgSet>) -> TySrc {
        match ty {
            TySrc::ImplTrait { bounds } => {
                let inner_bounds: Vec<BoundTree> = bounds.into_iter().map(|b| rewrite_bound(b, anonymous, span, cfg)).collect();
                let pname = anonymous_param_name(anonymous.len());
                anonymous.push(GenericParamTree { name: pname.clone(), span, bounds: inner_bounds, is_const: false, const_ty: None, default: None });
                TySrc::Named(pname)
            }
            TySrc::App { name, args } => TySrc::App {
                name,
                args: args.into_iter().map(|arg| rewrite_type(arg, anonymous, span, cfg)).collect(),
            },
            TySrc::Tuple(elements) => TySrc::Tuple(elements.into_iter().map(|element| rewrite_type(element, anonymous, span, cfg)).collect()),
            TySrc::Ref { mutable, of } => TySrc::Ref { mutable, of: Box::new(rewrite_type(*of, anonymous, span, cfg)) },
            TySrc::Slice { mutable, bare, of } => {
                TySrc::Slice { mutable, bare, of: Box::new(rewrite_type(*of, anonymous, span, cfg)) }
            }
            TySrc::Array { elem, len } => TySrc::Array { elem: Box::new(rewrite_type(*elem, anonymous, span, cfg)), len },
            TySrc::Ptr { mutable, of } => TySrc::Ptr { mutable, of: Box::new(rewrite_type(*of, anonymous, span, cfg)) },
            TySrc::Fn { unsafety, params, ret } => TySrc::Fn {
                unsafety,
                params: params.into_iter().map(|param| rewrite_type(param, anonymous, span, cfg)).collect(),
                ret: Box::new(rewrite_type(*ret, anonymous, span, cfg)),
            },
            TySrc::Qualified(q) => TySrc::Qualified(Box::new(QualifiedTy {
                self_ty: Box::new(rewrite_type(*q.self_ty, anonymous, span, cfg)),
                trait_path: q.trait_path,
                trait_args: q.trait_args.into_iter().map(|arg| rewrite_type(arg, anonymous, span, cfg)).collect(),
                name: q.name,
            })),
            other => other,
        }
    }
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
            syn::FnArg::Typed(typed) => {
                let mut tree = param_tree(typed, lines, file);
                if let syn::Type::ImplTrait(written) = typed.ty.as_ref() {
                    let span = lines.span_of(written.span(), file);
                    let bounds: Vec<BoundTree> = written.bounds.iter().map(|b| bound_tree(b, cfg)).map(|b| rewrite_bound(b, &mut anonymous, span, cfg)).collect();
                    // Named after the nested parameters the bounds rewrite
                    // minted: naming it first gave the outer parameter and
                    // its first nested one the same name, and every later
                    // reference by name resolved to the wrong slot.
                    let name = anonymous_param_name(anonymous.len());
                    anonymous.push(GenericParamTree {
                        name: name.clone(),
                        span: lines.span_of(written.span(), file),
                        bounds,
                        is_const: false,
                        const_ty: None,
                        default: None,
                    });
                    tree.ty = TySrc::Named(name);
                }
                params.push(tree);
            }
        }
    }
    let mut generics = generics_tree(&sig.generics, lines, file);
    generics.params.extend(anonymous);
    let param_lifetimes: Vec<usize> = sig
        .inputs
        .iter()
        .filter_map(|arg| match arg {
            syn::FnArg::Receiver(_) => None,
            syn::FnArg::Typed(typed) => Some(lifetime_positions(&typed.ty)),
        })
        .collect();
    let ret_elided = match &sig.output {
        syn::ReturnType::Default => false,
        syn::ReturnType::Type(_, ty) => outermost_lifetime_elided(ty),
    };
    FnTree {
        name: sig.ident.to_string(),
        name_span: lines.span_of(sig.ident.span(), file),
        visibility,
        receiver,
        params,
        ret: match &sig.output {
            syn::ReturnType::Default => TySrc::Unit,
            syn::ReturnType::Type(_, ty) => ty_src(ty, cfg),
        },
        // A reference written with its own lifetime, or one to a trait object that
        // carries one: `-> &(dyn StdError + Send + Sync + 'static)` writes its
        // lifetime inside the object, and rustc's elision rule does not apply to
        // it at all, so neither may the E0106 refusal.
        ret_written_lifetime: match &sig.output {
            syn::ReturnType::Type(_, ty) => return_writes_a_lifetime(ty),
            syn::ReturnType::Default => false,
        },
        ret_elided,
        param_lifetimes: if param_lifetimes.is_empty() { None } else { Some(param_lifetimes.into_boxed_slice()) },
        generics,
        where_clause: sig.generics.where_clause.is_some(),
        attrs,
        // An item in an `extern` block is unsafe to call however it is written.
        unsafety: sig.unsafety.is_some() || block.is_none(),
        abi: abi_of(sig.abi.as_ref()),
        foreign: block.is_none(),
        constness: sig.constness.is_some(),
        asyncness: sig.asyncness.is_some(),
        variadic: sig.variadic.is_some(),
        body: match (block, stripped_body) {
            (Some(written), None) => block_tree(written, lines, file),
            _ => BodyTree::default(),
        },
        body_span: stripped_body.map(Box::new),
    }
}

/// The ABI a signature names. A missing one is `extern "Rust"`; a bare `extern`
/// is `"C"`, which is what Rust means by it.
#[cfg(feature = "syn-frontend")]
fn abi_of(abi: Option<&syn::Abi>) -> Abi {
    match abi {
        None => Abi::Rust,
        Some(abi) => match abi.name.as_ref().map(|name| name.value()) {
            None => Abi::C,
            Some(name) if name == "C" => Abi::C,
            Some(name) => Abi::Named(Box::new(name)),
        },
    }
}

/// The name an `impl Trait` parameter's anonymous type parameter carries. It is
/// internal — every diagnostic names a parameter as "a type parameter" — and an
/// identifier cannot collide with it, because `impl Trait` is not one.
#[cfg(feature = "syn-frontend")]
fn anonymous_param_name(index: usize) -> String {
    format!("impl Trait#{index}")
}

#[cfg(feature = "syn-frontend")]
fn param_tree(pat: &syn::PatType, lines: &dyn SpanSource, file: FileId) -> ParamTree {
    use syn::spanned::Spanned;
    let cfg = lines.cfg_set();
    // `fn f(mut x: i32)` binds an assignable parameter; `fn f(x: i32)` binds one
    // rustc refuses to assign (E0384), so the flag is carried.
    let (name, mutable, mutability_span) = match pat.pat.as_ref() {
        syn::Pat::Ident(ident) if ident.subpat.is_none() => {
            (ident.ident.to_string(), ident.mutability.is_some(), ident.span())
        }
        other => ("pattern".to_owned(), false, other.span()),
    };
    ParamTree { name, mutable, ty: ty_src(&pat.ty, cfg), span: lines.span_of(mutability_span, file) }
}

/// One struct's or variant's fields, with `#[cfg]` decided per field: a field
/// whose predicate does not hold is not a field. Any other attribute a field
/// carries (none belongs there in this language) is appended to `extra` so the
/// item's own judgement refuses it by name rather than dropping it.
#[cfg(feature = "syn-frontend")]
fn fields_tree(
    fields: &syn::Fields,
    lines: &dyn SpanSource,
    file: FileId,
    cfg: &CfgSet,
    extra: &mut Attrs,
) -> (FieldsStyle, Vec<FieldTree>) {
    use syn::spanned::Spanned;
    let mut kept = |index: usize, field: &syn::Field, name: Option<String>| -> Option<FieldTree> {
        extra.list.extend(attrs_of(&field.attrs, cfg)?.into_list());
        Some(FieldTree {
            name,
            index: index as u32,
            ty: ty_src(&field.ty, Some(cfg)),
            span: lines.span_of(field.span(), file),
            visibility: vis_of(&field.vis),
        })
    };
    match fields {
        syn::Fields::Unit => (FieldsStyle::Unit, Vec::new()),
        syn::Fields::Named(named) => (
            FieldsStyle::Named,
            named
                .named
                .iter()
                .enumerate()
                .filter_map(|(index, field)| {
                    let name = field.ident.as_ref().map(|ident| ident.to_string());
                    kept(index, field, name)
                })
                .collect(),
        ),
        syn::Fields::Unnamed(unnamed) => (
            FieldsStyle::Tuple,
            unnamed
                .unnamed
                .iter()
                .enumerate()
                .filter_map(|(index, field)| kept(index, field, None))
                .collect(),
        ),
    }
}

/// The `#[derive(…)]` names on an item, each with the span the refusal of an
/// unknown derive points at. A derive list this build cannot read is left in the
/// item's [`Attrs`] instead, so the refusal names the attribute it met.
#[cfg(feature = "syn-frontend")]
fn derives_of(attrs: &[syn::Attribute], spans: &dyn SpanSource, file: FileId, cfg: &CfgSet) -> Vec<Derive> {
    use syn::spanned::Spanned;
    let mut derives = Vec::new();
    {
        let mut add = |list: &syn::MetaList, derives: &mut Vec<Derive>| {
            let parsed =
                list.parse_args_with(syn::punctuated::Punctuated::<syn::Path, syn::Token![,]>::parse_terminated);
            let Ok(paths) = parsed else { return };
            for path in paths {
                let segments: Vec<String> = path.segments.iter().map(|segment| segment.ident.to_string()).collect();
                let Some((name, qualifier)) = segments.split_last() else { continue };
                derives.push(Derive {
                    path: segments.join("::"),
                    name: name.clone(),
                    qualifier: qualifier.to_vec(),
                    span: spans.span_of(path.span(), file),
                });
            }
        };
        for attr in attrs {
            if let syn::Meta::List(list) = &attr.meta {
                if list.path.is_ident("derive") {
                    add(list, &mut derives);
                }
            }
        }
        // A derive may be written inside a `#[cfg_attr]` — the shape serde puts on
        // every type. When the predicate holds it is a derive like any other, and
        // when it does not there is none; either way it is decided here rather than
        // dropped, which is what an unread `cfg_attr` would do.
        for attr in attrs.iter().filter(|attr| attr.path().is_ident("cfg_attr")) {
            let parsed =
                attr.parse_args_with(syn::punctuated::Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated);
            let Ok(args) = parsed else { continue };
            let mut written = args.iter();
            let Ok(predicate) = written.next().map(cfg_expr).unwrap_or(Err(String::new())) else { continue };
            if !cfg.holds(&predicate) {
                continue;
            }
            for inner in written {
                if let syn::Meta::List(list) = inner {
                    if list.path.is_ident("derive") {
                        add(list, &mut derives);
                    }
                }
            }
        }
    }
    derives
}

/// What one `#[…]` run decided about the position it is written on.
#[cfg(feature = "syn-frontend")]
struct AttrRun {
    /// A `#[cfg]` in the run does not hold, so the position is not written.
    gated_out: bool,
    /// The attributes that survive, in source order. A `#[cfg]` is never one of
    /// them — it decides existence and is then gone, which is what rustc does — and
    /// neither is a `#[cfg_attr]`, which writes attributes or nothing. Whatever a
    /// `cfg_attr` writes is here under its own name, so a refusal names what was
    /// produced rather than the meta-attribute that produced it.
    carried: Vec<Attr>,
}

/// Judge one attribute against the build's cfgs, handing everything that survives
/// to `carry`, which answers `false` for a position it decides does not exist.
///
/// `cfg_attr` is a *meta*-attribute: its job is to write another attribute or
/// nothing, so it is expanded here and what it wrote is judged as though it had
/// been written — a `#[cfg]` inside one still decides existence, another
/// `cfg_attr` inside one is expanded again, and anything else is carried. An
/// attribute run this build cannot read is carried rather than assumed either way,
/// so a position that has no rule for it is refused by name instead of compiled as
/// if the attribute were absent.
#[cfg(feature = "syn-frontend")]
fn walk_attr(meta: &syn::Meta, cfg: Option<&CfgSet>, carry: &mut dyn FnMut(&syn::Meta) -> bool) -> bool {
    use syn::punctuated::Punctuated;
    match dotted(meta_path(meta)).as_str() {
        "cfg" => {
            let syn::Meta::List(list) = meta else { return carry(meta) };
            let Ok(inner) = list.parse_args::<syn::Meta>() else { return carry(meta) };
            match cfg_expr(&inner) {
                Ok(predicate) => cfg.is_none_or(|cfg| cfg.holds(&predicate)),
                Err(_) => carry(meta),
            }
        }
        "cfg_attr" => {
            let syn::Meta::List(list) = meta else { return carry(meta) };
            let Ok(args) = list.parse_args_with(Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated) else {
                return carry(meta);
            };
            let mut written = args.iter();
            let Some(predicate) = written.next().and_then(|first| cfg_expr(first).ok()) else { return carry(meta) };
            if !cfg.is_none_or(|cfg| cfg.holds(&predicate)) {
                return true;
            }
            written.all(|inner| walk_attr(inner, cfg, carry))
        }
        _ => carry(meta),
    }
}

/// What one `#[…]` run decided about the position it is written on.
#[cfg(feature = "syn-frontend")]
fn attr_run<'a>(metas: impl IntoIterator<Item = &'a syn::Meta>, cfg: Option<&CfgSet>) -> AttrRun {
    let mut run = AttrRun { gated_out: false, carried: Vec::new() };
    for meta in metas {
        let kept = walk_attr(meta, cfg, &mut |written| {
            run.carried.push(attr_of_meta(written));
            true
        });
        run.gated_out |= !kept;
    }
    run
}

/// Whether this attribute is a *lint level*, and so is inert where it stands: its
/// whole job is to say how loudly a diagnostic is reported, and a diagnostic is not
/// part of what a program runs.
///
/// The names, with what each one is able to move:
///
/// - `allow` — lowers a lint to silence, so the diagnostic it suppresses is all it
///   can change;
/// - `warn` — raises a lint to a warning, which fails no build;
/// - `deny` — raises a lint to an error, and this build has no lint that can fail a
///   compile, so there is nothing here to turn into one (the same reading
///   `classify_inner_attr` and the resolver's attribute table take);
/// - `forbid` — `deny` that no narrower scope may lower, which constrains other
///   lint attributes and still no code;
/// - `expect` — `allow` plus the assertion that the lint fires, a claim about
///   diagnostics and nothing else.
///
/// A statement is a position rustc accepts exactly this family on and no other:
/// under rustc 1.100.1 `#[allow(unused_mut)] let mut p = 1;`, `#[warn(unused)] let
/// x = 1;`, and the `deny`, `forbid` and `expect` spellings all build and print
/// what they print without the attribute, while `#[repr(C)]`, `#[inline]` and
/// `#[track_caller]` on a statement are errors — `the `repr(C)` attribute cannot be
/// used on statements`. So the line is drawn per name rather than by shape: a name
/// that is not in this list still refuses by name
/// (`a_lint_level_on_a_statement_is_dropped_and_an_effectful_one_refuses` holds that
/// direction), and adding one is the assertion that it changes nothing at run time — a decision
/// to take deliberately, since `#[track_caller]` decides what a panic prints and is
/// inert nowhere.
fn lint_level_attr(path: &str) -> bool {
    matches!(path, "allow" | "warn" | "deny" | "forbid" | "expect")
}

/// The sentence a statement carrying an attribute this build has no rule for is
/// refused with, written once for both front ends: the two trees are compared node
/// for node, and a fast tree that wrote its own wording would be a difference the
/// differential test reports as a defect.
fn stmt_attr_refusal(attr: &Attr) -> String {
    format!("the attribute `{}` on a statement", attr_text(attr))
}

/// The sentence a struct pattern's field carrying an attribute this build has no
/// rule for is refused with, written once for both front ends for the reason
/// [`stmt_attr_refusal`] is. A lint level is the only family that changes nothing
/// where it stands, and rustc answers a `repr(C)` there with `the `repr(C)`
/// attribute cannot be used on pattern fields` — same family, so the same refusal
/// rather than a field dropped as if the attribute were absent.
fn pattern_attr_refusal(attr: &Attr) -> String {
    format!("the attribute `{}` on a pattern field", attr_text(attr))
}

/// Whether the attributes written on this node keep it in the build: no
/// `#[cfg]` is `false` — however many `cfg_attr`s it was written inside — and a
/// `#[test]`/`#[bench]` item in a block is `#[cfg(test)]` too, so it is dropped
/// from a non-test build the same way a top-level one is. This is [`push_attrs`]'s
/// verdict for one node, for the positions items do not cover: a call argument, a
/// statement.
#[cfg(feature = "syn-frontend")]
fn cfg_keeps(lines: &dyn SpanSource, attrs: &[syn::Attribute]) -> bool {
    let cfg = lines.cfg_set();
    attrs.iter().all(|attr| {
        walk_attr(&attr.meta, cfg, &mut |meta| match dotted(meta_path(meta)).as_str() {
            "test" | "bench" => cfg.is_none_or(|cfg| cfg.holds(&Cfg::Name("test".to_owned()))),
            _ => true,
        })
    })
}

/// The attributes on one expression node, as `syn` carries them per variant:
/// a call argument's `#[cfg]` sits in the variant's own `attrs`, and every
/// other node either has none or is refused for carrying one downstream.
#[cfg(feature = "syn-frontend")]
fn expr_attrs(expr: &syn::Expr) -> Vec<syn::Attribute> {
    match expr {
        syn::Expr::Call(call) => call.attrs.clone(),
        syn::Expr::MethodCall(call) => call.attrs.clone(),
        syn::Expr::Binary(binary) => binary.attrs.clone(),
        syn::Expr::Unary(unary) => unary.attrs.clone(),
        syn::Expr::Cast(cast) => cast.attrs.clone(),
        syn::Expr::Reference(reference) => reference.attrs.clone(),
        syn::Expr::Paren(paren) => paren.attrs.clone(),
        syn::Expr::Group(group) => group.attrs.clone(),
        syn::Expr::Tuple(tuple) => tuple.attrs.clone(),
        syn::Expr::Array(array) => array.attrs.clone(),
        syn::Expr::Repeat(repeat) => repeat.attrs.clone(),
        syn::Expr::Index(index) => index.attrs.clone(),
        syn::Expr::Field(field) => field.attrs.clone(),
        syn::Expr::Struct(literal) => literal.attrs.clone(),
        syn::Expr::If(or_if) => or_if.attrs.clone(),
        syn::Expr::While(whilst) => whilst.attrs.clone(),
        syn::Expr::Loop(loop_) => loop_.attrs.clone(),
        syn::Expr::Match(match_) => match_.attrs.clone(),
        syn::Expr::Closure(closure) => closure.attrs.clone(),
        syn::Expr::Unsafe(unsafe_) => unsafe_.attrs.clone(),
        syn::Expr::Block(block) => block.attrs.clone(),
        syn::Expr::Return(return_) => return_.attrs.clone(),
        syn::Expr::Break(break_) => break_.attrs.clone(),
        syn::Expr::Continue(continue_) => continue_.attrs.clone(),
        syn::Expr::Assign(assign) => assign.attrs.clone(),
        syn::Expr::Range(range) => range.attrs.clone(),
        syn::Expr::Try(try_) => try_.attrs.clone(),
        syn::Expr::Await(await_) => await_.attrs.clone(),
        syn::Expr::Yield(yield_) => yield_.attrs.clone(),
        syn::Expr::Lit(lit) => lit.attrs.clone(),
        syn::Expr::Path(path) => path.attrs.clone(),
        syn::Expr::Let(let_) => let_.attrs.clone(),
        syn::Expr::Macro(macro_) => macro_.attrs.clone(),
        syn::Expr::Verbatim(_) => Vec::new(),
        _ => Vec::new(),
    }
}

#[cfg(feature = "syn-frontend")]
fn attrs_of(attrs: &[syn::Attribute], cfg: &CfgSet) -> Option<Attrs> {
    let mut list = Vec::with_capacity(attrs.len());
    push_attrs(attrs, cfg, &mut list)?;
    Some(Attrs::new(list))
}

/// The attributes one item carries once its `#[cfg]` is decided.
///
/// `None` means a `#[cfg]` on the item does not hold: the item does not exist, and
/// the caller drops it. `doc` and `derive` are not carried — a doc comment decides
/// nothing and a derive names a macro that [`derives_of`] reads — and a
/// `#[cfg_attr]` whose predicate holds contributes the attributes it wrote, each
/// judged as though it had been written there.
///
/// A `#[cfg]` this build cannot read is kept in the list rather than assumed true,
/// so the item is refused by name downstream instead of vanishing quietly.
#[cfg(feature = "syn-frontend")]
fn push_attrs(attrs: &[syn::Attribute], cfg: &CfgSet, list: &mut Vec<Attr>) -> Option<()> {
    for attr in attrs {
        let kept = walk_attr(&attr.meta, Some(cfg), &mut |meta| match dotted(meta_path(meta)).as_str() {
            "doc" | "derive" => true,
            // `#[test]` and `#[bench]` are rustc's `#[cfg(test)]` in disguise: the
            // item exists only in a test build, which is why a library built as a
            // dependency never lowers a `#[test]` body (anstyle's tests call `dbg!`).
            // In a test build the attribute is carried so the harness finds it.
            "test" | "bench" => {
                if !cfg.holds(&Cfg::Name("test".to_owned())) {
                    return false;
                }
                list.push(attr_of_meta(meta));
                true
            }
            _ => {
                list.push(attr_of_meta(meta));
                true
            }
        });
        if !kept {
            return None;
        }
    }
    Some(())
}

/// One attribute as written: its path, and its arguments as the token text a
/// diagnostic quotes.
#[cfg(feature = "syn-frontend")]
fn attr_of_meta(meta: &syn::Meta) -> Attr {
    use quote::ToTokens;
    match meta {
        syn::Meta::Path(path) => Attr { path: dotted(path), args: String::new() },
        syn::Meta::List(list) => Attr { path: dotted(&list.path), args: list.tokens.to_string() },
        syn::Meta::NameValue(pair) => Attr {
            path: dotted(&pair.path),
            args: format!("= {}", pair.value.to_token_stream()),
        },
    }
}

/// One attribute as a diagnostic names it: `repr(C)`, `inline`, `doc = "…"`.
#[cfg(feature = "syn-frontend")]
fn attr_text(attr: &Attr) -> String {
    match attr.args.as_str() {
        "" => attr.path.clone(),
        args if args.starts_with('=') => format!("{} {}", attr.path, args),
        args => format!("{}({})", attr.path, args),
    }
}

#[cfg(feature = "syn-frontend")]
fn meta_path(meta: &syn::Meta) -> &syn::Path {
    match meta {
        syn::Meta::Path(path) => path,
        syn::Meta::List(list) => &list.path,
        syn::Meta::NameValue(pair) => &pair.path,
    }
}

/// A `cfg` predicate, read from the meta the source wrote. `Err` is a predicate
/// this build cannot evaluate, carrying why: it becomes a refusal naming the
/// reason rather than an assumption, because a predicate decided wrongly picks
/// the wrong arm of a program and says nothing.
#[cfg(feature = "syn-frontend")]
fn cfg_expr(meta: &syn::Meta) -> Result<Cfg, String> {
    use syn::punctuated::Punctuated;
    match meta {
        syn::Meta::Path(path) => Ok(Cfg::Name(dotted(path))),
        syn::Meta::NameValue(pair) => {
            let key = dotted(&pair.path);
            // `version = "1.60"` asks which reference compiler is compiling this.
            // This build cannot answer for rustc's releases, and rustc's own answer
            // is a nightly-only feature rather than a `true` or a `false`, so the
            // predicate is refused instead of folded to the `false` a wrong answer
            // would take.
            if key == "version" {
                return Err(
                    "`version` asks which reference compiler this is, which a build cannot answer about itself"
                        .to_owned(),
                );
            }
            match &pair.value {
                syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(text), .. }) => {
                    Ok(Cfg::Key(key, text.value()))
                }
                syn::Expr::Path(path) if path.qself.is_none() => Ok(Cfg::Key(key, dotted(&path.path))),
                other => Err(format!("the value `{}` is not a string or a name", quote::ToTokens::to_token_stream(other))),
            }
        }
        syn::Meta::List(list) => {
            let name = dotted(&list.path);
            let args = list
                .parse_args_with(Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated)
                .map_err(|err| format!("`{name}(…)` could not be read, because {err}"))?;
            let mut parts = Vec::with_capacity(args.len());
            for argument in &args {
                parts.push(cfg_expr(argument)?);
            }
            match name.as_str() {
                "all" => Ok(Cfg::All(parts)),
                "any" => Ok(Cfg::Any(parts)),
                "not" => match parts.as_slice() {
                    [one] => Ok(Cfg::Not(Box::new(one.clone()))),
                    _ => Err(format!("`not(…)` takes exactly one predicate and {} were written", parts.len())),
                },
                other => Err(format!("`{other}(…)` is not a predicate this build reads (`all`, `any` and `not` are)")),
            }
        }
    }
}

/// The two span sources the item mapper needs: a real file's line index, or one
/// invocation's span for every node of a macro's output.
#[cfg(feature = "syn-frontend")]
trait SpanSource {
    fn span_of(&self, span: proc_macro2::Span, file: FileId) -> Span;

    /// The `BodySpan` of a body this front end stripped out before parsing: the
    /// block's braces in the file, when the block is one of the padded `{}`s
    /// [`strip_fn_bodies`] left behind. `None` for a body parsed whole (a macro's
    /// output, or a file the stripper refused), whose tree is built eagerly.
    fn stripped_body_span(&self, _block: &syn::Block, _file: FileId) -> Option<BodySpan> {
        None
    }

    /// Whether this attempt is a per-body [`parse_body`] re-parse, where the
    /// file's own `{}` padding must not be re-stripped: the slice *is* a body.
    fn eager_bodies(&self) -> bool {
        false
    }

    /// Whether a `#[cfg]` written on this node holds for this build.
    /// `SpanMap` (macro output) answers `true`: its items were already
    /// cfg-filtered before expansion, so nothing in them is gated again.
    fn cfg_holds(&self, _cfg: &Cfg) -> bool {
        true
    }

    /// The cfg set items lowered through this source are decided against: a
    /// real file's set (features included), where a nested item's own
    /// `#[cfg]` is judged by the same build that filtered the statement.
    /// `None` is the host set.
    fn cfg_set(&self) -> Option<&CfgSet> {
        None
    }
}

#[cfg(feature = "syn-frontend")]
impl SpanSource for LineIndex<'_> {
    fn span_of(&self, span: proc_macro2::Span, file: FileId) -> Span {
        LineIndex::span_of(self, span, file)
    }

    fn stripped_body_span(&self, block: &syn::Block, file: FileId) -> Option<BodySpan> {
        if self.eager {
            return None;
        }
        // Only a block `strip_fn_bodies` padded (no statements, a brace span of
        // at least two bytes — a genuinely empty `{}` in the source is its own
        // span and re-reads as the same empty body, so it is carried the same
        // way) is deferred. An empty block from any other cause keeps its tree.
        if !block.stmts.is_empty() {
            return None;
        }
        // `DelimSpan::join()` is the whole `{ ... }`: its start is the open
        // brace, its end is just past the close — exactly the body span.
        let brace = block.brace_token.span.join();
        let lo = self.offset(brace.start().line, brace.start().column);
        let hi = self.offset(brace.end().line, brace.end().column);
        // A trait declaration's synthetic empty block (no default body) has
        // the default brace span, whose start and end coincide: `hi == lo`
        // here, and it is refused by this guard rather than claimed.
        if hi < lo + 2 || hi > self.src.len() {
            return None;
        }
        // The stripped text inside the braces is spaces, newlines and the one
        // sentinel comment: a block that is not that shape was never stripped.
        let inside = &self.src[lo + 1..hi - 1];
        let padded = inside.bytes().all(|b| b == b' ' || b == b'\n' || b == b'\r' || b == b'\t');
        if !padded && !inside.starts_with(BODY_SENTINEL) {
            return None;
        }
        Some(BodySpan { file, lo: lo as u32, hi: hi as u32 })
    }

    fn eager_bodies(&self) -> bool {
        self.eager
    }

    fn cfg_holds(&self, cfg: &Cfg) -> bool {
        self.cfg.holds(cfg)
    }

    fn cfg_set(&self) -> Option<&CfgSet> {
        Some(&self.cfg)
    }
}

#[cfg(feature = "syn-frontend")]
struct SpanMap<'a>(Span, Option<&'a CfgSet>);

#[cfg(feature = "syn-frontend")]
impl SpanMap<'_> {
    /// Output no statement of which is filtered: a tree walked for its
    /// expressions, where a `#[…]` run is carried rather than decided.
    fn plain(span: Span) -> SpanMap<'static> {
        SpanMap(span, None)
    }
}

#[cfg(feature = "syn-frontend")]
impl SpanSource for SpanMap<'_> {
    fn span_of(&self, _span: proc_macro2::Span, _file: FileId) -> Span {
        self.0
    }

    /// rustc judges a `#[cfg]` in a macro's output against the crate's own set: a
    /// transcriber's `#[cfg(feature = "logging")] { … }` is dead when the feature is
    /// off, exactly as the same block written in source is. `None` here kept every
    /// gated statement an arm wrote.
    fn cfg_set(&self) -> Option<&CfgSet> {
        self.1
    }
}

/// One item, positioned at the span source it came from. `None` means its own
/// `#[cfg]` does not hold, so the item is not part of this crate.
#[cfg(feature = "syn-frontend")]
fn item_tree(item: &syn::Item, lines: &dyn SpanSource, file: FileId, cfg: &CfgSet) -> Option<ItemTree> {
    let mut tree = item_tree_spans(item, lines, file, cfg)?;
    tree.origin = None;
    Some(tree)
}

/// One parsed item that a macro produced: every span is the invocation's.
#[cfg(feature = "syn-frontend")]
fn item_tree_at(item: &syn::Item, at: Span, cfg: &CfgSet) -> Option<ItemTree> {
    let mut tree = item_tree_spans(item, &SpanMap(at, Some(cfg)), at.file, cfg)?;
    tree.origin = None;
    Some(tree)
}

/// A path as written, `::` between its segments: how a refusal names an
/// attribute it could not honour, and how a derive names its trait.
#[cfg(feature = "syn-frontend")]
fn dotted(path: &syn::Path) -> String {
    path.segments.iter().map(|segment| segment.ident.to_string()).collect::<Vec<_>>().join("::")
}

/// The attributes written on an item, whichever kind it is.
#[cfg(feature = "syn-frontend")]
fn written_attrs(item: &syn::Item) -> &[syn::Attribute] {
    match item {
        syn::Item::Const(item) => &item.attrs,
        syn::Item::Enum(item) => &item.attrs,
        syn::Item::ExternCrate(item) => &item.attrs,
        syn::Item::Fn(item) => &item.attrs,
        syn::Item::ForeignMod(item) => &item.attrs,
        syn::Item::Impl(item) => &item.attrs,
        syn::Item::Macro(item) => &item.attrs,
        syn::Item::Mod(item) => &item.attrs,
        syn::Item::Static(item) => &item.attrs,
        syn::Item::Struct(item) => &item.attrs,
        syn::Item::Trait(item) => &item.attrs,
        syn::Item::TraitAlias(item) => &item.attrs,
        syn::Item::Type(item) => &item.attrs,
        syn::Item::Union(item) => &item.attrs,
        syn::Item::Use(item) => &item.attrs,
        _ => &[],
    }
}

/// A macro's output, parsed into items positioned at the invocation. A `#[cfg]`
/// an expansion writes is decided here too: a macro that expands to one shape per
/// target (`itoa`'s pointer-width arms) produces only the items this build has.
#[cfg(feature = "syn-frontend")]
pub fn parse_items(tokens: &str, at: Span, cfg: &CfgSet) -> Result<Vec<ItemTree>, String> {
    // Deliberately unstripped: this text has no file behind it (a macro's or a
    // derive's output), so there is nothing to re-read a body from. The driver
    // keeps these few bodies in their trees — derives are small, and a macro
    // that writes a crate of functions is bounded by the expansion limits.
    let file: syn::File = syn::parse_str(tokens).map_err(|err| err.to_string())?;
    Ok(file.items.iter().flat_map(|item| match item {
        // An `extern` block a macro wrote is positioned at the invocation, like
        // every other item the expansion carries.
        syn::Item::ForeignMod(block) => foreign_trees(block, &SpanMap(at, Some(cfg)), at.file, cfg),
        _ => item_tree_at(item, at, cfg).into_iter().collect(),
    }).collect())
}

/// A file's own text, parsed into items positioned at the file's own offsets.
///
/// [`parse_items`] positions an expansion's output at its invocation, because that
/// output has no file behind it. A `mod name;` a macro wrote is not that: the text
/// is `src/de/mod.rs`, a file a reader can open, and every item in it has a line of
/// its own. Positioning the whole file at the invocation gives every item one span,
/// which is one identity — and spans are what this build pairs a body's items with
/// the body that declared them, so a `struct` inside one of those functions is
/// recorded as declared by whichever function the pairing happened to reach last.
///
/// The returned attributes are the file's own header, decided against this crate's
/// cfg set: a file whose `#![cfg]` does not hold contributes no items and no
/// attributes, exactly as [`SynFrontend::parse_file`] answers it.
#[cfg(feature = "syn-frontend")]
pub fn parse_items_in(file: FileId, text: &str, cfg: &CfgSet) -> Result<(Vec<ItemTree>, Vec<String>), String> {
    // Stripped and packed the way the front end reads a file: the bodies are the
    // driver's to re-read from the slice their span names, and both rewrite the
    // text to the same length with the same newlines, so every span here is the
    // source's own byte.
    let stripped = strip_fn_bodies(text);
    let packed = pack_big_const_arrays(&stripped);
    let ast: syn::File = syn::parse_str(&packed).map_err(|err| err.to_string())?;
    let mut resolved = Vec::new();
    if push_attrs(&ast.attrs, cfg, &mut resolved).is_none() {
        return Ok((Vec::new(), Vec::new()));
    }
    let attrs = resolved.into_iter().map(|attr| attr.path).collect();
    let lines = LineIndex::new(&packed).with_cfg(cfg.clone());
    Ok((ast.items.iter().flat_map(|item| item_trees(item, &lines, file, cfg)).collect(), attrs))
}

/// A list of `impl` items, parsed from the text of an expansion. `syn` reads an
/// `impl` block's item list only through a `syn::ItemImpl`, so an expansion is
/// parsed item by item rather than re-parsed as a file and read back out.
#[cfg(feature = "syn-frontend")]
struct ImplItemsReader(Vec<syn::ImplItem>);

#[cfg(feature = "syn-frontend")]
impl syn::parse::Parse for ImplItemsReader {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let mut items = Vec::new();
        while !input.is_empty() {
            items.push(input.parse::<syn::ImplItem>()?);
        }
        Ok(ImplItemsReader(items))
    }
}

/// What a macro wrote at item position inside an `impl` block, read as the
/// block's own items and positioned at the invocation: the same
/// [`impl_items`] reading a written block gets, so a produced method is a
/// method of the block and nothing sets it apart from one written there.
#[cfg(feature = "syn-frontend")]
fn parse_impl_items(tokens: &str, at: Span, cfg: &CfgSet) -> Result<ImplItems, String> {
    let read = syn::parse_str::<ImplItemsReader>(tokens).map_err(|err| err.to_string())?;
    Ok(impl_items(&read.0, &SpanMap(at, Some(cfg)), at.file, cfg))
}

/// One item written in real source text, at real spans: the text is an item's
/// own bytes (a nested item a body declares), `at` is where those bytes sit in
/// `at.file`, and the tree's spans are file-absolute. The fast body parser
/// delegates a nested item here rather than growing a second item grammar: its
/// span arithmetic is the `syn` line index's, rebased by the item's offset —
/// the same walk [`parse_body_in`] + [`rebase_body`] apply to a whole body, so
/// the two front ends build the same tree for the same bytes.
#[cfg(feature = "syn-frontend")]
pub fn parse_item_spanned(text: &str, at: Span, cfg: &CfgSet) -> Result<ItemTree, String> {
    let lines = LineIndex::at(text, true).with_cfg(cfg.clone());
    let file: syn::File = syn::parse_file(text).map_err(|err| err.to_string())?;
    let item = file.items.into_iter().next().ok_or_else(|| "no item in the text".to_owned())?;
    let tree = item_tree_spans(&item, &lines, at.file, cfg).ok_or_else(|| "the item's own `#[cfg]` does not hold".to_owned())?;
    // One statement in a wrapper body, rebased by the same walk a re-read body
    // takes, then unwrapped: the offset arithmetic lives in exactly one place.
    let mut wrap = BodyTree::new(BodyInner {
        stmts: vec![StmtTree { span: tree.span, form: StmtForm::Item(Box::new(tree)) }],
        tail: None,
    });
    rebase_body(&mut wrap, at.lo);
    match std::mem::take(&mut wrap.stmts).into_iter().next() {
        Some(StmtTree { form: StmtForm::Item(tree), .. }) => Ok(*tree),
        _ => Err("the item did not survive its rebase".to_owned()),
    }
}

/// Every item `body` itself declares — in its statements, and in the blocks and
/// closures those carry — and none of the items the bodies of those items
/// declare, which belong to the item that wrote them and get a walk of their own.
/// The driver hoists them to the enclosing module (see [`StmtForm::Item`]) and
/// records which body declared each, which is the scope rustc gives a block's
/// items; cloning keeps this a read, so the body a caller parsed only to look
/// inside it can be dropped whole.
pub fn nested_items_here(body: &BodyTree) -> Vec<ItemTree> {
    let mut out = Vec::new();
    walk_nested_items(body, &mut |item, _| out.push(item.clone()), &mut |_, _| {});
    out
}

/// The same walk, with the block each item is written in: the span of the
/// innermost block *expression* that holds it, and `None` for an item declared
/// at the body's own top level.
///
/// rustc gives a block's items that block's scope, so two statements that each
/// invoke a macro declaring `FN` are two declarations, and neither sees the
/// other's. The block a macro expanded to is the node its items came from, so
/// its span is the identity a later phase compares against — the span the item
/// and the block were expanded at, not the item's own.
pub fn nested_items_scoped(body: &BodyTree) -> Vec<(ItemTree, Option<Span>)> {
    let mut out = Vec::new();
    walk_nested_items(body, &mut |item, block| out.push((item.clone(), block)), &mut |_, _| {});
    out
}

/// The `use` declarations a body writes, with the block each one is written in.
///
/// rustc gives a block's imports the block's scope, so an item the same block
/// declares sees them — in its signature and in its body — and no name outside the
/// block does. Those imports are **statements**, not items, so they never reach the
/// item registration that every other block-scoped name goes through, and a caller
/// that needs them has to be handed them here.
pub fn nested_uses_scoped(body: &BodyTree) -> Vec<(UseLeaf, Option<Span>)> {
    let mut out = Vec::new();
    walk_nested_items(body, &mut |_, _| {}, &mut |leaf, block| out.push((leaf.clone(), block)));
    out
}

fn walk_nested_items(body: &BodyTree, each: &mut impl FnMut(&ItemTree, Option<Span>), each_use: &mut impl FnMut(&UseLeaf, Option<Span>)) {
    fn from_item(item: &ItemTree, block: Option<Span>, each: &mut impl FnMut(&ItemTree, Option<Span>), _each_use: &mut impl FnMut(&UseLeaf, Option<Span>)) {
        // The walk stops at the declaration: what is inside the item is the item's
        // own body — or its own module's list — and the driver walks that one when
        // it reaches the item, one scope deeper.
        each(item, block);
    }
    fn from_body(b: &BodyTree, at: Option<Span>, each: &mut impl FnMut(&ItemTree, Option<Span>), each_use: &mut impl FnMut(&UseLeaf, Option<Span>)) {
        for stmt in &b.stmts {
            match &stmt.form {
                StmtForm::Item(item) => from_item(item, at, each, each_use),
                StmtForm::Use(leaves) => {
                    for leaf in leaves {
                        each_use(leaf, at);
                    }
                }
                StmtForm::Let(l) => {
                    if let Some(init) = &l.init {
                        from_expr(init, at, each, each_use);
                    }
                }
                StmtForm::LetPat(l) => {
                    from_expr(&l.init, at, each, each_use);
                    if let Some(otherwise) = &l.otherwise {
                        from_expr(otherwise, at, each, each_use);
                    }
                }
                StmtForm::Expr(e) => from_expr(e, at, each, each_use),
                _ => {}
            }
        }
        if let Some(tail) = &b.tail {
            from_expr(tail, at, each, each_use);
        }
    }
    fn from_expr(e: &ExprTree, at: Option<Span>, each: &mut impl FnMut(&ItemTree, Option<Span>), each_use: &mut impl FnMut(&UseLeaf, Option<Span>)) {
        match &e.kind {
            ExprKind::Call(c) => {
                for a in &c.args {
                    from_expr(a, at, each, each_use);
                }
            }
            ExprKind::Field(f) => from_expr(&f.base, at, each, each_use),
            ExprKind::StructLit(s) => {
                for (_, value, _) in &s.fields {
                    from_expr(value, at, each, each_use);
                }
                if let Some(value) = &s.rest {
                    from_expr(value, at, each, each_use);
                }
            }
            ExprKind::Unary(_, inner) => from_expr(inner, at, each, each_use),
            ExprKind::Binary(_, l, r) => {
                from_expr(l, at, each, each_use);
                from_expr(r, at, each, each_use);
            }
            ExprKind::Ref { inner, .. } | ExprKind::AddrOfRaw { inner, .. } => from_expr(inner, at, each, each_use),
            ExprKind::Array { elements } => {
                for a in elements {
                    from_expr(a, at, each, each_use);
                }
            }
            ExprKind::Tuple(items) => {
                for a in items {
                    from_expr(a, at, each, each_use);
                }
            }
            ExprKind::Repeat { value, len, .. } => {
                from_expr(value, at, each, each_use);
                from_expr(len, at, each, each_use);
            }
            ExprKind::VecLit { elements, repeat } => {
                for a in elements {
                    from_expr(a, at, each, each_use);
                }
                if let Some(repeat) = repeat {
                    from_expr(repeat, at, each, each_use);
                }
            }
            ExprKind::Index { base, index } => {
                from_expr(base, at, each, each_use);
                from_expr(index, at, each, each_use);
            }
            ExprKind::IndexAssign { base, index, value } => {
                from_expr(base, at, each, each_use);
                from_expr(index, at, each, each_use);
                from_expr(value, at, each, each_use);
            }
            ExprKind::DerefAssign { place, value } => {
                from_expr(place, at, each, each_use);
                from_expr(value, at, each, each_use);
            }
            ExprKind::FieldAssign(payload) => {
                from_expr(&payload.base, at, each, each_use);
                from_expr(&payload.value, at, each, each_use);
            }
            ExprKind::Unsafe(inner) => from_expr(inner, at, each, each_use),
            ExprKind::Cast(c) => from_expr(&c.value, at, each, each_use),
            ExprKind::Range { start, end, .. } => {
                if let Some(x) = start {
                    from_expr(x, at, each, each_use);
                }
                if let Some(x) = end {
                    from_expr(x, at, each, each_use);
                }
            }
            ExprKind::For(f) => {
                from_expr(&f.iter, at, each, each_use);
                from_body(&f.body, at, each, each_use);
            }
            ExprKind::MethodCall(m) => {
                from_expr(&m.receiver, at, each, each_use);
                for a in &m.args {
                    from_expr(a, at, each, each_use);
                }
            }
            ExprKind::Closure(c) => from_expr(&c.body, at, each, each_use),
            ExprKind::Match(m) => {
                from_expr(&m.scrutinee, at, each, each_use);
                for arm in &m.arms {
                    if let Some(guard) = &arm.guard {
                        from_expr(guard, at, each, each_use);
                    }
                    from_expr(&arm.body, at, each, each_use);
                }
            }
            ExprKind::If(i) => {
                from_expr(&i.cond, at, each, each_use);
                from_body(&i.then, at, each, each_use);
                if let Some(otherwise) = &i.otherwise {
                    from_expr(otherwise, at, each, each_use);
                }
            }
            ExprKind::While(w) => {
                from_expr(&w.cond, at, each, each_use);
                from_body(&w.body, at, each, each_use);
            }
            ExprKind::Loop(l) => from_body(&l.body, at, each, each_use),
            ExprKind::Block(b) => from_body(b, Some(e.span), each, each_use),
            ExprKind::Return(Some(inner)) => from_expr(inner, at, each, each_use),
            ExprKind::Try(inner) => from_expr(inner, at, each, each_use),
            ExprKind::Assign(a) => from_expr(&a.value, at, each, each_use),
            ExprKind::Macro(m) => {
                if let Some(first) = &m.first {
                    from_expr(first, at, each, each_use);
                }
                for a in &m.args {
                    from_expr(a, at, each, each_use);
                }
            }
            ExprKind::Fmt(f) => {
                if let FmtTarget::Writer(inner) = &f.target {
                    from_expr(inner, at, each, each_use);
                }
                for piece in &f.pieces {
                    if let FmtPiece::Arg { expr: inner, .. } = piece {
                        from_expr(inner, at, each, each_use);
                    }
                }
            }
            _ => {}
        }
    }
    from_body(body, None, each, each_use);
}

#[cfg(feature = "syn-frontend")]
fn item_tree_spans(item: &syn::Item, spans: &dyn SpanSource, file: FileId, cfg: &CfgSet) -> Option<ItemTree> {
    use quote::ToTokens;
    use syn::spanned::Spanned;
    // Every item kind's attributes are decided here, so no kind can keep the
    // blanket refusal the first shape had: `#[inline]` on a function and
    // `#[rustfmt::skip]` on a module are the same decision.
    let attrs = attrs_of(written_attrs(item), cfg)?;
    let kind = kind_of(item);
    Some(ItemTree {
        span: spans.span_of(item.span(), file),
        scope: None,
        dir: None,
        kind,
        // Only a `macro_rules!` definition and an item-level macro invocation are
        // ever read as tokens — a matcher needs token trees, and everything else
        // is read as the typed tree built below. Keeping `to_token_stream()` for
        // every item held a second copy of the crate, with an identifier or
        // literal string inside it for every name written, for no reader.
        tokens: match kind {
            ItemKind::MacroDef | ItemKind::MacroCall => {
                let tokens = item.to_token_stream();
                if tokens.is_empty() { None } else { Some(Box::new(tokens)) }
            }
            _ => None,
        },
        attrs: attrs.clone(),
        data: match item {
            syn::Item::Fn(f) => {
                ItemData::Fn(fn_tree_of_sig(&f.sig, attrs, vis_of(&f.vis), Some(&f.block), spans, file))
            }
            syn::Item::Struct(s) => ItemData::Struct(struct_tree(s, attrs, spans, file, cfg)),
            syn::Item::Union(u) => ItemData::Union(union_tree(u, attrs, spans, file, cfg)),
            syn::Item::Enum(e) => ItemData::Enum(enum_tree(e, attrs, spans, file, cfg)),
            syn::Item::Trait(t) => ItemData::Trait(trait_tree(t, attrs, spans, file, cfg)),
            syn::Item::Impl(i) => ItemData::Impl(Box::new(impl_tree(i, attrs, spans, file, cfg))),
            syn::Item::Mod(m) => ItemData::Mod(mod_tree(m, attrs, spans, file, cfg)),
            syn::Item::Use(u) => ItemData::Use(use_tree(u, attrs, spans, file)),
            syn::Item::Const(c) => ItemData::Const(item_const(c, attrs.clone(), spans, file)),
            syn::Item::Static(st) => ItemData::Const(item_static(st, attrs.clone(), spans, file)),
            syn::Item::Type(t) => ItemData::TypeAlias(type_alias_tree(t, spans, file)),
            syn::Item::Macro(m) => ItemData::Macro(match &m.ident {
                // A definition carries its name where an invocation carries its
                // path: `macro_rules! name { … }` names `name`.
                Some(name) if m.mac.path.is_ident("macro_rules") => name.to_string(),
                _ => m.mac.path.segments.iter().map(|seg| seg.ident.to_string()).collect::<Vec<_>>().join("::"),
            }),
            syn::Item::ExternCrate(extern_crate) => {
                let krate = extern_crate.ident.to_string();
                let bind = extern_crate.rename.as_ref().map(|(_, alias)| alias.to_string()).unwrap_or_else(|| krate.clone());
                ItemData::ExternCrate { krate, bind, vis: vis_of(&extern_crate.vis) }
            }
            _ => ItemData::Other,
        },
        origin: None,
    })
}

/// The items one parsed item stands for. One, except an `extern` block: its
/// declarations are items of their own — each has its own name, its own span and
/// its own def row — so a block is flattened here rather than carried as a
/// container no later phase has a shape for.
#[cfg(feature = "syn-frontend")]
fn item_trees(item: &syn::Item, lines: &dyn SpanSource, file: FileId, cfg: &CfgSet) -> Vec<ItemTree> {
    match item {
        syn::Item::ForeignMod(block) => foreign_trees(block, lines, file, cfg),
        _ => item_tree(item, lines, file, cfg).into_iter().collect(),
    }
}

/// One `extern "…" { … }` block, as one item per declaration.
///
/// A block's own attributes reach each of its declarations: `#[cfg]` decides
/// whether the block exists at all, and an attribute that decides how the block
/// is linked (`#[link]`) is one this build does not honour, so it is carried to
/// the declaration it is refused at rather than dropped with the container.
#[cfg(feature = "syn-frontend")]
fn foreign_trees(block: &syn::ItemForeignMod, lines: &dyn SpanSource, file: FileId, cfg: &CfgSet) -> Vec<ItemTree> {
    use syn::spanned::Spanned;
    let Some(block_attrs) = attrs_of(&block.attrs, cfg) else { return Vec::new() };
    let mut out = Vec::new();
    for item in &block.items {
        let span = lines.span_of(item.span(), file);
        let syn::ForeignItem::Fn(declaration) = item else {
            // A `static` or a type alias in an `extern` block is a C-ABI form this
            // build does not implement, and it is refused by name at its own span.
            out.push(ItemTree { span, scope: None, dir: None, kind: ItemKind::Foreign, tokens: None, attrs: Attrs::default(), data: ItemData::Other, origin: None });
            continue;
        };
        let Some(own) = attrs_of(&declaration.attrs, cfg) else { continue };
        let mut attrs = block_attrs.clone();
        attrs.list.extend(own.into_list());
        // The declaration's own visibility is carried so registration can refuse
        // it: rustc forbids a qualifier here (`E0449`), because a declaration names
        // another object's symbol and exports nothing.
        let mut tree = fn_tree_of_sig(&declaration.sig, attrs.clone(), vis_of(&declaration.vis), None, lines, file);
        // The ABI is written once on the block, not on each declaration inside it.
        tree.abi = abi_of(Some(&block.abi));
        out.push(ItemTree { span, scope: None, dir: None, kind: ItemKind::Fn, tokens: None, attrs, data: ItemData::Fn(tree), origin: None });
    }
    out
}

/// One bound as source wrote it. The parenthesised form is how the call traits
/// are written: `Fn(A) -> B` is a bound with a signature, not a bound naming a
/// type, and any other trait written that way is a shape this build does not
/// have. A lifetime bound is carried for the refusal everywhere but `'static`,
/// which every type a binding here can name satisfies.
#[cfg(feature = "syn-frontend")]
fn bound_tree(bound: &syn::TypeParamBound, cfg: Option<&CfgSet>) -> BoundTree {
    match bound {
        syn::TypeParamBound::Trait(trait_bound) => {
            let name = trait_bound.path.segments.iter().map(|seg| seg.ident.to_string()).collect::<Vec<_>>().join("::");
            // `?Sized`: the modifier is the bound's whole meaning here.
            if matches!(trait_bound.modifier, syn::TraitBoundModifier::Maybe(_)) {
                return BoundTree::Maybe(name);
            }
            // `for<'de> Deserialize<'de>`: a binder over lifetimes this build
            // erases. The bound is the trait it names, and the binder is kept as
            // the shape that carries it, because "for every lifetime" is a promise
            // an impl that names one concrete lifetime does not make.
            let binder = trait_bound.lifetimes.is_some();
            match trait_bound.path.segments.last().map(|segment| &segment.arguments) {
                Some(syn::PathArguments::Parenthesized(arguments)) => {
                    let params = arguments.inputs.iter().map(|ty| ty_src(ty, cfg)).collect();
                    let ret = match &arguments.output {
                        syn::ReturnType::Default => TySrc::Unit,
                        syn::ReturnType::Type(_, ty) => ty_src(ty, cfg),
                    };
                    match name.as_str() {
                        "Fn" | "FnMut" | "FnOnce" => BoundTree::Call { name, params, ret },
                        _ => BoundTree::Unsupported(format!("the bound `{}`", quote::quote!(#trait_bound))),
                    }
                }
                // Two shapes of argument are read here, and they are told apart
                // rather than mixed: `I: IntoIterator<Item = Comparator>` binds an
                // associated type, and `C: Carrier<K>` passes a type positionally.
                // A list that mixes them, or names a lifetime, is a shape this
                // build does not read, and is named rather than truncated.
                Some(syn::PathArguments::AngleBracketed(arguments)) if !arguments.args.is_empty() => {
                    let mut types: Vec<TySrc> = Vec::new();
                    let mut bindings: Vec<(String, TySrc)> = Vec::new();
                    let mut read = true;
                    // A list may write both (`I: Add<I, Output = I>`): the
                    // positional arguments pick the instantiation and the
                    // bindings say what its associated types are. rustc reads
                    // them as one bound, so they are told apart, not mixed.
                    for argument in arguments
                        .args
                        .iter()
                        .filter(|argument| !matches!(argument, syn::GenericArgument::Lifetime(_)))
                    {
                        match argument {
                            syn::GenericArgument::Type(ty) => types.push(ty_src(ty, cfg)),
                            syn::GenericArgument::AssocType(binding) => {
                                bindings.push((binding.ident.to_string(), ty_src(&binding.ty, cfg)))
                            }
                            // A trait with a const parameter: `B: CheckHasIterator<true>`
                            // carries a value in a value slot, and the positional list
                            // holds types *and* values — the same list `arg_of` reads by
                            // slot when the bound is applied. Read here as a type it made
                            // the whole bound unsupported, which is how `quote`'s
                            // `CheckHasIterator<true>` bounds were refused.
                            syn::GenericArgument::Const(expr) => match const_arg_src(expr, cfg) {
                                Some(src) => types.push(src),
                                None => read = false,
                            },
                            _ => read = false,
                        }
                    }
                    match (read, types.is_empty(), bindings.is_empty()) {
                        // A list that held only lifetimes names no argument at all
                        // once they are erased: `V: Visitor<'de>` is `V: Visitor`,
                        // and `Tr<'de>` is `Tr`. Reading it as an argument-less
                        // trait is the erasure this build applies everywhere else
                        // to a type path, and it is what keeps every bound serde
                        // writes out of the unsupported set.
                        (true, false, _) if binder => BoundTree::HigherRanked { name, args: types, bindings },
                        (true, false, _) => BoundTree::Applied { name, args: types, bindings },
                        (true, true, false) if binder => BoundTree::HigherRanked { name, args: Vec::new(), bindings },
                        (true, true, false) => BoundTree::Assoc { name, bindings },
                        (true, true, true) if binder => BoundTree::HigherRanked { name, args: Vec::new(), bindings: Vec::new() },
                        (true, true, true) => BoundTree::Trait(name),
                        _ => BoundTree::Unsupported(format!("the bound `{}`", quote::quote!(#trait_bound))),
                    }
                }
                _ if binder => BoundTree::HigherRanked { name, args: Vec::new(), bindings: Vec::new() },
                _ => BoundTree::Trait(name),
            }
        }
        syn::TypeParamBound::Lifetime(lifetime) if lifetime.ident == "static" => BoundTree::Static,
        // `T: 'a`: every lifetime is erased here, so the bound says nothing this
        // build can check. It is carried by name so a reader of the tree can see it
        // was written, and no phase refuses it.
        syn::TypeParamBound::Lifetime(lifetime) => BoundTree::Lifetime(quote::quote!(#lifetime).to_string()),
        other => BoundTree::Unsupported(quote::quote!(#other).to_string()),
    }
}

/// One generic parameter list, mapped. A lifetime parameter is erased here, because
/// the language's use of it is a borrow-checking promise this build does not check;
/// a const-generic parameter or a bound this build does not resolve is carried as a
/// name for the refusal rather than dropped: a dropped parameter is a type variable
/// every later phase would mistake for a missing type.
/// Whether a `const` parameter names `usize`, the one const type this build
/// reads: an array length is a `usize`, and a const of any other type would be a
/// value no shape here consumes.
/// One written type-argument-list entry: a type, a constant (`Cell<T, 3>`), a
/// const parameter by name (`Cell<T, N>`), or `None` for the two spellings this
/// build drops — a lifetime, which it erases.
#[cfg(feature = "syn-frontend")]
fn generic_arg_src(argument: &syn::GenericArgument, cfg: Option<&CfgSet>) -> Option<TySrc> {
    match argument {
        syn::GenericArgument::Type(ty) => Some(ty_src(ty, cfg)),
        syn::GenericArgument::Const(expr) => const_arg_src(expr, cfg),
        _ => None,
    }
}

/// The value a const argument wrote: an integer literal, a `bool` literal, the
/// name of a const parameter, or a constant expression in braces
/// (`{ u128::MAX_STR_LEN - 16 }`, `{ 2 + 1 }`, `{ LIMIT }`) carried whole for the
/// folder registration runs — the same shapes an array length carries. A bare
/// name stays a parameter spelling because which of the two it is is a fact about
/// the scope.
///
/// `true`/`false` are values and not type names, so they are read as the `1`/`0`
/// a `bool` const parameter holds. They are read only as bare literals: a
/// `bool` reached through the folder (`{ true }`) is not a length this build has
/// a shape for, and stays refused by name rather than folded to `1` and accepted
/// as an array length or an integer const, which rustc refuses.
#[cfg(feature = "syn-frontend")]
fn const_arg_src(expr: &syn::Expr, cfg: Option<&CfgSet>) -> Option<TySrc> {
    match expr {
        syn::Expr::Lit(lit) => match &lit.lit {
            syn::Lit::Int(int) => int.base10_parse::<u64>().ok().map(TySrc::Const),
            // `HasIterator<true>` — `quote`'s `runtime.rs:25` and 40 more — is a
            // `bool` const parameter applied to a literal. The value space
            // downstream is one `u64` per parameter (`const_param_type` admits
            // `bool` for exactly this), so the two literals are 1 and 0.
            syn::Lit::Bool(b) => Some(TySrc::Const(b.value as u64)),
            _ => None,
        },
        syn::Expr::Path(path) if path.qself.is_none() => {
            let segments: Vec<String> = path.path.segments.iter().map(|seg| seg.ident.to_string()).collect();
            match segments.as_slice() {
                [name] => Some(TySrc::ConstParam(name.clone())),
                _ => const_arg_expr(expr, cfg).map(|folded| TySrc::ConstExpr(Box::new(folded))),
            }
        }
        // `{ expr }`: a block whose only statement is the tail expression.
        syn::Expr::Block(block) => {
            let [syn::Stmt::Expr(tail, None)] = block.block.stmts.as_slice() else { return None };
            const_arg_expr(tail, cfg).map(|folded| TySrc::ConstExpr(Box::new(folded)))
        }
        // Any other expression a const argument spells without braces
        // (`2 + 1` needs the braces in syn's grammar, but a cast may not):
        // carried for the same folder.
        _ => const_arg_expr(expr, cfg).map(|folded| TySrc::ConstExpr(Box::new(folded))),
    }
}

/// A constant expression in the shapes [`ConstArgExpr`] carries: a literal, a
/// path, arithmetic and casts over those. A call or anything wider is not
/// carried, and the argument is refused by name where it is read.
#[cfg(feature = "syn-frontend")]
fn const_arg_expr(expr: &syn::Expr, cfg: Option<&CfgSet>) -> Option<ConstArgExpr> {
    match expr {
        syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Int(int), .. }) => {
            let (value, _) = int_suffix_and_value(int)?;
            Some(ConstArgExpr::Int(value))
        }
        syn::Expr::Paren(paren) => const_arg_expr(&paren.expr, cfg),
        syn::Expr::Group(group) => const_arg_expr(&group.expr, cfg),
        syn::Expr::Path(path) if path.qself.is_none() && path.path.leading_colon.is_none() => {
            if path.path.segments.iter().any(|segment| !matches!(segment.arguments, syn::PathArguments::None)) {
                return None;
            }
            Some(ConstArgExpr::Path(path.path.segments.iter().map(|segment| segment.ident.to_string()).collect()))
        }
        syn::Expr::Unary(unary) => {
            let op = match unary.op {
                syn::UnOp::Neg(_) => UnOp::Neg,
                syn::UnOp::Not(_) => UnOp::Not,
                _ => return None,
            };
            Some(ConstArgExpr::Unary(op, Box::new(const_arg_expr(&unary.expr, cfg)?)))
        }
        syn::Expr::Binary(binary) => Some(ConstArgExpr::Binary(
            binop(binary.op.clone())?,
            Box::new(const_arg_expr(&binary.left, cfg)?),
            Box::new(const_arg_expr(&binary.right, cfg)?),
        )),
        syn::Expr::Cast(cast) => Some(ConstArgExpr::Cast(
            Box::new(const_arg_expr(&cast.expr, cfg)?),
            Box::new(ty_src(&cast.ty, cfg)),
        )),
        _ => None,
    }
}

#[cfg(feature = "syn-frontend")]
fn const_param_type(constant: &syn::ConstParam) -> Option<()> {
    match &constant.ty {
        syn::Type::Path(path) if path.qself.is_none() => {
            let segments: Vec<String> = path.path.segments.iter().map(|seg| seg.ident.to_string()).collect();
            match segments.as_slice() {
                // `usize` is the length-shaped const; the fixed-width integers,
                // `bool` and `char` are values too (`AArch64Mem<const VALUE: u64>`
                // in `zmij`). The value space downstream is one `u64` per
                // parameter, which every one of these fits except `u128`/`i128`
                // beyond `u64::MAX` — an instantiation past that is refused where
                // the argument is read, not here.
                [name]
                    if matches!(
                        name.as_str(),
                        "usize" | "isize" | "u8" | "u16" | "u32" | "u64" | "u128" | "i8" | "i16"
                            | "i32" | "i64" | "i128" | "bool" | "char"
                    ) =>
                {
                    Some(())
                }
                _ => None,
            }
        }
        _ => None,
    }
}

#[cfg(feature = "syn-frontend")]
fn generics_tree(generics: &syn::Generics, lines: &dyn SpanSource, file: FileId) -> GenericsTree {
    let cfg = lines.cfg_set();
    let mut params = Vec::with_capacity(generics.params.len());
    let mut unsupported = None;
    let mut has_lifetime = false;
    for param in &generics.params {
        match param {
            syn::GenericParam::Type(ty) => {
                let bounds = ty.bounds.iter().map(|b| bound_tree(b, cfg)).collect();
                params.push(GenericParamTree {
                    name: ty.ident.to_string(),
                    span: lines.span_of(ty.ident.span(), file),
                    bounds,
                    is_const: false,
                    const_ty: None,
                    default: ty.default.as_ref().map(|ty| ty_src(ty, cfg)),
                });
            }
            // A lifetime parameter is a generic parameter this build accepts and
            // then erases: it constrains how long a borrow lives, and this build
            // has no borrow checker to consult, so `struct S<'a> { r: &'a str }` and
            // `struct S { r: &str }` are one type here. It is not carried as an
            // `unsupported` name, because there is nothing left for a later phase to
            // have to drop: the parameter list is what survives erasure.
            syn::GenericParam::Lifetime(_) => {
                has_lifetime = true;
            }
            // `const N: usize` is a parameter standing for a value. It is the one
            // const type this build reads: an array length and a repeat count are
            // `usize`, and a const of any other type would be a value no shape here
            // consumes. Another type is refused by name rather than carried.
            syn::GenericParam::Const(constant) => match const_param_type(constant) {
                Some(()) => params.push(GenericParamTree {
                    name: constant.ident.to_string(),
                    span: lines.span_of(constant.ident.span(), file),
                    bounds: Vec::new(),
                    is_const: true,
                    const_ty: Some(ty_src(&constant.ty, cfg)),
                    default: None,
                }),
                None => {
                    let text = format!("a const parameter that is not an integer, `bool` or `char` (`{}`)", quote::quote!(#constant));
                    unsupported.get_or_insert(text);
                }
            },
        }
    }
    let where_preds = generics.where_clause.as_ref().map(|clause| where_preds_tree(clause, lines, file)).unwrap_or_default();
    GenericsTree::new(GenericsInner { params, unsupported, where_clause: generics.where_clause.is_some(), where_preds, has_lifetime })
}

#[cfg(feature = "syn-frontend")]
fn type_alias_tree(item: &syn::ItemType, lines: &dyn SpanSource, file: FileId) -> TypeAliasTree {
    use syn::spanned::Spanned;
    let cfg = lines.cfg_set();
    TypeAliasTree {
        name: item.ident.to_string(),
        name_span: lines.span_of(item.ident.span(), file),
        generics: generics_tree(&item.generics, lines, file),
        rhs: ty_src(&item.ty, cfg),
        visibility: vis_of(&item.vis),
    }
}

/// A `where` clause's predicates, each against the parameter list it belongs to: a
/// subject that is one of the parameters is folded into that parameter's bounds, and
/// everything else keeps its source text so a refusal can name it.
#[cfg(feature = "syn-frontend")]
fn where_preds_tree(
    clause: &syn::WhereClause,
    lines: &dyn SpanSource,
    file: FileId,
) -> Vec<WherePredTree> {
    use quote::ToTokens;
    use syn::spanned::Spanned;
    let cfg = lines.cfg_set();
    clause
        .predicates
        .iter()
        // `where 'a: 'b` constrains borrows alone, and this build erases them: the
        // predicate decides nothing here, so it is dropped rather than carried as a
        // subject no phase could fold.
        .filter(|predicate| !matches!(predicate, syn::WherePredicate::Lifetime(_)))
        .map(|predicate| match predicate {
            syn::WherePredicate::Type(predicate) => {
                let bounds = predicate.bounds.iter().map(|b| bound_tree(b, cfg)).collect();
                let target = match &predicate.bounded_ty {
                    // A bare name: a parameter of the item, `Self`, or a type the
                    // clause names outright. Whether it is one of the item's
                    // parameters is a fact about the item — a method's clause may
                    // name one of its impl's — so the name is carried and resolution
                    // decides. A name applied to arguments is not a bare name: it is
                    // a type built from others, and the refusal about one has to
                    // quote the arguments it was written at.
                    syn::Type::Path(path)
                        if path.qself.is_none()
                            && path.path.segments.len() == 1
                            && matches!(path.path.segments[0].arguments, syn::PathArguments::None) =>
                    {
                        let name = path.path.segments[0].ident.to_string();
                        if name == "Self" {
                            WhereTarget::SelfType
                        } else {
                            WhereTarget::Param(name)
                        }
                    }
                    other => WhereTarget::Other(quote::quote!(#other).to_string()),
                };
                WherePredTree {
                    span: lines.span_of(predicate.bounded_ty.span(), file),
                    target,
                    bounds,
                    // A reference in a `where` clause has no elision context —
                    // rustc's E0637 — so `where &T: Clone` is not a predicate about
                    // a type this build reads; it is refused by name rather than
                    // read as the `&'static T` elision would guess.
                    subject: match &predicate.bounded_ty {
                        syn::Type::Reference(reference) if reference.lifetime.is_none() => None,
                        other => Some(ty_src(other, cfg)),
                    },
                }
            }
            // `for<'a> F: Fn(&'a str)` writes a binder over the predicate rather
            // than on its subject: the binder is erased with every other lifetime
            // and the predicate is read as it would be written without it. A
            // lifetime predicate (`where 'a: 'b`) constrains borrows alone, so it
            // is erased whole.
            other => WherePredTree {
                span: lines.span_of(other.span(), file),
                target: WhereTarget::Other(quote::quote!(#other).to_string()),
                bounds: Vec::new(),
                subject: None,
            },
        })
        .collect()
}

#[cfg(feature = "syn-frontend")]
fn struct_tree(
    s: &syn::ItemStruct,
    mut attrs: Attrs,
    lines: &dyn SpanSource,
    file: FileId,
    cfg: &CfgSet,
) -> StructTree {
    use quote::ToTokens;
    let derives = derives_of(&s.attrs, lines, file, cfg);
    let (style, fields) = fields_tree(&s.fields, lines, file, cfg, &mut attrs);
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

/// A `union` item's shape. A union's fields are always named (`syn::ItemUnion`
/// carries `FieldsNamed`), and every other fact — generics, derives, visibility
/// — is a struct's, so the tree is a [`StructTree`] whose style is `Named`.
#[cfg(feature = "syn-frontend")]
fn union_tree(
    u: &syn::ItemUnion,
    mut attrs: Attrs,
    lines: &dyn SpanSource,
    file: FileId,
    cfg: &CfgSet,
) -> StructTree {
    use quote::ToTokens;
    let derives = derives_of(&u.attrs, lines, file, cfg);
    let (_, fields) = fields_tree(&syn::Fields::Named(u.fields.clone()), lines, file, cfg, &mut attrs);
    let input = {
        let mut stripped = u.clone();
        stripped.attrs.retain(|attr| !attr.path().is_ident("derive"));
        stripped.to_token_stream().to_string()
    };
    StructTree {
        name: u.ident.to_string(),
        name_span: lines.span_of(u.ident.span(), file),
        style: FieldsStyle::Named,
        fields,
        generics: generics_tree(&u.generics, lines, file),
        where_clause: u.generics.where_clause.is_some(),
        attrs,
        visibility: vis_of(&u.vis),
        derives,
        input,
    }
}

#[cfg(feature = "syn-frontend")]
fn enum_tree(
    e: &syn::ItemEnum,
    mut attrs: Attrs,
    lines: &dyn SpanSource,
    file: FileId,
    cfg: &CfgSet,
) -> EnumTree {
    let derives = derives_of(&e.attrs, lines, file, cfg);
    let derives_default = derives.iter().any(|derive| derive.name == "Default");
    let mut variants = Vec::with_capacity(e.variants.len());
    for variant in &e.variants {
        // A `#[cfg]` on a variant decides whether the variant exists, the same
        // decision an item's own predicate makes.
        let Some(mut variant_attrs) = attrs_of(&variant.attrs, cfg) else { continue };
        // `#[default]` belongs to the variant, not to the item, so it is carried
        // as the flag a `#[derive(Default)]` on this enum reads rather than
        // judged as an item attribute. Beside no such derive nothing reads it,
        // and rustc calls it an attribute it cannot find; the resolver says that
        // with a sentence about this spelling instead of "not classified".
        let default = variant_attrs.list.iter().any(|attr| attr.path == "default");
        if default && derives_default {
            variant_attrs.list.retain(|attr| attr.path != "default");
        }
        attrs.list.extend(variant_attrs.into_list());
        let (style, fields) = fields_tree(&variant.fields, lines, file, cfg, &mut attrs);
        variants.push(VariantTree {
            name: variant.ident.to_string(),
            name_span: lines.span_of(variant.ident.span(), file),
            style,
            fields,
            discriminant: variant.discriminant.as_ref().map(|(_, expr)| expr_tree(expr, lines, file)),
            default,
        });
    }
    EnumTree {
        name: e.ident.to_string(),
        name_span: lines.span_of(e.ident.span(), file),
        variants,
        generics: generics_tree(&e.generics, lines, file),
        where_clause: e.generics.where_clause.is_some(),
        attrs,
        visibility: vis_of(&e.vis),
        derives,
    }
}

#[cfg(feature = "syn-frontend")]
fn const_tree(constant: &syn::ImplItemConst, attrs: Attrs, lines: &dyn SpanSource, file: FileId) -> ConstTree {
    use syn::spanned::Spanned;
    let cfg = lines.cfg_set();
    ConstTree {
        name: constant.ident.to_string(),
        attrs,
        name_span: lines.span_of(constant.ident.span(), file),
        ty: ty_src(&constant.ty, cfg),
        value: Some(std::rc::Rc::new(expr_tree(&constant.expr, lines, file))),
        span: lines.span_of(constant.span(), file),
        is_static: false,
        mutable: false,
        // `pub const` inside an `impl` is a value a dependent may name, so the
        // modifier is read here like any other item's rather than assumed away:
        // the metadata writer publishes exactly the ones that say it.
        visibility: vis_of(&constant.vis),
    }
}

/// A module-level `const NAME: T = expr;`.
#[cfg(feature = "syn-frontend")]
fn item_const(constant: &syn::ItemConst, attrs: Attrs, lines: &dyn SpanSource, file: FileId) -> ConstTree {
    use syn::spanned::Spanned;
    let cfg = lines.cfg_set();
    ConstTree {
        name: constant.ident.to_string(),
        attrs,
        name_span: lines.span_of(constant.ident.span(), file),
        ty: ty_src(&constant.ty, cfg),
        value: Some(std::rc::Rc::new(expr_tree(&constant.expr, lines, file))),
        span: lines.span_of(constant.span(), file),
        is_static: false,
        mutable: false,
        visibility: vis_of(&constant.vis),
    }
}

/// A module-level `static NAME: T = expr;`.
#[cfg(feature = "syn-frontend")]
fn item_static(constant: &syn::ItemStatic, attrs: Attrs, lines: &dyn SpanSource, file: FileId) -> ConstTree {
    use syn::spanned::Spanned;
    let cfg = lines.cfg_set();
    ConstTree {
        name: constant.ident.to_string(),
        attrs,
        name_span: lines.span_of(constant.ident.span(), file),
        ty: ty_src(&constant.ty, cfg),
        value: Some(std::rc::Rc::new(expr_tree(&constant.expr, lines, file))),
        span: lines.span_of(constant.span(), file),
        is_static: true,
        mutable: matches!(constant.mutability, syn::StaticMutability::Mut(_)),
        visibility: vis_of(&constant.vis),
    }
}

#[cfg(feature = "syn-frontend")]
fn trait_tree(
    item: &syn::ItemTrait,
    attrs: Attrs,
    lines: &dyn SpanSource,
    file: FileId,
    cfg: &CfgSet,
) -> TraitTree {
    use syn::spanned::Spanned;
    let mut methods = Vec::with_capacity(item.items.len());
    let mut consts = Vec::new();
    let mut assoc_types = Vec::new();
    let mut other_items = 0usize;
    for member in &item.items {
        match member {
            syn::TraitItem::Fn(function) => {
                let Some(method_attrs) = attrs_of(&function.attrs, cfg) else { continue };
                let has_default = function.default.is_some();
                let block = function.default.clone().unwrap_or_else(|| syn::Block {
                    brace_token: syn::token::Brace::default(),
                    stmts: Vec::new(),
                });
                methods.push(TraitMethodTree {
                    f: fn_tree_of_sig(&function.sig, method_attrs, Vis::Public, Some(&block), lines, file),
                    has_default,
                });
            }
            syn::TraitItem::Const(constant) => {
                if attrs_of(&constant.attrs, cfg).is_none() {
                    continue;
                }
                consts.push(ConstTree {
                    name: constant.ident.to_string(),
                    attrs: attrs_of(&constant.attrs, cfg).unwrap_or_default(),
                    name_span: lines.span_of(constant.ident.span(), file),
                    ty: ty_src(&constant.ty, Some(cfg)),
                    value: constant.default.as_ref().map(|(_, expr)| std::rc::Rc::new(expr_tree(expr, lines, file))),
                    span: lines.span_of(constant.span(), file),
                    is_static: false,
                    mutable: false,
                    visibility: Vis::Private,
                });
            }
            // An associated type: `type Buffer;` with optional bounds. The two
            // shapes this build does not read — a generic one (`type A<T>;`, a GAT)
            // and one carrying a default — are carried with the text that names
            // them, so the refusal says which it met rather than "an associated
            // type".
            syn::TraitItem::Type(item) => {
                if attrs_of(&item.attrs, cfg).is_none() {
                    continue;
                }
                let unsupported = match (&item.generics, &item.default) {
                    (generics, _) if !generics.params.is_empty() || generics.where_clause.is_some() => {
                        Some(format!("the generic associated type `type {}<…>`", item.ident))
                    }
                    (_, Some((_, ty))) => {
                        Some(format!("a default on an associated type (`type {} = {}` in a `trait`)", item.ident, quote::quote!(#ty)))
                    }
                    _ => None,
                };
                assoc_types.push(AssocTyDeclTree {
                    name: item.ident.to_string(),
                    name_span: lines.span_of(item.ident.span(), file),
                    bounds: item.bounds.iter().map(|b| bound_tree(b, Some(cfg))).collect(),
                    unsupported,
                    span: lines.span_of(item.span(), file),
                });
            }
            // A macro item in a trait: counted so the refusal names it, never
            // dropped.
            _ => other_items += 1,
        }
    }
    TraitTree {
        name: item.ident.to_string(),
        name_span: lines.span_of(item.ident.span(), file),
        generics: generics_tree(&item.generics, lines, file),
        supertraits: item.supertraits.iter().map(|b| bound_tree(b, Some(cfg))).collect(),
        methods,
        consts,
        assoc_types,
        other_items,
        unsafety: item.unsafety.is_some(),
        attrs,
    }
}

/// One `impl` block's items, read the same way whether the block was written or
/// a macro wrote it — which is what makes an expansion's item an item of the
/// block rather than a second kind of thing.
#[cfg(feature = "syn-frontend")]
struct ImplItems {
    methods: Vec<FnTree>,
    consts: Vec<ConstTree>,
    assoc_types: Vec<AssocTypeTree>,
    macro_items: Vec<ImplMacroTree>,
    other_items: usize,
}

#[cfg(feature = "syn-frontend")]
fn impl_items(items: &[syn::ImplItem], lines: &dyn SpanSource, file: FileId, cfg: &CfgSet) -> ImplItems {
    use syn::spanned::Spanned;
    let mut read = ImplItems {
        methods: Vec::with_capacity(items.len()),
        consts: Vec::new(),
        assoc_types: Vec::new(),
        macro_items: Vec::new(),
        other_items: 0,
    };
    for item in items {
        match item {
            syn::ImplItem::Fn(function) => {
                let Some(method_attrs) = attrs_of(&function.attrs, cfg) else { continue };
                // A method's visibility is the impl's: rustc reads `pub` on a
                // method of an inherent impl as legal and meaningless, and
                // resolution never looks a method up by module name.
                read.methods.push(fn_tree_of_sig(&function.sig, method_attrs, vis_of(&function.vis), Some(&function.block), lines, file));
            }
            syn::ImplItem::Const(constant) => {
                if let Some(const_attrs) = attrs_of(&constant.attrs, cfg) {
                    read.consts.push(const_tree(constant, const_attrs, lines, file));
                }
            }
            // `type Target = Point;`: an associated type binding. Registration
            // reads it for the traits whose item it knows (`Deref`'s `Target`) and
            // refuses the rest by name. Its `#[cfg]` is decided here like every
            // other item kind's: `zmij` writes one binding per target and names a
            // SIMD type in the arm this build is not for, so keeping the dropped
            // arm registers a binding whose type does not exist — and two
            // bindings of one name, which rustc never sees.
            syn::ImplItem::Type(item) => {
                if attrs_of(&item.attrs, cfg).is_none() {
                    continue;
                }
                read.assoc_types.push(AssocTypeTree {
                    name: item.ident.to_string(),
                    ty: ty_src(&item.ty, Some(cfg)),
                    span: lines.span_of(item.span(), file),
                })
            }
            // `m!(…)` at item position: an associated item a macro writes. Its
            // `#[cfg]` is decided here like any other item's, and the tokens are
            // kept for the expansion pass, which splices what they write into
            // this block. Any other attribute on the invocation is not carried:
            // rustc copies it onto every item the expansion writes, and this
            // build reads no attribute there that it does not read on a written
            // item anyway — the same reading an item-level invocation gets.
            syn::ImplItem::Macro(invocation) => {
                if attrs_of(&invocation.attrs, cfg).is_none() {
                    continue;
                }
                let name = dotted(&invocation.mac.path);
                read.macro_items.push(ImplMacroTree {
                    name,
                    tokens: invocation.mac.tokens.clone(),
                    span: lines.span_of(invocation.span(), file),
                });
            }
            _ => read.other_items += 1,
        }
    }
    read
}

#[cfg(feature = "syn-frontend")]
fn impl_tree(
    block: &syn::ItemImpl,
    attrs: Attrs,
    lines: &dyn SpanSource,
    file: FileId,
    cfg: &CfgSet,
) -> ImplTree {
    use syn::spanned::Spanned;
    let ImplItems { methods, consts, assoc_types, macro_items, other_items } =
        impl_items(&block.items, lines, file, cfg);
    let (trait_args, trait_args_unsupported) = match block.trait_.as_ref().and_then(|(_, path, _)| path.segments.last()) {
        Some(segment) => match &segment.arguments {
            syn::PathArguments::None => (Vec::new(), None),
            syn::PathArguments::AngleBracketed(arguments) => {
                let mut args = Vec::new();
                let mut read = true;
                for argument in arguments
                    .args
                    .iter()
                    .filter(|argument| !matches!(argument, syn::GenericArgument::Lifetime(_)))
                {
                    match generic_arg_src(argument, Some(cfg)) {
                        Some(src) => args.push(src),
                        None => read = false,
                    }
                }
                match read {
                    true => (args, None),
                    false => (Vec::new(), Some(segment.ident.to_string())),
                }
            }
            syn::PathArguments::Parenthesized(_) => (Vec::new(), Some(segment.ident.to_string())),
        },
        None => (Vec::new(), None),
    };
    // The lifetime arguments the header named outright: `impl Tr<'static> for X`
    // is an impl for one lifetime, and erasure would otherwise read it as one for
    // every lifetime.
    let trait_lifetime_specific = block.trait_.as_ref().and_then(|(_, path, _)| path.segments.last()).and_then(|segment| {
        let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else { return None };
        arguments.args.iter().find_map(|argument| match argument {
            syn::GenericArgument::Lifetime(lifetime)
                if !block.generics.lifetimes().any(|param| param.lifetime.ident == lifetime.ident) =>
            {
                Some(quote::quote!(#lifetime).to_string())
            }
            _ => None,
        })
    });
    ImplTree {
        self_ty: ty_src(&block.self_ty, Some(cfg)),
        self_ty_span: lines.span_of(block.self_ty.span(), file),
        other_items,
        trait_path: block.trait_.as_ref().map(|(_, path, _)| {
            path.segments.iter().map(|seg| seg.ident.to_string()).collect::<Vec<_>>().join("::")
        }),
        trait_args,
        trait_args_unsupported: trait_args_unsupported.map(|text| {
            format!("an `impl` whose trait names an argument this build does not read (`{text}`)")
        }),
        trait_lifetime_specific,
        unsafety: block.unsafety.is_some(),
        methods,
        consts,
        assoc_types,
        macro_items,
        generics: generics_tree(&block.generics, lines, file),
        attrs,
    }
}

/// One bare name as a type: a primitive, or a name the crate might declare (or a
/// generic parameter), which registration decides.
#[cfg(feature = "syn-frontend")]
fn named_ty(name: &str) -> TySrc {
    if let Some(int) = IntTy::from_name(name) {
        return TySrc::Int(int);
    }
    if let Some(float) = FloatTy::from_name(name) {
        return TySrc::Float(float);
    }
    match name {
        "bool" => TySrc::Bool,
        "char" => TySrc::Char,
        "str" => TySrc::Str,
        // Registration decides which, because a type declared below its use has
        // to resolve too.
        _ => TySrc::Named(name.to_owned()),
    }
}

/// One array length written as a path: `Self::N`, `Prim::N`, `P::N`, or the
/// qualified `<T as Trait>::N`. A shape this build does not read is `None`, and
/// the type is carried whole and refused by name.
#[cfg(feature = "syn-frontend")]
fn array_len_path(path: &syn::ExprPath, cfg: Option<&CfgSet>) -> Option<ArrayLen> {
    let segments = &path.path.segments;
    // A bare name is either a const parameter of the item or a module-level
    // constant, and which one it is is a fact about the scope rather than about the
    // spelling: the length is carried as the name and resolution decides.
    if path.qself.is_none()
        && path.path.leading_colon.is_none()
        && segments.len() == 1
        && matches!(segments[0].arguments, syn::PathArguments::None)
    {
        return Some(ArrayLen::Param(segments[0].ident.to_string()));
    }
    if let Some(qself) = &path.qself {
        let position = qself.position;
        let items: Vec<String> = segments.iter().skip(position).map(|segment| segment.ident.to_string()).collect();
        let [name] = items.as_slice() else { return None };
        if position == 0 {
            // `<T>::N`: no trait named. The type's own associated constant (a
            // primitive's `MAX`, an inherent impl's constant) — carried with no
            // trait path for resolution to read.
            return Some(ArrayLen::Assoc(Box::new(ArrayAssoc {
                self_ty: Box::new(ty_src(&qself.ty, cfg)),
                trait_path: None,
                name: name.clone(),
            })));
        }
        // `<T as Carrier<K>>::N` names the instantiation the binding belongs to.
        // A projection row is keyed on the trait, not on one of its instantiations,
        // so an argument list here is a shape this build does not read.
        if segments.iter().take(position).any(|segment| !matches!(segment.arguments, syn::PathArguments::None)) {
            return None;
        }
        let trait_path = segments.iter().take(position).map(|segment| segment.ident.to_string()).collect();
        return Some(ArrayLen::Assoc(Box::new(ArrayAssoc {
            self_ty: Box::new(ty_src(&qself.ty, cfg)),
            trait_path: Some(trait_path),
            name: name.clone(),
        })));
    }
    if path.path.leading_colon.is_some() || segments.len() != 2 {
        return None;
    }
    let mut segments = segments.iter();
    let (head, name) = (segments.next()?, segments.next()?);
    if !matches!(head.arguments, syn::PathArguments::None) || !matches!(name.arguments, syn::PathArguments::None) {
        return None;
    }
    let head = head.ident.to_string();
    // `crate::MAX`, `self::LIMIT` and `super::SIZE` name a module-level constant,
    // not an associated one: the head is a module path, and registration folds
    // those from the expression shapes instead of searching impls for them.
    if matches!(head.as_str(), "crate" | "self" | "super") {
        return None;
    }
    let self_ty = match head.as_str() {
        "Self" => TySrc::Named("Self".to_owned()),
        _ => named_ty(&head),
    };
    Some(ArrayLen::Assoc(Box::new(ArrayAssoc { self_ty: Box::new(self_ty), trait_path: None, name: name.ident.to_string() })))
}

/// `<T as Trait>::A::B` as the three parts a qualified path is built from: the
/// self type, the trait that fixes the first item (empty when none is written),
/// and every item after the qualifier.
///
/// `None` for a shape this build does not read: a type argument on the trait
/// (`<T as Carrier<u8>>::N`, which no projection row is keyed on — a lifetime
/// argument erases, as it does everywhere), an argument list on an item, a path
/// with no item at all, or a self type this layer cannot carry.
fn qualified_path_src(path: &syn::ExprPath, cfg: Option<&CfgSet>) -> Option<(TySrc, Vec<String>, Vec<String>)> {
    let qself = path.qself.as_ref()?;
    let segments = &path.path.segments;
    // `position` is how many leading segments name the trait, so everything after
    // it is the tail the path walks.
    let position = qself.position;
    // The trait a qualified path names may write its own generic arguments —
    // `<i32 as TryFrom<i64>>::try_from(value)` is how clap_builder's value parser
    // converts — and this layer carries a trait by *name*, the spelling
    // `trait_path` has everywhere else and the one the fast front end produces, so
    // the arguments are read and not carried. What has no name here is `Fn(A) -> B`
    // sugar, whose argument list is a signature rather than a name.
    let nameable = |segment: &syn::PathSegment| !matches!(segment.arguments, syn::PathArguments::Parenthesized(_));
    if segments.iter().take(position).any(|segment| !nameable(segment)) {
        return None;
    }
    let mut items = Vec::new();
    for segment in segments.iter().skip(position) {
        if !matches!(segment.arguments, syn::PathArguments::None) {
            return None;
        }
        items.push(segment.ident.to_string());
    }
    if items.is_empty() {
        return None;
    }
    let trait_path = segments.iter().take(position).map(|segment| segment.ident.to_string()).collect();
    let self_ty = ty_src(&qself.ty, cfg);
    // An `Unsupported` self type is kept rather than refusing the whole path:
    // `Token![,]` in `<Token![,]>::default` is a type macro whose expansion is
    // applied afterwards to the `QualifiedPath` expression's own type.
    Some((self_ty, trait_path, items))
}

/// A constant expression an array length may be folded from: integer literals and
/// `bool`s, paths (to a module-level `const`, a `use`-introduced constant, or an
/// associated one written through its type), the integer and comparison operators,
/// `!`/unary `-`, `as` casts, `if`/`else`, blocks, and
/// `size_of::<T>()`/`align_of::<T>()`. Anything else — a call to a function, a
/// range, a method call — is `None`, and the length is refused by naming the type
/// rather than folded on a guess.
#[cfg(feature = "syn-frontend")]
fn len_expr(expr: &syn::Expr, cfg: Option<&CfgSet>) -> Option<ExprTree> {
    let span = Span::DUMMY;
    let kind = match expr {
        syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Int(int), .. }) => {
            let (value, suffix) = int_suffix_and_value(int)?;
            ExprKind::Int { value: value.into(), suffix }
        }
        // `true`/`false`: the condition of a length's `if` is written this way far more
        // often than as a constant, and the folder reads a `bool` as a `bool`.
        syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Bool(value), .. }) => ExprKind::Bool(value.value),
        // `cfg!(predicate)` is a `bool` literal wherever rustc expands it, and a
        // type's array length is one of those places: `[u8; if cfg!(any()) { 0 }
        // else { 4 }]`. [`cfg_bang_answer`] is the same fold a body and a
        // constant's initialiser make, decided against the same [`CfgSet`], so a
        // length written in a type cannot disagree with one written in a body about
        // one build. Any other invocation is a macro this shape has no tree for.
        syn::Expr::Macro(mac) => {
            let path: Vec<String> = mac.mac.path.segments.iter().map(|segment| segment.ident.to_string()).collect();
            let leading_colon = mac.mac.path.leading_colon.is_some();
            ExprKind::Bool(cfg.and_then(|cfg| {
                cfg_bang_answer(&path, leading_colon, &mac.mac.tokens.to_string(), cfg)
            })?)
        }
        syn::Expr::Paren(paren) => return len_expr(&paren.expr, cfg),
        syn::Expr::Group(group) => return len_expr(&group.expr, cfg),
        syn::Expr::Path(path) if path.qself.is_none() && path.path.leading_colon.is_none() => {
            let segments: Vec<String> = path.path.segments.iter().map(|segment| segment.ident.to_string()).collect();
            if path.path.segments.iter().any(|segment| !matches!(segment.arguments, syn::PathArguments::None)) {
                return None;
            }
            ExprKind::Path(Box::new(PathExpr { segments, type_args: Vec::new(), span, qualifier_type_args: Vec::new() }))
        }
        syn::Expr::Unary(unary) => {
            let op = match unary.op {
                syn::UnOp::Neg(_) => UnOp::Neg,
                syn::UnOp::Not(_) => UnOp::Not,
                _ => return None,
            };
            ExprKind::Unary(op, Box::new(len_expr(&unary.expr, cfg)?))
        }
        syn::Expr::Binary(binary) => {
            let op = binop(binary.op.clone())?;
            ExprKind::Binary(op, Box::new(len_expr(&binary.left, cfg)?), Box::new(len_expr(&binary.right, cfg)?))
        }
        syn::Expr::Cast(cast) => ExprKind::Cast(Box::new(CastExpr {
            value: Box::new(len_expr(&cast.expr, cfg)?),
            ty: ty_src(&cast.ty, cfg),
        })),
        syn::Expr::Call(call) => {
            let syn::Expr::Path(callee) = call.func.as_ref() else { return None };
            if callee.qself.is_some() || callee.path.leading_colon.is_some() {
                return None;
            }
            let mut segments: Vec<String> = callee.path.segments.iter().map(|segment| segment.ident.to_string()).collect();
            // The turbofish is written on the last segment: `size_of::<[u8; 4]>()`.
            let type_args = match &callee.path.segments.iter().last()?.arguments {
                syn::PathArguments::AngleBracketed(arguments) => {
                    let mut args = Vec::with_capacity(arguments.args.len());
                    for argument in &arguments.args {
                        match generic_arg_src(argument, cfg) {
                            Some(src) => args.push(src),
                            None => return None,
                        }
                    }
                    args
                }
                // No turbofish: a `const fn` call in a length names its function and
                // its value arguments, and a turbofish is what `size_of` needs.
                syn::PathArguments::None => Vec::new(),
                _ => return None,
            };
            // The name is the last segment; the type argument rode on it.
            if let Some(last) = segments.last_mut() {
                *last = callee.path.segments.iter().last()?.ident.to_string();
            }
            // `size_of::<T>()` and `align_of::<T>()`: one type argument, no value
            // arguments, folded by registration itself.
            if matches!(segments.last().map(String::as_str), Some("size_of" | "align_of")) {
                if !call.args.is_empty() || type_args.len() != 1 {
                    return None;
                }
                return Some(ExprTree {
                    span,
                    kind: ExprKind::Call(Box::new(CallExpr {
                        callee: segments,
                        callee_span: span,
                        type_args,
                        args: Vec::new(),
                    })),
                });
            }
            // A call to a `const fn` of this crate: the length is folded from the
            // callee's body at registration, and a call that body cannot answer is
            // refused there by name rather than guessed at here.
            if !type_args.is_empty() {
                return None;
            }
            let mut args = Vec::with_capacity(call.args.len());
            for arg in &call.args {
                args.push(len_expr(arg, cfg)?);
            }
            ExprKind::Call(Box::new(CallExpr {
                callee: segments,
                callee_span: span,
                type_args: Vec::new(),
                args,
            }))
        }
        // `if c { a } else { b }`: a length whose value a constant condition picks —
        // `zmij`'s `[u64; if Self::COMPRESS { 0 } else { NUM_POW10S * 2 }]`. The
        // folder already evaluates this shape and evaluates only the taken branch;
        // what it did not have was a tree to walk. `if let` binds a pattern the
        // folder has no environment for, so it stays outside a length's shapes.
        syn::Expr::If(if_expr) => {
            if condition_has_let(&if_expr.cond) {
                return None;
            }
            let then = len_block(&if_expr.then_branch, cfg)?;
            let otherwise = match &if_expr.else_branch {
                Some((_, branch)) => Some(Box::new(len_expr(branch, cfg)?)),
                None => None,
            };
            ExprKind::If(Box::new(IfExpr { cond: Box::new(len_expr(&if_expr.cond, cfg)?), then, otherwise }))
        }
        // A block is where an `else` branch lives (`else { 4 }`), and the folder
        // reads one as a body: its statements then its tail.
        syn::Expr::Block(block) => ExprKind::Block(Box::new(len_block(&block.block, cfg)?)),
        _ => return None,
    };
    Some(ExprTree { span, kind })
}

/// One arm of a length's `if`, as the tree the folder walks. Expressions carry, and
/// every other statement carries as the refusal the folder reports by name — a
/// length is never folded on a statement this shape cannot fold.
#[cfg(feature = "syn-frontend")]
fn len_block(block: &syn::Block, cfg: Option<&CfgSet>) -> Option<BodyTree> {
    let span = Span::DUMMY;
    let count = block.stmts.len();
    let mut stmts = Vec::with_capacity(count);
    let mut tail = None;
    for (index, stmt) in block.stmts.iter().enumerate() {
        let named = |what: &str| StmtTree { span, form: StmtForm::Unsupported(what.to_owned()) };
        match stmt {
            syn::Stmt::Expr(expr, None) if index + 1 == count => tail = Some(Box::new(len_expr(expr, cfg)?)),
            syn::Stmt::Expr(expr, _) => stmts.push(StmtTree { span, form: StmtForm::Expr(len_expr(expr, cfg)?) }),
            syn::Stmt::Local(_) => stmts.push(named("a `let` inside an array length's `if`")),
            syn::Stmt::Item(_) => stmts.push(named("an item inside an array length's `if`")),
            syn::Stmt::Macro(_) => stmts.push(named("a macro inside an array length's `if`")),
        }
    }
    Some(BodyTree::new(BodyInner { stmts, tail }))
}

#[cfg(feature = "syn-frontend")]
fn ty_src(ty: &syn::Type, cfg: Option<&CfgSet>) -> TySrc {
    match ty {
        // `(T)` is `T`: the parentheses group a bound list (`&(dyn StdError +
        // 'static)` is how an error payload writes one) and name no type of their
        // own in rustc either.
        syn::Type::Paren(inner) => ty_src(&inner.elem, cfg),
        syn::Type::Never(_) => TySrc::Never,
        // `_`, which an inferred type argument is written with
        // (`collect::<Vec<_>>()`, `let x: &_ = &v;`), is carried as the *name*
        // `_`: a hole is not a type, and the one position that settles a hole
        // reads exactly this spelling — the type checker's `names_a_hole` ("`_`,
        // or a name with one inside") is what makes a written
        // `collect::<Vec<_>>()` demand nothing from the chain and settle from the
        // position instead. Reading it as `Unsupported` refused every program
        // that wrote one, which is a program rustc runs and the flat body parser
        // already runs; the two front ends disagreeing about this node is the
        // divergence this arm closes.
        syn::Type::Infer(_) => TySrc::Named("_".to_owned()),
        // `<T as Trait>::Item`: a qualified path naming an associated type.
        syn::Type::Path(path) if path.qself.is_some() => {
            let qself = path.qself.as_ref().expect("a qualified path");
            let segments = &path.path.segments;
            // `position` is the index of the segment naming the trait, so
            // everything after it is the item — one segment, or a shape this build
            // does not have (`<T as A>::B::C`).
            let position = qself.position;
            // `<T as Carrier<K>>::Item` names a trait the projection has to match
            // against *that* instantiation: a *type* argument list here is carried by
            // no row this build keys a projection on, so it is refused by name rather
            // than dropped and resolved against the bare trait. A *lifetime*
            // argument is the exception the build can read: it erases lifetimes
            // everywhere, and the projection keys on the trait's def and the `Self`
            // type, not on the lifetime — so `<Self as Deserializer<'de>>::Error` is
            // the bare-trait projection `Self::Error`, which is exactly what serde's
            // `Deserializer`/`Visitor` signatures write. Refusing the lifetime too
            // left every method of a lifetime-generic trait unable to name its own
            // associated type, which is the whole of `de::mod`'s signature block.
            let lifetime_only = |segment: &syn::PathSegment| match &segment.arguments {
                syn::PathArguments::None => true,
                syn::PathArguments::AngleBracketed(args) => {
                    args.args.iter().all(|arg| matches!(arg, syn::GenericArgument::Lifetime(_)))
                }
                syn::PathArguments::Parenthesized(_) => false,
            };
            // Every trait segment but the last is a module path, which carries no
            // arguments; the last is the trait itself, and `<T as Tr<u8>>::Out`
            // applies it to a type the impl rows are keyed by.
            if segments.iter().take(position.saturating_sub(1)).any(|segment| !lifetime_only(segment)) {
                return TySrc::Unsupported(format!("the type `{}`", quote::quote!(#ty)));
            }
            let mut trait_args = Vec::new();
            if position > 0 {
                match &segments[position - 1].arguments {
                    syn::PathArguments::None => {}
                    syn::PathArguments::AngleBracketed(arguments) => {
                        trait_args.reserve(arguments.args.len());
                        for argument in &arguments.args {
                            match argument {
                                syn::GenericArgument::Lifetime(_) => {}
                                _ => match generic_arg_src(argument, cfg) {
                                    Some(src) => trait_args.push(src),
                                    None => return TySrc::Unsupported(format!("the type `{}`", quote::quote!(#ty))),
                                },
                            }
                        }
                    }
                    syn::PathArguments::Parenthesized(_) => {
                        return TySrc::Unsupported(format!("the type `{}`", quote::quote!(#ty)));
                    }
                }
            }
            let items: Vec<String> = segments.iter().skip(position).map(|seg| seg.ident.to_string()).collect();
            match items.as_slice() {
                [name] if position > 0 => TySrc::Qualified(Box::new(QualifiedTy {
                    self_ty: Box::new(ty_src(&qself.ty, cfg)),
                    trait_path: segments.iter().take(position).map(|seg| seg.ident.to_string()).collect(),
                    trait_args,
                    name: name.clone(),
                })),
                _ => TySrc::Unsupported(format!("the type `{}`", quote::quote!(#ty))),
            }
        }
        syn::Type::Path(path) if path.qself.is_none() => {
            let Some(last_segment) = path.path.segments.last() else {
                return TySrc::Unsupported("a type of an unnamed path".to_owned());
            };
            // An argument list belongs on the *last* segment — `a::B<i32>` is a
            // qualified name applied to arguments, which is an ordinary shape — but
            // on a segment before it (`a<i32>::B`) it names a type argument of a
            // module path, which no shape here applies.
            let last = path.path.segments.len().saturating_sub(1);
            if path.path.segments.iter().take(last).any(|segment| !matches!(segment.arguments, syn::PathArguments::None)) {
                return TySrc::Unsupported(format!("the type `{}`", quote::quote!(#ty)));
            }
            let name = last_segment.ident.to_string();
            let args = match &last_segment.arguments {
                syn::PathArguments::None => None,
                syn::PathArguments::AngleBracketed(arguments) => {
                    let mut args = Vec::with_capacity(arguments.args.len());
                    for argument in &arguments.args {
                        match argument {
                            // `Metadata<'static>` is `Metadata`: a lifetime argument
                            // names how long a borrow in the type lives, and this
                            // build erases lifetimes, so it is dropped here rather
                            // than counted as an argument of the type.
                            syn::GenericArgument::Lifetime(_) => {}
                            _ => match generic_arg_src(argument, cfg) {
                                Some(src) => args.push(src),
                                None => {
                                    // An associated-type binding: a type this build
                                    // does not have, carried whole so the refusal
                                    // quotes it.
                                    return TySrc::Unsupported(format!("the type `{}`", quote::quote!(#ty)));
                                }
                            },
                        }
                    }
                    // `Metadata<'a>` is `Metadata` once the lifetime is erased:
                    // an argument list that held only lifetimes names no argument at
                    // all, so the type is the bare name rather than a name applied to
                    // nothing.
                    match args.is_empty() {
                        true => None,
                        false => Some(args),
                    }
                }
                _ => return TySrc::Unsupported(format!("the type `{}`", quote::quote!(#ty))),
            };
            if let Some(args) = args {
                // One name applied to arguments is `App`. A qualified name applied
                // to arguments (`a::B<i32>`, `std::io::Result<()>`) is the same
                // shape with the whole path as the name, resolved from the module
                // the item is declared in. A leading `::` keeps its root in the
                // name, exactly as a bare absolute path keeps it in its segments:
                // a `$crate` path expands to `::dep::…`, and it names the crate,
                // not a module of the caller's that shares the name.
                let name = if path.path.segments.len() == 1 && path.path.leading_colon.is_none() {
                    name
                } else {
                    let joined = path.path.segments.iter().map(|segment| segment.ident.to_string()).collect::<Vec<_>>().join("::");
                    match path.path.leading_colon.is_some() {
                        true => format!("::{joined}"),
                        false => joined,
                    }
                };
                return TySrc::App { name, args };
            }
            // `a::b::c` is a qualified type; resolution walks it from the module
            // the item is declared in. One segment is a bare name, and a leading
            // `::` makes even one segment a path this build does not resolve.
            if path.path.segments.len() > 1 || path.path.leading_colon.is_some() {
                return TySrc::Path(path_segments(&path.path));
            }
            return named_ty(&name);
        }
        syn::Type::Tuple(tuple) if tuple.elems.is_empty() => TySrc::Unit,
        // `(A, B)`: a tuple type. One element without a trailing comma is
        // parenthesised and is the element's own type, which `syn` already
        // reads that way.
        syn::Type::Tuple(tuple) => TySrc::Tuple(tuple.elems.iter().map(|ty| ty_src(ty, cfg)).collect()),
        // `&T` / `&mut T`. What the pointee may be is registration's question: a
        // parameter and an applied type are both refutable there, an unsupported
        // type is refused by the type itself.
        syn::Type::Reference(reference) => {
            // `&[T]` is a slice, not a reference to one: this compiler's slice
            // type is the fat pointer itself, so the two are one shape here.
            if let syn::Type::Slice(slice) = &*reference.elem {
                return TySrc::Slice {
                    mutable: reference.mutability.is_some(),
                    bare: false,
                    of: Box::new(ty_src(&slice.elem, cfg)),
                };
            }
            TySrc::Ref {
                mutable: reference.mutability.is_some(),
                of: Box::new(ty_src(&reference.elem, cfg)),
            }
        }
        // A bare `[T]`: a value would have no size, so the only places it can
        // stand are behind a pointer (`*const [T]` is the slice's own pair) or as
        // a `?Sized` argument. `bare` keeps that apart from `&[T]`, which is a
        // value of two words: a slot that needs a size refuses one and sizes the
        // other.
        syn::Type::Slice(slice) => TySrc::Slice { mutable: false, bare: true, of: Box::new(ty_src(&slice.elem, cfg)) },
        // `*const T` / `*mut T`.
        syn::Type::Ptr(pointer) => TySrc::Ptr {
            mutable: pointer.mutability.is_some(),
            of: Box::new(ty_src(&pointer.elem, cfg)),
        },
        // `[T; N]`. The length is an integer literal, the path of an associated
        // constant (`Self::N`, `Prim::N`, `P::N`, `<T as Trait>::N`), or a
        // constant expression over module-level `const`s — integer arithmetic,
        // `as` casts and `size_of::<T>()` — which registration folds against the
        // constants it has read. A length that is neither (`[T; f()]`, a block, a
        // range) is a const evaluation this build refuses by name rather than
        // guesses.
        syn::Type::Array(array) => {
            let len = match &array.len {
                syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Int(int), .. }) => {
                    match int.base10_parse::<u64>() {
                        Ok(len) => ArrayLen::Lit(len),
                        Err(_) => return TySrc::Unsupported(format!("the type `{}`", quote::quote!(#ty))),
                    }
                }
                syn::Expr::Path(path) => match array_len_path(path, cfg) {
                    Some(len) => len,
                    None => match len_expr(&array.len, cfg) {
                        Some(expr) => ArrayLen::Expr(Box::new(expr)),
                        None => {
                            return TySrc::Unsupported(format!(
                                "the type `{}` (an array length that is not an integer literal, an associated constant or a constant expression)",
                                quote::quote!(#ty)
                            ));
                        }
                    },
                },
                other => match len_expr(other, cfg) {
                    Some(expr) => ArrayLen::Expr(Box::new(expr)),
                    None => {
                        return TySrc::Unsupported(format!(
                            "the type `{}` (an array length that is not an integer literal, an associated constant or a constant expression)",
                            quote::quote!(#ty)
                        ));
                    }
                },
            };
            TySrc::Array { elem: Box::new(ty_src(&array.elem, cfg)), len }
        }
        // `fn(A, B) -> C` and `unsafe fn(A, B) -> C`. The safety is part of the
        // type: an `unsafe fn(..)` pointer's call needs a block, and an `unsafe fn`
        // item may not back a safe one. An `extern "…"` or variadic function
        // pointer is a different ABI, so it is refused by name.
        syn::Type::BareFn(function) if function.abi.is_none() && function.variadic.is_none() => {
            let params = function.inputs.iter().map(|input| ty_src(&input.ty, cfg)).collect();
            let ret = match &function.output {
                syn::ReturnType::Default => Box::new(TySrc::Unit),
                syn::ReturnType::Type(_, ty) => Box::new(ty_src(ty, cfg)),
            };
            TySrc::Fn { unsafety: function.unsafety.is_some(), params, ret }
        }
        // `dyn Trait + …`: one object trait, then whatever bounds were written
        // beside it. A marker (`Send`, `Sync`) or a lifetime narrows nothing this
        // build models — the markers hold for every type and lifetimes are erased —
        // so the object is carried with its bounds rather than refused: real error
        // payloads spell theirs `dyn StdError + Send + Sync + 'a`.
        syn::Type::ImplTrait(written) => {
            TySrc::ImplTrait { bounds: written.bounds.iter().map(|b| bound_tree(b, cfg)).collect() }
        }
        syn::Type::TraitObject(object) => match object.bounds.first() {
            Some(syn::TypeParamBound::Trait(bound))
                if matches!(bound.modifier, syn::TraitBoundModifier::None)
                    && bound.lifetimes.is_none()
                    && bound.path.segments.iter().take(bound.path.segments.len().saturating_sub(1)).all(|segment| matches!(segment.arguments, syn::PathArguments::None)) =>
            {
                let mut bounds = Vec::with_capacity(object.bounds.len().saturating_sub(1));
                let mut read = true;
                for extra in object.bounds.iter().skip(1) {
                    match dyn_bound(extra) {
                        Some(bound) => bounds.push(bound),
                        None => {
                            read = false;
                            break;
                        }
                    }
                }
                // The object trait's own argument list says which of its names this
                // object fixes: `dyn Iterator<Item = u8>` binds an associated type,
                // and `dyn Deserializer<'de>` erases a lifetime. Both are shapes an
                // object can carry without a table row per instantiation, so they
                // are read here rather than refused with the whole object. A
                // positional *type* argument (`dyn Carrier<u8>`) names an
                // instantiation whose vtable this build has no row for, and stays
                // outside the shapes read here.
                let mut bindings: Vec<(String, TySrc)> = Vec::new();
                let mut args: Vec<TySrc> = Vec::new();
                if let Some(last) = bound.path.segments.last() {
                    match &last.arguments {
                        syn::PathArguments::None => {}
                        syn::PathArguments::AngleBracketed(arguments) => {
                            for argument in &arguments.args {
                                match argument {
                                    syn::GenericArgument::Lifetime(_) => {}
                                    syn::GenericArgument::Type(written) => args.push(ty_src(written, cfg)),
                                    syn::GenericArgument::AssocType(binding) => {
                                        bindings.push((binding.ident.to_string(), ty_src(&binding.ty, cfg)))
                                    }
                                    _ => read = false,
                                }
                            }
                        }
                        syn::PathArguments::Parenthesized(_) => read = false,
                    }
                }
                match read {
                    true => TySrc::Dyn(Box::new(DynTy { path: path_segments(&bound.path), args, bounds, bindings })),
                    false => TySrc::Unsupported(format!("the type `{}`", quote::quote!(#ty))),
                }
            }
            // The first bound is a lifetime or a modified trait: not an object this
            // build names.
            _ => TySrc::Unsupported(format!("the type `{}`", quote::quote!(#ty))),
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
                _ => Vis::In(Box::new(segments.join("::"))),
            }
        }
    }
}

/// One `mod` item. An inline body's items are parsed here, recursively, so the
/// resolver sees one tree whichever spelling the source used.
#[cfg(feature = "syn-frontend")]
fn mod_tree(
    m: &syn::ItemMod,
    attrs: Attrs,
    lines: &dyn SpanSource,
    file: FileId,
    cfg: &CfgSet,
) -> ModTree {
    ModTree {
        name: m.ident.to_string(),
        name_span: lines.span_of(m.ident.span(), file),
        items: m
            .content
            .as_ref()
            .map(|(_, items)| items.iter().filter_map(|item| item_tree(item, lines, file, cfg)).collect()),
        file: None,
        visibility: vis_of(&m.vis),
        attrs,
    }
}

/// One `use` declaration, flattened to a leaf per path. A nested group is the
/// same list of full paths, so `use a::{b, c::{d, e as f}};` is four leaves with
/// the prefixes already joined.
#[cfg(feature = "syn-frontend")]
fn use_tree(u: &syn::ItemUse, attrs: Attrs, lines: &dyn SpanSource, file: FileId) -> UseTree {
    let mut leaves = Vec::new();
    let leading_colon = u.leading_colon.is_some();
    let mut prefix = Vec::new();
    flatten_use(&u.tree, leading_colon, &mut prefix, lines, file, &mut leaves);
    UseTree { leaves, visibility: vis_of(&u.vis), attrs }
}

#[cfg(feature = "syn-frontend")]
fn flatten_use(
    tree: &syn::UseTree,
    leading_colon: bool,
    prefix: &mut Vec<String>,
    lines: &dyn SpanSource,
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
fn block_tree(block: &syn::Block, lines: &dyn SpanSource, file: FileId) -> BodyTree {
    let depth = BLOCK_DEPTH.with(|open| {
        let depth = open.get() + 1;
        open.set(depth);
        depth
    });
    let built = block_tree_at(block, lines, file, depth);
    BLOCK_DEPTH.with(|open| open.set(open.get().saturating_sub(1)));
    census::record_body();
    built
}

#[cfg(feature = "syn-frontend")]
fn block_tree_at(block: &syn::Block, lines: &dyn SpanSource, file: FileId, depth: usize) -> BodyTree {
    if depth > MAX_BLOCK_DEPTH {
        // Refused here, before the cost, and by name: the walk of a deeply nested
        // block is what makes this build's front end slow, and a refusal is what
        // keeps a source program from hanging it.
        let why = format!("a block nested more than {MAX_BLOCK_DEPTH} levels deep");
        return BodyTree::new(BodyInner { stmts: vec![StmtTree { span: Span::DUMMY, form: StmtForm::Unsupported(why) }], tail: None });
    }
    // The arena arm, when a run asks for it: the same block built as a flat body so
    // the census can price it, and — in `replace` — built *instead of* the boxed
    // body, which is the only way the parse phase's peak becomes the arena's.
    if arena_mode() != ArenaMode::Off && census::active() {
        let mode = arena_mode();
        let mut builder = arena::Builder::new(file);
        match arena_block(&mut builder, block, lines, file) {
            Ok(body) => {
                let tree = builder.finish();
                census::record_arena(&tree, body);
                if mode == ArenaMode::Replace {
                    KEPT.with(|kept| kept.borrow_mut().push(tree));
                    return BodyTree::default();
                }
            }
            Err(refusal) => census::record_arena_refusal(&refusal),
        }
    }
    // A statement whose `#[cfg]` does not hold does not exist in this build:
    // ryu's `#[cfg(feature = "small")] { … }` block beside its
    // `#[cfg(not(feature = "small"))]` twin is one statement each, and the
    // dead one must not be checked. The tail is judged the same way.
    let mut stmts: Vec<StmtTree> = block
        .stmts
        .iter()
        .filter(|s| stmt_keeps(lines, s))
        .map(|s| stmt_tree(s, lines, file))
        .collect();
    let mut tail = None;
    // A block's last expression with no semicolon is its value. syn keeps it as a
    // `Stmt::Expr` with `None` for the semicolon, so it is moved out here rather
    // than typed as a statement whose value is dropped. "Last" is the last
    // *surviving* statement, not the last one written: a `#[cfg(any())]` block after
    // the kept one is gone in rustc too, so the kept block becomes the tail —
    // `{ #[cfg(all())] { true } #[cfg(any())] { false } }` is `true`, and taking
    // `block.stmts.last()` left the body with no value at all.
    if let Some(last) = block.stmts.iter().rev().find(|s| stmt_keeps(lines, s)) {
        let tail_expr = match last {
            syn::Stmt::Expr(expr, None) => Some(expr_tree(expr, lines, file)),
            // A trailing macro invocation with no semicolon is the block's value,
            // exactly as a trailing expression is; syn keeps it as `Stmt::Macro`
            // rather than `Stmt::Expr`.
            syn::Stmt::Macro(m) if m.semi_token.is_none() => Some(ExprTree {
                span: lines.span_of(syn::spanned::Spanned::span(&m.mac), file),
                kind: macro_expr(&m.mac, lines, file),
            }),
            _ => None,
        };
        if let Some(tree) = tail_expr {
            stmts.pop();
            tail = Some(Box::new(tree));
        }
    }
    BodyTree::new(BodyInner { stmts, tail })
}

/// Whether a statement survives its `#[cfg]`: the attributes syn carries on
/// the statement's own shape. An expression statement's attributes live on
/// the expression; a binding's on the local; a nested item's on the item.
#[cfg(feature = "syn-frontend")]
fn stmt_keeps(lines: &dyn SpanSource, s: &syn::Stmt) -> bool {
    match s {
        syn::Stmt::Local(local) => cfg_keeps(lines, &local.attrs),
        syn::Stmt::Item(item) => cfg_keeps(lines, &item_attrs(item)),
        syn::Stmt::Macro(m) => cfg_keeps(lines, &m.attrs),
        syn::Stmt::Expr(expr, _) => cfg_keeps(lines, &expr_attrs(expr)),
    }
}

/// The attributes one item carries, by kind: the same list [`item_tree`]
/// judges a top-level item by, for a nested one.
#[cfg(feature = "syn-frontend")]
fn item_attrs(item: &syn::Item) -> Vec<syn::Attribute> {
    match item {
        syn::Item::Const(c) => c.attrs.clone(),
        syn::Item::Enum(e) => e.attrs.clone(),
        syn::Item::ExternCrate(e) => e.attrs.clone(),
        syn::Item::Fn(f) => f.attrs.clone(),
        syn::Item::ForeignMod(f) => f.attrs.clone(),
        syn::Item::Impl(i) => i.attrs.clone(),
        syn::Item::Macro(m) => m.attrs.clone(),
        syn::Item::Mod(m) => m.attrs.clone(),
        syn::Item::Static(s) => s.attrs.clone(),
        syn::Item::Struct(s) => s.attrs.clone(),
        syn::Item::Trait(t) => t.attrs.clone(),
        syn::Item::TraitAlias(t) => t.attrs.clone(),
        syn::Item::Type(t) => t.attrs.clone(),
        syn::Item::Union(u) => u.attrs.clone(),
        syn::Item::Use(u) => u.attrs.clone(),
        syn::Item::Verbatim(_) => Vec::new(),
        _ => Vec::new(),
    }
}

#[cfg(feature = "syn-frontend")]
fn stmt_tree(s: &syn::Stmt, lines: &dyn SpanSource, file: FileId) -> StmtTree {
    let built = stmt_tree_inner(s, lines, file);
    census::record_stmt(&built.form);
    built
}

#[cfg(feature = "syn-frontend")]
fn stmt_tree_inner(s: &syn::Stmt, lines: &dyn SpanSource, file: FileId) -> StmtTree {
    use syn::spanned::Spanned;
    let cfg = lines.cfg_set();
    // A `#[cfg]`/`#[cfg_attr]` on a statement has already decided whether the
    // statement exists ([`stmt_keeps`] drops the ones whose predicate does not
    // hold), so a statement that reaches here has lost its attribute to that
    // judgement and lowers as itself — `proc-macro2` writes
    // `#[cfg(not(span_locations))] let _ = cursor;` on every target. What a
    // `#[cfg_attr]` *wrote* is a different matter: the attributes a statement
    // answers for are the ones that survived, and a lint level among them is inert
    // — it decides how loudly a diagnostic is reported and nothing about what runs
    // ([`lint_level_attr`]). A produced attribute that is not a lint level is
    // refused, and the refusal names what the predicate produced rather than the
    // meta-attribute that produced it.
    let carried = match s {
        syn::Stmt::Macro(m) => attr_run(m.attrs.iter().map(|attr| &attr.meta), cfg).carried,
        syn::Stmt::Local(l) => attr_run(l.attrs.iter().map(|attr| &attr.meta), cfg).carried,
        _ => Vec::new(),
    };
    let produced = carried.into_iter().find(|attr| !lint_level_attr(&attr.path));
    if let Some(attr) = produced {
        return StmtTree {
            span: lines.span_of(s.span(), file),
            form: StmtForm::Unsupported(stmt_attr_refusal(&attr)),
        };
    }
    let span = lines.span_of(s.span(), file);
    match s {
        syn::Stmt::Local(local) => {
            // syn wraps an annotated binding in `Pat::Type`, so `let x: i32 = 1`
            // arrives as a typed pattern around an identifier pattern. The type is
            // taken aside here and travels with whichever statement shape the
            // pattern turns out to be: a bare name is a [`LetStmt`] with it, and a
            // pattern is a [`LetPatStmt`] that checks the pattern against it.
            let (pat, annotated) = match &local.pat {
                syn::Pat::Type(typed) => (typed.pat.as_ref(), Some(ty_src(&typed.ty, cfg))),
                other => (other, None),
            };
            let single = match pat {
                syn::Pat::Ident(ident) if ident.subpat.is_none() => Some((
                    ident.ident.to_string(),
                    lines.span_of(ident.ident.span(), file),
                    ident.mutability.is_some(),
                )),
                _ => None,
            };
            match (&local.init, single, annotated) {
                // `let x;` — the binding a later assignment in the block fills in.
                (None, Some((name, name_span, mutable)), ty) => {
                    StmtTree {
                        span,
                        form: StmtForm::Let(Box::new(LetStmt { is_const: false, name, name_span, mutable, ty, init: None })),
                    }
                }
                // A pattern with no initializer has no place to store into, so it
                // keeps the named refusal a binding pattern always had.
                (None, None, _) => StmtTree {
                    span,
                    form: StmtForm::Unsupported(format!("a binding pattern (`{}`)", quote::quote!(#pat))),
                },
                (Some(init), Some((name, name_span, mutable)), ty) if init.diverge.is_none() => StmtTree {
                    span,
                    form: StmtForm::Let(Box::new(LetStmt {
    is_const: false,
                        name,
                        name_span,
                        mutable,
                        ty,
                        init: Some(expr_tree(&init.expr, lines, file)),
                    })),
                },
                // A pattern binding, or any binding with an `else` clause: the
                // shape, the refutability and the written type are the checker's
                // question, so all three are carried rather than judged here.
                (Some(init), _, annotated) => StmtTree {
                    span,
                    form: StmtForm::LetPat(Box::new(LetPatStmt {
                        pattern: pat_tree(pat, lines, file),
                        ty: annotated,
                        init: expr_tree(&init.expr, lines, file),
                        otherwise: init.diverge.as_ref().map(|(_, block)| expr_tree(block, lines, file)),
                    })),
                },
            }
        }
        // A `use` is the one nested item a body may write: its names belong to the
        // block's scope and nowhere else. Lint-level attributes are inert and
        // allowed on it (`format_err!` expands to `#[allow(unused_imports)] use …`).
        syn::Stmt::Item(syn::Item::Use(u))
            if u.attrs.iter().all(|attr| {
                attr.path().get_ident().map(|ident| ident.to_string()).is_some_and(|name| lint_level_attr(&name))
            }) =>
        {
            StmtTree {
                span,
                form: StmtForm::Use(use_tree(u, Attrs::default(), lines, file).leaves),
            }
        }
        // A `const` declared in a block is a name with one typed value, which is a
        // `let` with an annotation: rustc folds it at compile time and this build
        // reads it where it is written. The two differ only in when the value is
        // computed, and a constant expression has nothing to compute twice.
        syn::Stmt::Item(syn::Item::Const(c)) if c.attrs.is_empty() => StmtTree {
            span,
            form: StmtForm::Let(Box::new(LetStmt {
    is_const: true,
                name: c.ident.to_string(),
                name_span: lines.span_of(c.ident.span(), file),
                mutable: false,
                ty: Some(ty_src(&c.ty, cfg)),
                init: Some(expr_tree(&c.expr, lines, file)),
            })),
        },
        // A `macro_rules!` written in a block is a definition like an item, and
        // carries its tokens as one; it is registered for the block's own walk.
        syn::Stmt::Item(item @ syn::Item::Macro(m)) if m.mac.path.is_ident("macro_rules") => {
            let cfg = lines.cfg_set().cloned().unwrap_or_default();
            match item_tree_spans(item, lines, file, &cfg) {
                Some(tree) => StmtTree { span, form: StmtForm::Item(Box::new(tree)) },
                None => StmtTree { span, form: StmtForm::Unsupported("a nested item".to_owned()) },
            }
        }
        // An attributed `use` and a macro invocation keep the refusal they had:
        // a block's `use` is block-scoped by construction.
        syn::Stmt::Item(syn::Item::Use(_)) | syn::Stmt::Item(syn::Item::Macro(_)) => {
            StmtTree { span, form: StmtForm::Unsupported("a nested item".to_owned()) }
        }
        // Every other nested item is carried whole: the driver hoists it to the
        // enclosing module before derives expand and lowering writes its def
        // row, so a name it declares resolves exactly as a module item's does
        // and this statement computes nothing. An item its own `#[cfg]` drops
        // (`item_tree_spans` says `None`) was filtered by the statement walk
        // already; anything left that cannot be built keeps the named refusal
        // rather than a silently dropped definition.
        syn::Stmt::Item(item) => {
            let cfg = lines.cfg_set().cloned().unwrap_or_default();
            match item_tree_spans(item, lines, file, &cfg) {
                Some(tree) => StmtTree { span, form: StmtForm::Item(Box::new(tree)) },
                None => StmtTree { span, form: StmtForm::Unsupported("a nested item".to_owned()) },
            }
        }
        syn::Stmt::Expr(expr, _) => StmtTree { span, form: StmtForm::Expr(expr_tree(expr, lines, file)) },
        syn::Stmt::Macro(m) => StmtTree {
            span,
            form: StmtForm::Expr(ExprTree { span, kind: macro_expr(&m.mac, lines, file) }),
        },
    }
}

/// `cfg!(predicate)`'s answer for one invocation, when the invocation names
/// `cfg!` and its predicate is one this build reads: the `true`/`false` rustc's
/// expansion puts in its place. Both front ends make this fold, from the tokens
/// text rather than from a parsed node, because a `cfg!` in a body is parsed by
/// the fast body parser and a `cfg!` in a constant's initialiser by [`macro_expr`]
/// — and `fast_body_diff` holds the two trees to each other.
///
/// The predicate is decided against the same [`CfgSet`] a `#[cfg]` on an item is,
/// so an item and a constant cannot disagree about one build. `None` sends the
/// invocation back as written: a predicate this build cannot read is refused by
/// name downstream, never folded to `false`, because a wrong `false` compiles the
/// other arm of the program.
#[cfg(feature = "syn-frontend")]
pub(crate) fn cfg_bang_answer(path: &[String], leading_colon: bool, tokens: &str, cfg: &CfgSet) -> Option<bool> {
    if leading_colon || path.len() != 1 || path[0] != "cfg" {
        return None;
    }
    let meta = syn::parse_str::<syn::Meta>(tokens).ok()?;
    let predicate = cfg_expr(&meta).ok()?;
    Some(cfg.holds(&predicate))
}

/// How a macro invocation's argument list divides: the format string, the index
/// of the sink a writer macro takes, and where the formatting arguments start.
///
/// A format string is the *second* argument of a writer macro (`write!(f, "…")`)
/// and the first of every other one. A writer macro that writes only the
/// newline — `writeln!(f)` — has no literal at all and the sink is still its
/// first argument: rustc's `writeln!` expands to `f.write_fmt(format_args!("\n"))`,
/// and anyhow's `debug` writes one (`src/fmt.rs:33`). Every other macro with no
/// literal has no format (`println!(x)`), which expansion refuses by name.
///
/// Both front ends call this, so the fast body parser and `syn` cannot disagree
/// about which argument is the sink.
pub(crate) fn macro_arguments(
    path: &[String],
    len: usize,
    string_at: impl Fn(usize) -> Option<String>,
) -> (Option<String>, Option<usize>, usize) {
    let writer_macro = path.len() == 1 && matches!(path[0].as_str(), "write" | "writeln");
    match (string_at(0), string_at(1)) {
        (Some(text), _) => (Some(text), None, 1),
        (None, Some(text)) => (Some(text), Some(0), 2),
        (None, None) if writer_macro && len > 0 => (Some(String::new()), Some(0), 1),
        (None, None) => (None, None, 0),
    }
}

/// A macro invocation, with its token stream read as `"format", args…`.
#[cfg(feature = "syn-frontend")]
fn macro_expr(mac: &syn::Macro, lines: &dyn SpanSource, file: FileId) -> ExprKind {
    use syn::parse::Parser;
    use syn::spanned::Spanned;
    let path: Vec<String> = mac.path.segments.iter().map(|seg| seg.ident.to_string()).collect();
    let leading_colon = mac.path.leading_colon.is_some();
    let span = lines.span_of(mac.span(), file);
    let _ = span;
    // `cfg!(predicate)` is a `bool` literal wherever rustc expands it, and a
    // constant's initialiser is one of those places: `zmij` writes
    // `const COMPRESS: bool = cfg!(opt_level = "s");`, and every
    // `[u64; if Self::COMPRESS { … } else { … }]` that reads it refuses until the
    // constant has a value. [`cfg_bang_answer`] is the fold both front ends make,
    // so the tree this builds and the tree the body parser builds for one
    // invocation cannot disagree. A predicate this build cannot read is left as
    // the invocation it was written as, which the expansion pass refuses by name —
    // never folded to `false`, because a wrong `false` compiles the other arm.
    if let Some(cfg) = lines.cfg_set() {
        if let Some(answer) = cfg_bang_answer(&path, leading_colon, &mac.tokens.to_string(), cfg) {
            return ExprKind::Bool(answer);
        }
    }
    let parser = syn::punctuated::Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated;
    let parsed = match parser.parse2(mac.tokens.clone()) {
        Ok(parsed) => parsed,
        // The arguments are not a list of expressions, and saying so as "needs a
        // string literal as its format argument" named the wrong problem: a
        // chained comparison in the arguments is a syntax error, and `syn` is
        // rustc's parser, so its own words are rustc's (`comparison operators
        // cannot be chained`). It is recorded rather than refused here: a
        // `macro_rules!` macro chooses its own argument grammar, and
        // `m!(fn f() {})` is a legal invocation whose arguments are not
        // expressions at all. Expansion refuses with this message when the
        // builtin `println!` is what the path names.
        Err(err) => {
            return ExprKind::Macro(Box::new(MacroExpr {
                path,
                leading_colon,
                format: None,
                first: None,
                args: Vec::new(),
                arguments_error: Some(err.to_string()),
                tokens: retained(mac.tokens.clone()),
                from_expansion: EXPANSION_DEPTH.with(|open| open.get()) > 0,
                brace_delimited: matches!(mac.delimiter, syn::MacroDelimiter::Brace(_)),
            }));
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
    let (format, sink, rest) = macro_arguments(&path, exprs.len(), string_at);
    let first = sink.and_then(|index| exprs.get(index)).map(|expr| Box::new(expr_tree(expr, lines, file)));
    let args: Vec<ExprTree> = exprs[rest.min(exprs.len())..].iter().map(|expr| expr_tree(expr, lines, file)).collect();
    // A format string the transcriber wrote is in the macro's syntax context; one
    // a call site handed in through a fragment keeps the call site's.
    let from_expansion = format.as_deref().is_some_and(written_in_transcriber);
    ExprKind::Macro(Box::new(MacroExpr {
        path,
        leading_colon,
        format,
        first,
        args,
        arguments_error: None,
        tokens: retained(mac.tokens.clone()),
        from_expansion,
        brace_delimited: matches!(mac.delimiter, syn::MacroDelimiter::Brace(_)),
    }))
}

/// How deep an expression may nest before this build refuses it.
///
/// rustc has a `recursion_limit` of its own for the same reason: every walk of the
/// tree below recurses, and a ~700-term `a + b + …` overflowed this compiler's
/// stack and aborted with exit 134 and no diagnostic — after it had already
/// written an object. Refusing by name keeps a source program from crashing the
/// driver, and this bound is where this build's own margin sits rather than a copy
/// of rustc's number.
///
/// **The bound is measured against the stack the compile runs on, not guessed.** For
/// a chain `f(0u64) ^ f(1u64) ^ …` of N terms, `bustc` on the 64 MiB `COMPILE_STACK`
/// of `crates/busty-driver/src/main.rs` builds N = 3,328 and aborts with exit 134 at
/// N = 3,584, so the walk's own ceiling is about 3.45k terms. 2,048 is 1.6x under
/// that ceiling and 1.44x above the deepest rung the flat ladder needs (the 444k
/// portable crate's `entry()` chains 1,423 module calls), which is why it is this
/// number: a program one term past it is refused by name, and a program the ladder
/// needs is compiled. Raising it further means raising `COMPILE_STACK` first and
/// re-measuring that boundary — the abort costs real resident pages as well, 79 MB
/// peak at 3,072 terms against 55 MB at 2,048, because the frames are stack the
/// process actually touches.
///
/// `fast/body.rs` carries the same number and its own copy of this reasoning: the two
/// front ends must refuse at the same depth, or a program's outcome depends on which
/// one read its body.
#[cfg(feature = "syn-frontend")]
const MAX_EXPR_DEPTH: usize = 2048;

#[cfg(feature = "syn-frontend")]
thread_local! {
    /// The number of `expr_tree` frames open on this thread.
    static EXPR_DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The number of nested blocks open on this thread. Blocks are statements
    /// rather than expressions, so the expression budget above does not see them,
    /// and each level costs this build about three times the one inside it.
    static BLOCK_DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The string literals each expansion in progress was written with, innermost
    /// last. A format string the transcriber wrote resolves its inline argument in
    /// the macro's context, which this build does not model; one a call site passed
    /// through `$x:literal` keeps the call site's, which is the scope the parse has.
    static TRANSCRIBER_LITERALS: std::cell::RefCell<Vec<Vec<String>>> =
        const { std::cell::RefCell::new(Vec::new()) };
    /// How many `macro_rules!` expansions are being parsed on this thread. An
    /// inline format argument (`println!("{x}")`) resolves a name against the
    /// scope it is written in, and these tokens are written in a transcriber:
    /// rustc's hygiene puts them in the macro's own context, where a caller's
    /// local is not visible (`E0425`), and this build has no contexts to read
    /// that from. The count is what lets the formatter refuse that shape instead
    /// of resolving the caller's name — a different program.
    static EXPANSION_DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Parse expansion output under the expansion count, so a name the output writes
/// in a format string is refused rather than resolved at the call site.
#[cfg(feature = "syn-frontend")]
fn as_expansion<T>(literals: Vec<String>, f: impl FnOnce() -> T) -> T {
    EXPANSION_DEPTH.with(|open| open.set(open.get() + 1));
    TRANSCRIBER_LITERALS.with(|stack| stack.borrow_mut().push(literals));
    let out = f();
    TRANSCRIBER_LITERALS.with(|stack| stack.borrow_mut().pop());
    EXPANSION_DEPTH.with(|open| open.set(open.get().saturating_sub(1)));
    out
}

/// Whether the format string being parsed was written by the transcriber of the
/// expansion in progress, as opposed to passed in through a fragment.
#[cfg(feature = "syn-frontend")]
fn written_in_transcriber(format: &str) -> bool {
    // Every frame, not only the innermost: a literal one transcriber wrote and
    // handed to a macro it calls is still that transcriber's, and the inner
    // expansion's own frame does not hold it. Membership by text cannot tell two
    // literals of one text apart, which is why the refusal is documented as
    // broader than rustc's.
    TRANSCRIBER_LITERALS.with(|stack| {
        stack.borrow().iter().any(|set| set.iter().any(|text| text == format))
    })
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

/// A loop's label, as the name the program wrote without its quote: `'outer` is
/// `outer`, which is the name a `break 'outer` matches.
#[cfg(feature = "syn-frontend")]
fn label_name(label: Option<&syn::Label>) -> Option<String> {
    label.map(|label| label.name.ident.to_string())
}

/// The same name a `break 'a` / `continue 'a` writes, which `syn` reads as a
/// lifetime rather than a loop head's label.
#[cfg(feature = "syn-frontend")]
fn lifetime_name(label: Option<&syn::Lifetime>) -> Option<String> {
    label.map(|label| label.ident.to_string())
}

#[cfg(feature = "syn-frontend")]
fn expr_tree(expr: &syn::Expr, lines: &dyn SpanSource, file: FileId) -> ExprTree {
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
    census::record_expr(&built.kind);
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
fn expr_tree_at(expr: &syn::Expr, lines: &dyn SpanSource, file: FileId) -> ExprTree {
    use quote::ToTokens;
    use syn::spanned::Spanned;
    let cfg = lines.cfg_set();
    let span = lines.span_of(expr.span(), file);
    let kind = match expr {
        syn::Expr::Paren(paren) => return expr_tree(&paren.expr, lines, file),
        syn::Expr::Group(group) => return expr_tree(&group.expr, lines, file),
        syn::Expr::Lit(lit) => match &lit.lit {
            syn::Lit::Int(int) => match int_suffix_and_value(int) {
                Some((value, suffix)) => ExprKind::Int { value: value.into(), suffix },
                None => ExprKind::Unsupported(format!("the integer literal `{}`", int.to_token_stream())),
            },
            syn::Lit::Float(float) => match float_suffix_and_value(float) {
                Some((value, suffix)) => ExprKind::Float { value, suffix },
                None => ExprKind::Unsupported(format!("the float literal `{}`", float.to_token_stream())),
            },
            syn::Lit::Bool(value) => ExprKind::Bool(value.value),
            syn::Lit::Char(value) => ExprKind::Char(value.value() as u32),
            syn::Lit::Str(text) => ExprKind::Str(text.value()),
            // `b"…"`: the bytes, as written. `A` and a `\`-continued line are
            // already unescaped by the parser, and a raw `br#"…"#` arrives here too.
            // One a packer wrote stands for the array it replaced, and lowers
            // back to that array here.
            syn::Lit::ByteStr(text) => match decode_packed_array(&text.value(), span) {
                Some(kind) => kind,
                None => ExprKind::ByteStr(text.value()),
            },
            // `b'x'` is a `u8` the program wrote as a byte, so it is an integer
            // literal of that suffix rather than a `char`.
            syn::Lit::Byte(byte) => ExprKind::Int { value: (byte.value() as i128).into(), suffix: Some(IntTy::U8) },
            other => ExprKind::Unsupported(format!("the literal `{}`", other.to_token_stream())),
        },
        syn::Expr::Path(path) if path.qself.is_none() => {
            // `f::<T>` with no call names one instantiation, and the fast parser
            // reads the same arguments the same way: lifetimes are dropped, a const
            // argument folds, and arguments on an earlier segment stay refused.
            // Anything this front end cannot read is refused here rather than read
            // past, because `syn` is the reference tree the differential test
            // compares the fast parser against.
            let mut type_args: Vec<TySrc> = Vec::new();
            let mut qualifier_type_args: Vec<TySrc> = Vec::new();
            let mut early_args = 0;
            let last = path.path.segments.len().saturating_sub(1);
            for (position, segment) in path.path.segments.iter().enumerate() {
                match &segment.arguments {
                    syn::PathArguments::None => {}
                    syn::PathArguments::AngleBracketed(written) => {
                        let target = if position == last {
                            &mut type_args
                        } else if early_args == 0 {
                            early_args += 1;
                            &mut qualifier_type_args
                        } else {
                            return ExprTree {
                                span,
                                kind: ExprKind::Unsupported(format!("the path `{}`", quote::quote!(#path))),
                            };
                        };
                        for arg in &written.args {
                            match arg {
                                syn::GenericArgument::Lifetime(_) => {}
                                _ => match generic_arg_src(arg, cfg) {
                                    Some(src) => target.push(src),
                                    None => {
                                        return ExprTree {
                                            span,
                                            kind: ExprKind::Unsupported(format!("the path `{}`", quote::quote!(#path))),
                                        }
                                    }
                                },
                            }
                        }
                    }
                    _ => {
                        return ExprTree {
                            span,
                            kind: ExprKind::Unsupported(format!("the path `{}`", quote::quote!(#path))),
                        }
                    }
                }
            }
            if !qualifier_type_args.is_empty() && !type_args.is_empty() {
                return ExprTree {
                    span,
                    kind: ExprKind::Unsupported(format!("the path `{}`", quote::quote!(#path))),
                };
            }
            let segments = path_segments(&path.path);
            match segments.is_empty() {
                true => ExprKind::Unsupported(format!("the path `{}`", quote::quote!(#path))),
                false => ExprKind::Path(Box::new(PathExpr { segments, type_args, span, qualifier_type_args })),
            }
        }
        // `<T as Trait>::N`: an associated constant read through a trait, or a
        // chain of associated types ending in the constant or function the
        // expression reads (`<<V as Vector>::Eq as CmpEq>::Mask::first_offset`).
        syn::Expr::Path(path) => match qualified_path_src(path, cfg) {
            Some((self_ty, trait_path, items)) => {
                ExprKind::QualifiedPath(Box::new(QualifiedPathExpr { self_ty, trait_path, items, span }))
            }
            None => ExprKind::Unsupported(format!("the path `{}`", quote::quote!(#path))),
        },
        syn::Expr::Field(field) => {
            let field_name = match &field.member {
                syn::Member::Named(ident) => FieldName::Named(ident.to_string()),
                syn::Member::Unnamed(index) => FieldName::Index(index.index),
            };
            ExprKind::Field(Box::new(FieldExpr {
                base: Box::new(expr_tree(&field.base, lines, file)),
                field: field_name,
                field_span: lines.span_of(field.member.span(), file),
            }))
        }
        syn::Expr::Struct(literal) => {
            // `Wrap::<i64> { v: 0 }`: the turbofish on the *last* segment names the
            // instantiation the literal builds. Arguments on an earlier segment
            // (`A::<T>::B { … }`) are still a shape this build does not read.
            let count = literal.path.segments.len();
            let mut type_args: Vec<TySrc> = Vec::new();
            for (index, segment) in literal.path.segments.iter().enumerate() {
                let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else { continue };
                if index + 1 != count {
                    return ExprTree {
                        span,
                        kind: ExprKind::Unsupported(format!("the type `{}`", quote::quote!(#literal.path))),
                    };
                }
                for argument in &arguments.args {
                    match argument {
                        syn::GenericArgument::Lifetime(_) => {}
                        _ => match generic_arg_src(argument, cfg) {
                            Some(src) => type_args.push(src),
                            None => {
                                return ExprTree {
                                    span,
                                    kind: ExprKind::Unsupported(format!(
                                        "a struct literal whose type arguments include `{}`",
                                        quote::quote!(#argument)
                                    )),
                                };
                            }
                        },
                    }
                }
            }
            let segments = path_segments(&literal.path);
            let rest = literal.rest.as_ref().map(|base| Box::new(expr_tree(base, lines, file)));
            let mut fields = Vec::with_capacity(literal.fields.len());
            for field in &literal.fields {
                // `#[cfg]` on a field initializer decides whether it is written at
                // all: `Cursor { rest, #[cfg(span_locations)] off: … }` is how
                // `proc-macro2` fills a struct whose `off` field the same cfg gates,
                // and keeping the initializer regardless named a field the struct no
                // longer has (rustc's program, this build's `E0560`). The verdict is
                // the one an item's attributes get, so an expression and the
                // declaration it names cannot disagree about one build.
                if !cfg_keeps(lines, &field.attrs) {
                    continue;
                }
                fields.push((
                    match &field.member {
                        syn::Member::Named(ident) => FieldName::Named(ident.to_string()),
                        syn::Member::Unnamed(index) => FieldName::Index(index.index),
                    },
                    expr_tree(&field.expr, lines, file),
                    lines.span_of(field.span(), file),
                ));
            }
            ExprKind::StructLit(Box::new(StructLitExpr { path: segments, path_span: span, type_args, fields, rest }))
        }
        syn::Expr::Try(try_expr) => ExprKind::Try(Box::new(expr_tree(&try_expr.expr, lines, file))),
        // `()` is the unit value, which this build has and a tuple of one or more
        // elements it does not.
        syn::Expr::Tuple(tuple) if tuple.elems.is_empty() => ExprKind::Unit,
        syn::Expr::Reference(reference) => ExprKind::Ref {
            mutable: reference.mutability.is_some(),
            inner: Box::new(expr_tree(&reference.expr, lines, file)),
        },
        // `&raw const place` / `&raw mut place`: rustc's raw borrow — a place's
        // address without a reference in between — is the same tree
        // `ptr::addr_of!` builds, so the two spellings are one expression and
        // one lowering.
        syn::Expr::RawAddr(raw) => ExprKind::AddrOfRaw {
            mutable: matches!(raw.mutability, syn::PointerMutability::Mut(_)),
            inner: Box::new(expr_tree(&raw.expr, lines, file)),
        },
        syn::Expr::MethodCall(call) => {
            // `x.format::<u8>(…)` names the method's own parameters: a turbofish
            // that is anything but types — a lifetime, an associated-type binding —
            // is a spelling this build does not carry.
            let mut type_args = Vec::new();
            if let Some(written) = &call.turbofish {
                for arg in &written.args {
                    match arg {
                        syn::GenericArgument::Lifetime(_) => {}
                        _ => match generic_arg_src(arg, cfg) {
                            Some(src) => type_args.push(src),
                            None => {
                                return ExprTree {
                                    span,
                                    kind: ExprKind::Unsupported(format!(
                                        "the method call `{}` (a turbofish argument that is not a type)",
                                        quote::quote!(#call)
                                    )),
                                };
                            }
                        },
                    }
                }
            }
            ExprKind::MethodCall(Box::new(MethodCallExpr {
                receiver: Box::new(expr_tree(&call.receiver, lines, file)),
                name: call.method.to_string(),
                name_span: lines.span_of(call.method.span(), file),
                type_args,
                args: call
                    .args
                    .iter()
                    .filter(|arg| cfg_keeps(lines, &expr_attrs(arg)))
                    .map(|arg| expr_tree(arg, lines, file))
                    .collect(),
            }))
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
                    syn::Pat::Type(annotated) => (annotated.pat.as_ref(), Some(ty_src(&annotated.ty, cfg))),
                    other => (other, None),
                };
                // A closure parameter is a pattern, read here by the same
                // function every `match` arm goes through: `|(a, b)|`, `|S { x }|`,
                // `|&x|`, `|mut x|` and `|ref x|` are the shapes it builds.
                let pattern = pat_tree(pat, lines, file);
                params.push(ClosureParamTree { pattern, ty, span: lines.span_of(input.span(), file) });
            }
            let ret = match &closure.output {
                syn::ReturnType::Default => None,
                syn::ReturnType::Type(_, ty) => Some(ty_src(ty, cfg)),
            };
            ExprKind::Closure(Box::new(ClosureExpr {
                params,
                body: Box::new(expr_tree(&closure.body, lines, file)),
                by_move: closure.capture.is_some(),
                ret,
            }))
        }
        syn::Expr::Match(found) => {
            let scrutinee = expr_tree(&found.expr, lines, file);
            let mut arms = Vec::with_capacity(found.arms.len());
            // A `#[cfg]` on an arm decides whether that arm is compiled at all, the
            // same rule a statement, a struct-literal field and an associated item
            // already get. `proc-macro2`'s `parse.rs:187` writes both arms of one
            // `match` gated on `span_locations`, and the arm this host drops names a
            // tuple pattern the kept one does not.
            for arm in found.arms.iter().filter(|arm| cfg_keeps(lines, &arm.attrs)) {
                arms.push(ArmTree {
                    pattern: pat_tree(&arm.pat, lines, file),
                    guard: arm.guard.as_ref().map(|(_, guard)| expr_tree(guard, lines, file)),
                    body: expr_tree(&arm.body, lines, file),
                    span: lines.span_of(arm.span(), file),
                });
            }
            ExprKind::Match(Box::new(MatchExpr { scrutinee: Box::new(scrutinee), arms, for_head: false }))
        }
        syn::Expr::Unary(unary) => {
            let unop = match unary.op {
                syn::UnOp::Neg(_) => UnOp::Neg,
                syn::UnOp::Not(_) => UnOp::Not,
                syn::UnOp::Deref(_) => UnOp::Deref,
                // syn's `UnOp` is exhaustive over the three operators above, so
                // this arm is unreachable today rather than a refusal anyone can
                // reach.
                _ => {
                    return ExprTree { span, kind: ExprKind::Unsupported("a borrow in an expression position".to_owned()) };
                }
            };
            ExprKind::Unary(unop, Box::new(expr_tree(&unary.expr, lines, file)))
        }
        syn::Expr::Unsafe(block) => ExprKind::Unsafe(Box::new(expr_tree(
            &syn::Expr::Block(syn::ExprBlock {
                attrs: Vec::new(),
                label: None,
                block: block.block.clone(),
            }),
            lines,
            file,
        ))),
        syn::Expr::Cast(cast) => ExprKind::Cast(Box::new(CastExpr {
            value: Box::new(expr_tree(&cast.expr, lines, file)),
            ty: ty_src(&cast.ty, cfg),
        })),
        syn::Expr::Binary(binary) if assign_op(&binary.op).is_some() => {
            // `a op= b` is `a = a op b`, and that desugaring reads the place twice
            // where rustc reads it once. It is exact for a place with no side
            // effect, so a place that has one is refused by name rather than
            // evaluated twice: a silently different program is the one thing worse
            // than a refusal.
            if !side_effect_free(&binary.left) {
                let place = &binary.left;
                // An indexed place whose index is not a name is the one shape the
                // desugaring below cannot repeat: bind the index once and write
                // through the binding. Everything else stays refused by name.
                if let syn::Expr::Index(index) = &**place {
                    if side_effect_free(&index.expr) && !side_effect_free(&index.index) {
                        let op = binop(assign_op(&binary.op).expect("guarded above")).expect("a compound operator is a binary one");
                        return indexed_compound_assign(
                            expr_tree(&index.expr, lines, file),
                            expr_tree(&index.index, lines, file),
                            op,
                            expr_tree(&binary.right, lines, file),
                            span,
                        );
                    }
                }
                return ExprTree {
                    span,
                    kind: ExprKind::Unsupported(format!(
                        "a compound assignment to `{}` (reading that place twice would evaluate it twice)",
                        quote::quote!(#place)
                    )),
                };
            }
            let op = assign_op(&binary.op).expect("guarded above");
            let desugared = syn::Expr::Assign(syn::ExprAssign {
                attrs: Vec::new(),
                left: binary.left.clone(),
                eq_token: Default::default(),
                right: Box::new(syn::Expr::Binary(syn::ExprBinary {
                    attrs: Vec::new(),
                    left: binary.left.clone(),
                    op: op.clone(),
                    right: binary.right.clone(),
                })),
            });
            // The operator survives the desugaring: `a += b` is `a = a + b` for a
            // built-in type and `AddAssign::add_assign(&mut a, b)` for a type whose
            // impl the crate wrote. Which one it is depends on `a`'s type, so the
            // checker asks, and the tree carries both facts to it.
            let compound = binop(op);
            let mut tree = expr_tree(&desugared, lines, file);
            // The desugared node is this layer's own construction, and its
            // `eq_token` carries a default span, so `syn` cannot join it to the two
            // operands and the node's span collapses to the left one's. The written
            // expression is the one whose span this node has: `mixed += a * 10 + n`
            // is nineteen bytes in both front ends, not the five of `mixed`.
            tree.span = span;
            if let (Some(compound), ExprKind::Assign(payload)) = (compound, &tree.kind) {
                let AssignExpr { place, value, compound: _ } = &**payload;
                // The operand's own node is the desugared `a op b`, which is this
                // layer's construction and carries the same default-span operator,
                // so it takes the written expression's span for the same reason the
                // node above does.
                let mut value = value.clone();
                value.span = span;
                tree = ExprTree {
                    span: tree.span,
                    kind: ExprKind::Assign(Box::new(AssignExpr {
                        place: place.clone(),
                        compound: Some(compound),
                        value,
                    })),
                };
            }
            return tree;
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
            // A turbofish names the instantiation: `size_of::<[u8; 24]>()` is a
            // call whose whole answer depends on the type it names, and a
            // program has no other way to say it. The list is read off the last
            // segment, which is the one a function's type arguments belong to;
            // an argument list on an earlier segment (`a::<T>::b()`) is not a
            // shape this build reads.
            let mut type_args = Vec::new();
            // `(f)(args)` is the same call as `f(args)`: parentheses around a
            // callee are the call's own syntax, so they are read through before
            // the shape decides whether this is a call by name or a call through
            // a value.
            let func = match call.func.as_ref() {
                syn::Expr::Paren(paren) => &*paren.expr,
                syn::Expr::Group(group) => &*group.expr,
                other => other,
            };
            let callee = match func {
                // A call's callee is any path this layer can resolve: `f`,
                // `Point::new`, `shapes::area`, `crate::shapes::area`.
                syn::Expr::Path(path) if path.qself.is_none() && !path.path.segments.is_empty() => {
                    let func = &path.path;
                    let (last, leading) = match path.path.segments.iter().next_back() {
                        Some(last) => (last, path.path.segments.iter().rev().skip(1).collect::<Vec<_>>()),
                        None => {
                            return ExprTree {
                                span,
                                kind: ExprKind::Unsupported(format!("a call of `{}`", quote::quote!(#func))),
                            };
                        }
                    };
                    // `MaybeUninit::<[u8; 4]>::uninit()`: the type arguments belong
                    // to the *type* the call is written on, and this build settles a
                    // call's type arguments at its end. They are the same arguments —
                    // `MaybeUninit::<u8>::uninit()` is `<MaybeUninit<u8>>::uninit` —
                    // so one list is read as the call's own. Two lists are two
                    // spellings of one call, and are refused by name.
                    let leading_args: Vec<&syn::AngleBracketedGenericArguments> = leading
                        .iter()
                        .filter_map(|segment| match &segment.arguments {
                            syn::PathArguments::AngleBracketed(arguments) => Some(arguments),
                            _ => None,
                        })
                        .collect();
                    let last_has_args = !matches!(last.arguments, syn::PathArguments::None);
                    if leading_args.len() > 1 || (leading_args.len() == 1 && last_has_args) {
                        return ExprTree {
                            span,
                            kind: ExprKind::Unsupported(format!(
                                "a call whose path writes type arguments on a type (`{}`) as well as on the function: this build reads one list, so write one of them",
                                quote::quote!(#func)
                            )),
                        };
                    }
                    if let Some(arguments) = leading_args.first() {
                        for argument in &arguments.args {
                            match generic_arg_src(argument, cfg) {
                                Some(src) => type_args.push(src),
                                None => {
                                    return ExprTree {
                                        span,
                                        kind: ExprKind::Unsupported(format!(
                                            "a call whose type arguments include `{}`",
                                            quote::quote!(#argument)
                                        )),
                                    };
                                }
                            }
                        }
                    }
                    match &last.arguments {
                        syn::PathArguments::None => {}
                        syn::PathArguments::AngleBracketed(arguments) => {
                            for argument in &arguments.args {
                                match argument {
                                    // `f::<'a, i64>` names one function: the lifetime
                                    // is erased and the type arguments are the ones
                                    // that decide which.
                                    syn::GenericArgument::Lifetime(_) => {}
                                    // A const argument (`f::<3>`, `f::<{ N + 1 }>`)
                                    // is carried as a value spelling, never as a
                                    // type: `generic_arg_src` reads it, and a
                                    // spelling it does not carry is refused by
                                    // name rather than dropped.
                                    _ => match generic_arg_src(argument, cfg) {
                                        Some(src) => type_args.push(src),
                                        None => {
                                            return ExprTree {
                                                span,
                                                kind: ExprKind::Unsupported(format!(
                                                    "a call whose type arguments include `{}`",
                                                    quote::quote!(#argument)
                                                )),
                                            };
                                        }
                                    },
                                }
                            }
                        }
                        syn::PathArguments::Parenthesized(_) => {
                            return ExprTree {
                                span,
                                kind: ExprKind::Unsupported(format!("a call of `{}`", quote::quote!(#func))),
                            };
                        }
                    }
                    path_segments(&path.path)
                }
                // `(self.call)(args)`: the callee is a value, read as an expression
                // and called at the signature it has. `expr_tree` strips the
                // parentheses the call's own syntax allows around it.
                other => {
                    let callee = expr_tree(other, lines, file);
                    let args = call
                        .args
                        .iter()
                        .filter(|arg| cfg_keeps(lines, &expr_attrs(arg)))
                        .map(|arg| expr_tree(arg, lines, file))
                        .collect();
                    return ExprTree { span, kind: ExprKind::CallValue(Box::new(CallValueExpr { callee: Box::new(callee), args })) };
                }

            };
            ExprKind::Call(Box::new(CallExpr {
                callee,
                callee_span: lines.span_of(func.span(), file),
                type_args,
                args: call
                    .args
                    .iter()
                    .filter(|arg| cfg_keeps(lines, &expr_attrs(arg)))
                    .map(|arg| expr_tree(arg, lines, file))
                    .collect(),
            }))
        }
        syn::Expr::If(or_if) => {
            let then = block_tree(&or_if.then_branch, lines, file);
            let otherwise = match &or_if.else_branch {
                Some((_, branch)) => Some(Box::new(expr_tree(branch, lines, file))),
                None => None,
            };
            match condition_has_let(&or_if.cond) {
                true => condition_tree(&or_if.cond, then, otherwise, span, lines, file),
                false => ExprKind::If(Box::new(IfExpr {
                    cond: Box::new(expr_tree(&or_if.cond, lines, file)),
                    then,
                    otherwise,
                })),
            }
        }
        syn::Expr::While(whilst) => {
            let label = label_name(whilst.label.as_ref());
            // `while let PAT = EXPR { … }` is a `loop` whose body branches on the
            // pattern and `break`s when it does not hold: the desugaring below
            // leaves the else slot as that `break`, which leaves the loop this
            // label names.
            if condition_has_let(&whilst.cond) {
                let body = block_tree(&whilst.body, lines, file);
                let leave = Some(Box::new(ExprTree { span, kind: ExprKind::Break { label: None } }));
                let test = condition_tree(&whilst.cond, body, leave, span, lines, file);
                ExprKind::Loop(Box::new(LoopExpr {
                    label,
                    body: BodyTree::new(BodyInner {
                        stmts: vec![StmtTree { span, form: StmtForm::Expr(ExprTree { span, kind: test }) }],
                        tail: None,
                    }),
                }))
            } else {
                ExprKind::While(Box::new(WhileExpr {
                    label,
                    cond: Box::new(expr_tree(&whilst.cond, lines, file)),
                    body: block_tree(&whilst.body, lines, file),
                }))
            }
        }
        syn::Expr::Loop(looping) => ExprKind::Loop(Box::new(LoopExpr {
            label: label_name(looping.label.as_ref()),
            body: block_tree(&looping.body, lines, file),
        })),
        // A label on a block — `'a: { break 'a; }` — names a break target that is
        // not a loop, and lowering the block without it would hand that `break` to
        // the enclosing loop instead. It is refused by name, the one wording the
        // zero-`syn` parser refuses it with.
        syn::Expr::Block(block) => match label_name(block.label.as_ref()) {
            None => ExprKind::Block(Box::new(block_tree(&block.block, lines, file))),
            Some(written) => ExprKind::Unsupported(format!("a label on anything but a loop (`'{written}: …`)")),
        },
        syn::Expr::Return(ret) => ExprKind::Return(ret.expr.as_ref().map(|e| Box::new(expr_tree(e, lines, file)))),
        syn::Expr::Break(broken) => match (&broken.label, &broken.expr) {
            // A label on a `break` names the loop it leaves. It is kept here and
            // resolved to a loop by the check, which is the pass that holds the
            // stack of loops the name can mean.
            (label, None) => ExprKind::Break { label: lifetime_name(label.as_ref()) },
            (None, Some(value)) => {
                ExprKind::Unsupported(format!("a `break` with a value (`break {}`)", quote::quote!(#value)))
            }
            (Some(label), Some(value)) => ExprKind::Unsupported(format!(
                "a labelled `break` with a value (`break {} {}`)",
                label.ident,
                quote::quote!(#value)
            )),
        },
        syn::Expr::Continue(went_on) => ExprKind::Continue { label: lifetime_name(went_on.label.as_ref()) },
        // `a[i] = v` is not a place this build projects into; it is its own shape,
        // because the write goes through a run-time bounds check and a place
        // cannot carry one.
        syn::Expr::Assign(assign) => match (&*assign.left, &*assign.right) {
            (syn::Expr::Index(index), value) => ExprKind::IndexAssign {
                base: Box::new(expr_tree(&index.expr, lines, file)),
                index: Box::new(expr_tree(&index.index, lines, file)),
                value: Box::new(expr_tree(value, lines, file)),
            },
            (syn::Expr::Unary(unary), value) if matches!(unary.op, syn::UnOp::Deref(_)) => ExprKind::DerefAssign {
                place: Box::new(expr_tree(&unary.expr, lines, file)),
                value: Box::new(expr_tree(value, lines, file)),
            },
            (syn::Expr::Infer(_), value) => {
                ExprKind::Discard(Box::new(expr_tree(value, lines, file)))
            }
            _ => match place_tree(&assign.left, lines, file) {
                Some(place) => ExprKind::Assign(Box::new(AssignExpr {
                    place,
                    compound: None,
                    value: Box::new(expr_tree(&assign.right, lines, file)),
                })),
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
                    let syn::Expr::Field(field) = &*assign.left else { unreachable!() };
                    let field_name = match &field.member {
                        syn::Member::Named(ident) => FieldName::Named(ident.to_string()),
                        syn::Member::Unnamed(index) => FieldName::Index(index.index),
                    };
                    ExprKind::FieldAssign(Box::new(FieldAssignExpr {
                        base: Box::new(expr_tree(&field.base, lines, file)),
                        field: field_name,
                        field_span: lines.span_of(field.member.span(), file),
                        value: Box::new(expr_tree(&assign.right, lines, file)),
                    }))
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
            // A label names the loop a `break` leaves; it is kept on the head and
            // resolved by the check.
            let label = label_name(for_loop.label.as_ref());
            // `for (k, v) in &map`, `for &b in bytes`: the head is a pattern, and
            // the checker lowers it with the binder `match` uses. The shape of the
            // head is not decided here, so a pattern this build does not implement
            // is refused by the binder that cannot read it, at its own span.
            ExprKind::For(Box::new(ForExpr {
                label,
                head: pat_tree(&for_loop.pat, lines, file),
                iter: Box::new(expr_tree(&for_loop.expr, lines, file)),
                body: block_tree(&for_loop.body, lines, file),
            }))
        }
        // `()` is a value, and a tuple with elements is one too.
        syn::Expr::Tuple(tuple) if tuple.elems.is_empty() => ExprKind::Unit,
        syn::Expr::Tuple(tuple) => {
            ExprKind::Tuple(tuple.elems.iter().map(|element| expr_tree(element, lines, file)).collect())
        }
        other => ExprKind::Unsupported(expr_name(other)),
    };
    ExprTree { span, kind }
}

/// Whether a condition holds a `let` clause — the `if let` and `while let` shapes,
/// and the `&&` chains of them rustc calls let-chains. A `let` anywhere but the
/// chain positions is refused by name further down, so this only has to see the
/// ones this build reads: a bare `let` and the `&&` chain it sits in.
#[cfg(feature = "syn-frontend")]
fn condition_has_let(cond: &syn::Expr) -> bool {
    match cond {
        syn::Expr::Let(_) => true,
        syn::Expr::Binary(binary) => condition_has_let(&binary.left) || condition_has_let(&binary.right),
        syn::Expr::Paren(paren) => condition_has_let(&paren.expr),
        _ => false,
    }
}

/// An `if`/`while` condition with a `let` in it, lowered to the `match` it means.
///
/// `if let PAT = EXPR { THEN } else { ELSE }` is `match EXPR { PAT => THEN, _ => ELSE }`,
/// and a chain is the same rewriting one clause at a time: in
/// `if A && B { THEN } else { ELSE }` the right clause's own match becomes the
/// left clause's then-branch and `ELSE` is carried to both. Duplicating `ELSE` is
/// what rustc's HIR lowering does too, and only one copy ever runs.
///
/// The else slot is what differs between the two statements: an `if` without an
/// `else` gets `()` and a `while let` is handed a `break`, so its loop leaves when
/// the pattern does not hold. `ELSE` is `None` for a `while`, which is why the
/// caller always supplies the `break`.
#[cfg(feature = "syn-frontend")]
fn condition_tree(
    cond: &syn::Expr,
    then: BodyTree,
    otherwise: Option<Box<ExprTree>>,
    span: Span,
    lines: &dyn SpanSource,
    file: FileId,
) -> ExprKind {
    match cond {
        syn::Expr::Paren(paren) => condition_tree(&paren.expr, then, otherwise, span, lines, file),
        syn::Expr::Let(let_expr) => {
            let taken = ExprTree { span, kind: ExprKind::Block(Box::new(then)) };
            let untaken = otherwise.unwrap_or_else(|| Box::new(ExprTree { span, kind: ExprKind::Unit }));
            ExprKind::Match(Box::new(MatchExpr {
                scrutinee: Box::new(expr_tree(&let_expr.expr, lines, file)),
                for_head: false,
                arms: vec![
                    ArmTree {
                        pattern: pat_tree(&let_expr.pat, lines, file),
                        guard: None,
                        body: taken,
                        span,
                    },
                    ArmTree { pattern: PatTree::Wild, guard: None, body: *untaken, span },
                ],
            }))
        }
        syn::Expr::Binary(binary) if matches!(binary.op, syn::BinOp::And(_)) => {
            let taken = condition_tree(&binary.right, then, otherwise.clone(), span, lines, file);
            let then = BodyTree::new(BodyInner {
                stmts: Vec::new(),
                tail: Some(Box::new(ExprTree { span, kind: taken })),
            });
            condition_tree(&binary.left, then, otherwise, span, lines, file)
        }
        // `t || let Some(x) = o`: rustc forbids `||` beside a `let` in a condition,
        // and that is the sentence it reports. Naming the `let` instead would
        // describe a let-chain the program does not have: the operator is what
        // rustc refuses.
        syn::Expr::Binary(binary)
            if matches!(binary.op, syn::BinOp::Or(_))
                && (condition_has_let(&binary.left) || condition_has_let(&binary.right)) =>
        {
            ExprKind::Unsupported(crate::fast::body::LET_CHAIN_OR_REFUSAL.to_owned())
        }
        // A `let` anywhere else in a condition (`!let …`, the left side of `==`) is
        // not a chain rustc reads either, and the plain lowering refuses it by name
        // when it meets the `let` expression itself.
        other => ExprKind::If(Box::new(IfExpr {
            cond: Box::new(expr_tree(other, lines, file)),
            then,
            otherwise,
        })),
    }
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
        syn::Expr::Tuple(_) => "an expression containing a tuple".to_owned(),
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

/// An assignable place, read from the left side of an `=`: a local, a chain of
/// field projections, and any leading `*` dereferences. Anything else (`a[i]`)
/// is not a place this layer writes, and the caller refuses it by name rather
/// than lowering half of it.
#[cfg(feature = "syn-frontend")]
fn place_tree(expr: &syn::Expr, lines: &dyn SpanSource, file: FileId) -> Option<PlaceTree> {
    use syn::spanned::Spanned;
    let mut derefs = 0;
    let mut fields = Vec::new();
    let mut derefs = 0;
    let mut cursor = expr;
    // `*b = v` and `(*b).x = v`: the stars come first, then the fields outside
    // them, then the name at the root.
    while let syn::Expr::Unary(unary) = cursor {
        if !matches!(unary.op, syn::UnOp::Deref(_)) {
            return None;
        }
        derefs += 1;
        cursor = &unary.expr;
    }
    loop {
        match cursor {
            syn::Expr::Path(path) if path.qself.is_none() && path.path.segments.len() == 1 => {
                // Written type arguments are kept, not dropped: `f::<u8> = 4` is a
                // place this layer reads and the write door refuses (rustc's
                // `E0109`). Reading past them is what let the write door accept it.
                let mut type_args: Vec<TySrc> = Vec::new();
                match &path.path.segments[0].arguments {
                    syn::PathArguments::None => {}
                    syn::PathArguments::AngleBracketed(written) => {
                        for arg in &written.args {
                            match arg {
                                syn::GenericArgument::Lifetime(_) => {}
                                _ => type_args.push(generic_arg_src(arg, None)?),
                            }
                        }
                    }
                    _ => return None,
                }
                fields.reverse();
                return Some(PlaceTree {
                    base: path.path.segments[0].ident.to_string(),
                    base_span: lines.span_of(path.span(), file),
                    type_args,
                    derefs,
                    fields,
                    span: lines.span_of(expr.span(), file),
                });
            }
            syn::Expr::Unary(unary) if matches!(unary.op, syn::UnOp::Deref(_)) && fields.is_empty() => {
                derefs += 1;
                cursor = &unary.expr;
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
fn pat_tree(pat: &syn::Pat, lines: &dyn SpanSource, file: FileId) -> PatTree {
    use quote::ToTokens;
    use syn::spanned::Spanned;
    match pat {
        syn::Pat::Wild(_) => PatTree::Wild,
        syn::Pat::Ident(ident) if ident.subpat.is_none() => PatTree::Binding {
            name: ident.ident.to_string(),
            mutable: ident.mutability.is_some(),
            // `ref mut x` is `by_ref` plus syn's `mutability`, which is the
            // reference's, not the binding's.
            by_ref: ident.by_ref.is_some().then(|| ident.mutability.is_some()),
            span: lines.span_of(ident.ident.span(), file),
        },
        syn::Pat::Lit(literal) => {
            let span = lines.span_of(literal.lit.span(), file);
            match &literal.lit {
                // `-1` in a pattern is one literal, and `syn` keeps the sign in
                // the token stream it hands over: read it here rather than
                // taking it for a parse failure.
                syn::Lit::Int(int) => {
                    let (negative, digits) = match int.to_string().strip_prefix('-') {
                        Some(digits) => (true, digits.to_owned()),
                        None => (false, int.to_string()),
                    };
                    match signed_int_value(&digits) {
                        Some((value, suffix)) => {
                            let value = if negative { -value } else { value };
                            PatTree::Literal(ExprTree { span, kind: ExprKind::Int { value: value.into(), suffix } })
                        }
                        None => PatTree::Unsupported {
                            what: format!("the integer literal `{}`", int.to_token_stream()),
                            span,
                        },
                    }
                }
                syn::Lit::Bool(value) => PatTree::Literal(ExprTree { span, kind: ExprKind::Bool(value.value) }),
                // `"text"`: a `&str` literal, compared byte for byte against a
                // `&str` scrutinee. `syn` keeps a raw spelling as the same `Lit::Str`,
                // and `value()` is the text either way.
                syn::Lit::Str(value) => {
                    PatTree::Literal(ExprTree { span, kind: ExprKind::Str(value.value()) })
                }
                syn::Lit::Char(value) => {
                    PatTree::Literal(ExprTree { span, kind: ExprKind::Char(value.value() as u32) })
                }
                // `b'x'` is the `u8` literal it is everywhere else.
                syn::Lit::Byte(value) => PatTree::Literal(ExprTree {
                    span,
                    kind: ExprKind::Int { value: (value.value() as i128).into(), suffix: Some(IntTy::U8) },
                }),
                other => PatTree::Unsupported {
                    what: format!("the pattern `{}`", other.to_token_stream()),
                    span,
                },
            }
        }
        // `lo ..= hi` / `lo .. hi`: the ends are literals here as they are in the
        // zero-`syn` front end, a bound that is not one is named, and an end that
        // is absent is the open form.
        syn::Pat::Range(range) => {
            let span = lines.span_of(range.span(), file);
            let end = |expr: &Option<Box<syn::Expr>>| -> Option<PatTree> {
                let expr = expr.as_deref()?;
                let bound_span = lines.span_of(expr.span(), file);
                Some(match literal_pattern_expr(expr, bound_span) {
                    Some(literal) => PatTree::Literal(literal),
                    None => PatTree::Unsupported {
                        what: "a range pattern whose bound is not a literal".to_owned(),
                        span: bound_span,
                    },
                })
            };
            let inclusive = matches!(range.limits, syn::RangeLimits::Closed(_));
            let lo = end(&range.start).map(Box::new);
            let hi = end(&range.end).map(Box::new);
            PatTree::Range { lo, hi, inclusive, span }
        }
        // `Color::Red` is a path pattern: a unit variant, or a constant this
        // build does not have. It is read as a variant and refused later if it is
        // not one.
        syn::Pat::Path(path) if path.qself.is_none() => PatTree::Variant {
            path: path_segments(&path.path),
            path_span: lines.span_of(path.span(), file),
            args: Vec::new(),
            parens: false,
            rest: None,
        },
        // `E::A(p, ..)` / `P(p, .., q)`: the fields in order and where the `..`
        // stands, which is what the slot arithmetic binds against.
        syn::Pat::TupleStruct(tuple) if tuple.qself.is_none() => {
            let mut args = Vec::with_capacity(tuple.elems.len());
            let mut rest = None;
            for elem in &tuple.elems {
                match elem {
                    syn::Pat::Rest(_) if rest.is_some() => {
                        return PatTree::Unsupported {
                            what: "a tuple pattern with more than one `..`".to_owned(),
                            span: lines.span_of(elem.span(), file),
                        }
                    }
                    syn::Pat::Rest(_) => rest = Some(args.len()),
                    other => args.push(pat_tree(other, lines, file)),
                }
            }
            PatTree::Variant {
                path: path_segments(&tuple.path),
                path_span: lines.span_of(tuple.path.span(), file),
                args,
                parens: true,
                rest,
            }
        }
        // `(a, b)`: a tuple pattern. `()` is the empty tuple, which binds
        // nothing and matches the one value of its type.
        syn::Pat::Tuple(tuple) => PatTree::Tuple {
            elems: tuple.elems.iter().map(|elem| pat_tree(elem, lines, file)).collect(),
            span: lines.span_of(tuple.span(), file),
        },
        // `(A | B)`: a parenthesised pattern, which is the pattern inside it —
        // only a comma makes the parentheses a tuple. rustc's `let` grammar
        // requires these brackets around a top-level or-pattern and rejects
        // `let A | B = …` before it reaches the checker; that rule is a parse
        // error with no code, and this front end has no channel that reports one,
        // so the unparenthesised spelling is read as the pattern it means.
        syn::Pat::Paren(paren) => pat_tree(&paren.pat, lines, file),
        // `A | B`: one pattern with several alternatives, each of which has to
        // bind the same names (the checker's `E0408`).
        syn::Pat::Or(or) => PatTree::Or {
            alternatives: or.cases.iter().map(|case| pat_tree(case, lines, file)).collect(),
            span: lines.span_of(or.span(), file),
        },
        // `&P` / `&mut P`: a reference pattern. The inner pattern is matched
        // against what the reference names, at every depth — `Some(&b)`, a
        // tuple element (`for (i, &b) in …`) and a bare `&x` on a `match` over a
        // reference all reach this arm.
        syn::Pat::Reference(reference) => PatTree::Reference {
            pattern: Box::new(pat_tree(&reference.pat, lines, file)),
            mutable: reference.mutability.is_some(),
            span: lines.span_of(reference.span(), file),
        },
        // `[a, .., b]` / `[a, rest @ ..]`: the elements in order, where the `..`
        // stands, and the name the elided run is bound to when one is written.
        syn::Pat::Slice(slice) => {
            let mut elems = Vec::with_capacity(slice.elems.len());
            let mut rest = None;
            let mut bound = None;
            for elem in &slice.elems {
                match elem {
                    // `..` twice is not a shape rustc parses: the first stands for
                    // "however many are left", and a second leaves nothing to say
                    // where each run starts.
                    syn::Pat::Rest(_) if rest.is_some() => {
                        return PatTree::Unsupported {
                            what: "a slice pattern with more than one `..`".to_owned(),
                            span: lines.span_of(elem.span(), file),
                        }
                    }
                    syn::Pat::Rest(_) => rest = Some(elems.len()),
                    // `rest @ ..`: the same `..`, bound to a name. A subpattern that
                    // is not a rest (`x @ Some(y)`) is still a binding of part of a
                    // pattern, which this build has no value to bind.
                    syn::Pat::Ident(ident)
                        if ident.subpat.as_ref().is_some_and(|(_, sub)| matches!(**sub, syn::Pat::Rest(_)))
                            && rest.is_some() =>
                    {
                        return PatTree::Unsupported {
                            what: "a slice pattern with more than one `..`".to_owned(),
                            span: lines.span_of(elem.span(), file),
                        }
                    }
                    syn::Pat::Ident(ident)
                        if ident.subpat.as_ref().is_some_and(|(_, sub)| matches!(**sub, syn::Pat::Rest(_))) =>
                    {
                        rest = Some(elems.len());
                        bound = Some(SliceRest {
                            name: ident.ident.to_string(),
                            mutable: ident.mutability.is_some(),
                            span: lines.span_of(ident.ident.span(), file),
                        });
                    }
                    other => elems.push(pat_tree(other, lines, file)),
                }
            }
            PatTree::Slice { elems, rest, bound, span: lines.span_of(slice.span(), file) }
        }
        // `P { x, y: only, .. }`: a named-field struct or struct variant.
        //
        // A `#[cfg]` in front of a field decides whether that field is written at
        // all — the rule a struct literal's field initializer and a match arm
        // already get, and the one that makes `proc-macro2`'s two `Literal` arms
        // one field rather than two. An attribute that survives the run is refused
        // by name on the attribute's own span, so the tree holds the same node the
        // zero-`syn` parser builds for it.
        syn::Pat::Struct(structure) => PatTree::Struct {
            path: path_segments(&structure.path),
            path_span: lines.span_of(structure.path.span(), file),
            fields: structure
                .fields
                .iter()
                .filter_map(|field| {
                    let mut gated_out = false;
                    let mut refused: Option<PatTree> = None;
                    for attr in &field.attrs {
                        let run = attr_run([&attr.meta], lines.cfg_set());
                        gated_out |= run.gated_out;
                        if refused.is_none() {
                            if let Some(written) = run.carried.iter().find(|attr| !lint_level_attr(&attr.path)) {
                                refused = Some(PatTree::Unsupported {
                                    what: pattern_attr_refusal(written),
                                    span: lines.span_of(attr.span(), file),
                                });
                            }
                        }
                    }
                    if gated_out {
                        return None;
                    }
                    let member = match &field.member {
                        syn::Member::Named(name) => name.to_string(),
                        syn::Member::Unnamed(index) => index.index.to_string(),
                    };
                    Some((member, refused.unwrap_or_else(|| pat_tree(&field.pat, lines, file))))
                })
                .collect(),
            rest: structure.rest.is_some(),
        },
        // `name @ P`: the name binds the whole value and `P` matches that same
        // value, so the sub-pattern is read by this same function — a
        // parenthesised one included, since `('\n' | '\r')` is a `Pat::Paren`
        // around an or-pattern and names nothing itself. The span is the whole
        // `name @ P`, from the name's own token: a refusal about the binding
        // underlines the binding, and the fast front end's tree carries the same
        // range.
        syn::Pat::Ident(ident) if ident.subpat.is_some() => {
            let (_, sub) = ident.subpat.as_ref().expect("a sub-pattern");
            let name = lines.span_of(ident.ident.span(), file);
            let tail = lines.span_of(sub.span(), file);
            let span = match name.is_dummy() || tail.is_dummy() {
                true => name,
                false => {
                    let hi = tail.lo.saturating_add(tail.width as u32);
                    let width = hi.saturating_sub(name.lo).min(u16::MAX as u32) as u16;
                    Span::new(file, name.lo, width)
                }
            };
            PatTree::At {
                name: ident.ident.to_string(),
                mutable: ident.mutability.is_some(),
                by_ref: ident.by_ref.is_some().then(|| ident.mutability.is_some()),
                pattern: Box::new(pat_tree(sub, lines, file)),
                span,
            }
        }
        other => {
            let what = match other {
                syn::Pat::Struct(_) => "a struct pattern".to_owned(),
                syn::Pat::Or(_) => "a `|` pattern".to_owned(),
                syn::Pat::Range(_) => "a range pattern".to_owned(),
                syn::Pat::Tuple(_) => "a tuple pattern".to_owned(),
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
        syn::BinOp::BitAnd(_) => BinOp::BitAnd,
        syn::BinOp::BitOr(_) => BinOp::BitOr,
        syn::BinOp::BitXor(_) => BinOp::BitXor,
        syn::BinOp::Shl(_) => BinOp::Shl,
        syn::BinOp::Shr(_) => BinOp::Shr,
        _ => return None,
    })
}

#[cfg(feature = "syn-frontend")]
fn op_text(op: &syn::BinOp) -> String {
    quote::ToTokens::to_token_stream(op).to_string()
}

#[cfg(feature = "syn-frontend")]
/// One literal expression of a pattern, or `None` for anything that is not one:
/// a range bound is a literal in the zero-`syn` front end, and this is the same
/// reading of it here.
#[cfg(feature = "syn-frontend")]
fn literal_pattern_expr(expr: &syn::Expr, span: Span) -> Option<ExprTree> {
    match expr {
        syn::Expr::Lit(literal) => literal_pattern_lit(&literal.lit, span),
        syn::Expr::Unary(unary) => match (&unary.op, &*unary.expr) {
            (syn::UnOp::Neg(_), syn::Expr::Lit(literal)) => match literal_pattern_lit(&literal.lit, span)? {
                ExprTree { kind: ExprKind::Int { value, suffix }, .. } => {
                    Some(ExprTree { span, kind: ExprKind::Int { value: (-value.get()).into(), suffix } })
                }
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}

/// A pattern's literal as an expression: an integer (by its suffix), a `char`, or
/// a byte literal, which is a `u8` integer.
#[cfg(feature = "syn-frontend")]
fn literal_pattern_lit(lit: &syn::Lit, span: Span) -> Option<ExprTree> {
    match lit {
        syn::Lit::Int(int) => {
            let (negative, digits) = match int.to_string().strip_prefix('-') {
                Some(digits) => (true, digits.to_owned()),
                None => (false, int.to_string()),
            };
            let (value, suffix) = signed_int_value(&digits)?;
            let value = if negative { -value } else { value };
            Some(ExprTree { span, kind: ExprKind::Int { value: value.into(), suffix } })
        }
        syn::Lit::Char(value) => Some(ExprTree { span, kind: ExprKind::Char(value.value() as u32) }),
        syn::Lit::Byte(value) => {
            Some(ExprTree { span, kind: ExprKind::Int { value: (value.value() as i128).into(), suffix: Some(IntTy::U8) } })
        }
        // A text bound is the checker's `E0029` — a range's ends are scalars — and
        // it reads as a literal pattern here so that the refusal names the range
        // rather than the bound.
        syn::Lit::Str(value) => Some(ExprTree { span, kind: ExprKind::Str(value.value()) }),
        _ => None,
    }
}

/// The value and suffix of an integer literal's digits (no sign), read at the
/// literal's own radix.
#[cfg(feature = "syn-frontend")]
fn signed_int_value(digits: &str) -> Option<(i128, Option<IntTy>)> {
    syn::parse_str::<syn::LitInt>(digits).ok().and_then(|int| int_suffix_and_value(&int))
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
    // A literal is carried as the `i128` bit pattern of its `u128` value, which is
    // how `u128::MAX` (`-1` in that width) and its neighbours are one class with
    // the rest: the type the literal lands in decides whether the bits read signed
    // or unsigned. Anything above 128 bits is refused here, where the source is,
    // rather than wrapped into a value the program never wrote.
    Some((value as i128, suffix))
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
        // `macro_rules! name { … }` is a *definition*: it produces nothing
        // itself, and the expansion phase registers it rather than refusing it.
        syn::Item::Macro(m) if m.mac.path.is_ident("macro_rules") => ItemKind::MacroDef,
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
    fn expand_file(&mut self, items: &mut Vec<ItemTree>, diags: &mut Diags) {
        for item in items.iter() {
            if item.kind == ItemKind::MacroCall || item.kind == ItemKind::MacroDef {
                diags.not_built(item.span, "macro expansion");
            }
        }
    }

    fn expand_body(&mut self, _body: &BodyTree, diags: &mut Diags) -> Option<BodyTree> {
        diags.not_built(Span::DUMMY, "macro expansion");
        None
    }

    fn set_scope(&mut self, _scope: Option<MacroScope>) {}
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
pub struct BuiltinExpansion {
    /// What the crate is built with, so an item a macro writes is judged against
    /// the same `#[cfg]` set as one the source wrote.
    cfg: CfgSet,
    /// Every `macro_rules!` definition this file has written so far. A
    /// definition is in scope for the items and bodies *after* it, which is what
    /// `macro_rules!`'s textual scope means, so the list is walked in source
    /// order and a call looks back only.
    definitions: Vec<macro_rules::Definition>,
    /// The scope each definition was written in, in the same order. A definition is
    /// in scope for its own module and the modules below it, never for a sibling:
    /// `mod tests { macro_rules! m { … } }` does not shadow the file's `m`.
    definition_scopes: Vec<MacroScope>,
    /// Whether each definition was brought into its scope by a `#[macro_use]`
    /// module: such a definition lives in another file by construction (the
    /// module's own file), so the same-file rule in `definition` exempts it —
    /// the attribute is exactly the reach the source asked for.
    definition_imported: Vec<bool>,
    /// While the walk is inside a `#[macro_use] mod`: the module path being
    /// walked and the scope its definitions are imported into (the parent
    /// module, at the `mod` item's own place in the walk).
    macro_use: Option<(Vec<String>, MacroScope)>,
    /// The module path of the items being expanded.
    module: Vec<String>,
    /// The walk position of the `mod` item that opened each module on that path:
    /// `module_entry[i]` is the declaration that entered the module at depth
    /// `i + 1`. Textual scope reaches a module only from a `mod` declared after
    /// the definition — `mod x;` written above a `macro_rules!` puts `x`
    /// outside it — so the definition's place is compared with the entry's, not
    /// with the place of the call inside the module.
    module_entry: Vec<u32>,
    /// The directory of each file the item walk has descended into, by `FileId`.
    /// A relative `include_str!`/`include_bytes!` inside a file resolves beside
    /// *that* file, as rustc reads it; a body/expression expanded later finds its
    /// file here rather than trusting the process's working directory.
    file_dirs: std::collections::HashMap<busty_span::FileId, std::path::PathBuf>,
    /// The path each real file's `FileId` stands for, by id: `line!()`'s answer
    /// is the position of its own invocation in that file, and the text is read
    /// from there rather than held here — a line index for every crate file is
    /// resident bytes the peak would carry for one rare invocation.
    file_paths: std::collections::HashMap<busty_span::FileId, std::path::PathBuf>,
    /// The same path as the stamp hands it out, shared by every item in it. A
    /// stamp's `modules` is behind a count, so the walk keeps one copy per module
    /// rather than one per item; it is refreshed whenever `module` changes, which
    /// the comparison makes impossible to miss.
    module_shared: std::sync::Arc<Vec<String>>,
    /// How many items the walk has reached, which is how "written before the call"
    /// is decided — by the walk's order rather than by a source offset, because
    /// items a macro writes share the invocation's offset.
    position: u32,
    /// The string literals the expansion just produced was written with, for the
    /// parse that follows it.
    expansion_literals: Vec<String>,
    /// The scope of the item whose body is being expanded, set by the driver from
    /// the item's own stamp; `None` means the walk is not in a body (a unit test's
    /// engine sees every definition).
    context: Option<MacroScope>,
    /// How many invocations one crate may expand. The depth bound stops a macro
    /// that expands to itself; a macro that expands to two copies of itself is
    /// one level deep and doubles the work at every level, so the count is the
    /// bound that catches it.
    expanded: usize,
    /// How many tokens this crate's expansions have produced so far. The two
    /// counts above bound *invocations*; a macro that doubles its own arguments
    /// (`grow!($($t)* $($t)*)`) doubles the token stream per level while the
    /// invocation count rises by one, so volume is the quantity that has to be
    /// bounded — a doubling macro exhausted the machine at ~30 expansions before
    /// this bound existed.
    expanded_tokens: usize,
    /// Set once an expansion has been refused by one of the bounds. Every later
    /// call is left unexpanded and silent: a branching macro would otherwise
    /// report the same refusal once per branch — 4,097 diagnostics for one
    /// program — and the first one is the diagnostic.
    halted: bool,
    /// How many files this crate has `include!`d, for the bound that keeps a file
    /// which includes itself from splicing without end.
    included: usize,
    /// The id the next file this walk reads is handed, when the caller owns a
    /// source map to register it in. `None` (a unit test's engine, a body's own
    /// expansion) keeps the old reading: the text is positioned at the invocation,
    /// because nothing can name the file afterwards.
    file_base: Option<u16>,
    /// The files this walk read on its own, in the order their ids were minted:
    /// the name a diagnostic quotes, the text the id stands for, and the header the
    /// text wrote. [`Expand::read_files`] hands them to the caller's source map.
    read_files: Vec<(String, String, Vec<String>)>,
    /// The directory of the crate root — the file `expand_file` is handed — so a
    /// relative `include!` written in the root resolves beside it as it does in
    /// any other file. `None` when the caller never named the file.
    root: Option<std::path::PathBuf>,
    /// Every item name the walk has seen a `use` item bring in, with the path it
    /// wrote and the module chain the import stands in. A macro name can arrive
    /// that way and reach no definition here — the expander resolves a macro from a
    /// `macro_rules!` this file writes and nothing else — so the refusal must say
    /// it arrived through an import rather than blame definition order, which is a
    /// different program (serde_json's `use serde::forward_to_deserialize_any;`).
    imported_items: Vec<ImportedItem>,
    /// The directory of the file the item whose body is being expanded was read
    /// from, when that is not the directory of its span's file: the driver sets it
    /// from [`ItemTree::dir`] for each item it hands over.
    item_dir: Option<std::sync::Arc<std::path::PathBuf>>,
    /// Whether the walk is inside the body of a macro expansion: a block a macro
    /// wrote may end in a macro invocation whose expansion is statements, while a
    /// block written in the source may not.
    expanding: bool,
    /// The `#[macro_export]` definitions the walk has read, by name, as the token
    /// text a dependent's metadata image carries. This is the *whole* crate's set
    /// once `expand_file` has walked it, which is what makes a dependent's image
    /// independent of where in the defining file the definition sits.
    exported_bodies: Vec<(String, String)>,
    /// The macros each `--extern` crate exports, as the engine was handed them:
    /// by crate name, and each one already read as a [`macro_rules::Definition`]
    /// whose `$crate` is that crate. A `use dep::name;` binds one for this crate,
    /// and an expansion of one of `dep`'s macros may invoke another by name.
    foreign: Vec<(String, Vec<macro_rules::Definition>)>,
    /// The macros each `--extern` crate re-exported out of a crate this build
    /// ships, by crate name: the path inside that crate (`__private::format_args`)
    /// and the shipped macro it expands as (`format_args`). These are not
    /// definitions — the arms are the compiler's — so an invocation through the
    /// path is expanded by the shipped macro's own name.
    foreign_macro_reexports: Vec<(String, Vec<(String, String)>)>,
    /// The names a `use` bound to one of those re-exported shipped macros, with
    /// the scope the import stands in: `use dep::__private::fmt;` binds `fmt` to
    /// `format`. A re-export carries no arms, so this cannot live in
    /// `definitions` — the answer is a *name* the compiler expands, not a body.
    macro_reexport_imports: Vec<(String, String, MacroScope)>,
    /// The names a `use` asked a dependency for, where that dependency exports no
    /// macro of that name. A call of one is refused with the import it came from
    /// rather than as a macro this file never defined.
    failed_imports: Vec<(String, String)>,
    /// Every `#[macro_export]` definition the crate writes, registered before the
    /// walk so a call above its definition — in this file, in another one, or in a
    /// module below — reaches it: `#[macro_export]` puts the name in the crate
    /// root's macro namespace, which is not textual scope.
    root_exports: Vec<macro_rules::Definition>,
    /// The macro aliases this crate's `use` declarations wrote: the name each one
    /// binds, the path it names as written, and the scope the import stands in.
    /// The target's arms are looked up when the name is *invoked*, because a
    /// `#[macro_export]` target may be written in a file the walk has not reached
    /// yet.
    macro_aliases: Vec<(String, Vec<String>, bool, MacroScope)>,
    /// Every `macro_rules!` this crate writes, by the module path it is written in
    /// and its name. [`BuiltinExpansion::definitions`] is textual scope, ordered by
    /// `seq`; this is module scope, which is where `use crate::m::mac;` looks — a
    /// name is reachable through the module that writes it whatever order the file
    /// puts the two in.
    module_macros: Vec<(Vec<String>, String, macro_rules::Definition)>,
    /// Set while the walk is inside the output of a macro that came from another
    /// crate: that crate's name. A macro invocation the output writes by bare name
    /// is resolved in the defining crate's macro namespace, which is what rustc's
    /// hygiene gives it, so that crate's exported macros answer it.
    origin: Option<String>,
    /// The `extern crate name as bind;` renames this crate writes: the name each
    /// one binds and the crate it names. A `use bind::mac;` reaches the crate's
    /// `#[macro_export]` macro under the alias — `serde_json` writes
    /// `extern crate serde_core as serde;` and then `use serde::forward_to_deserialize_any;`,
    /// which is a path to a macro nothing in this crate wrote.
    crate_aliases: Vec<(String, String)>,
}

/// One name a `use` item brings into scope: the name it binds, the path as
/// written, and the module chain the import was written in.
#[cfg(feature = "syn-frontend")]
#[derive(Clone)]
struct ImportedItem {
    name: String,
    path: String,
    modules: Vec<String>,
}

/// The most invocations one *crate* may expand. One engine serves the whole item
/// tree, modules included, so the budget is the crate's; a crate of ordinary
/// macros expands each one a handful of times, and this is a bound on a
/// pathological program rather than a budget ordinary code approaches.
#[cfg(feature = "syn-frontend")]
const EXPANSION_LIMIT: usize = 1_048_576;

/// The most tokens one crate's expansions may produce. A macro expansion writes a
/// body's worth of tokens, not a page, and this is two orders of magnitude above
/// what a file of macro-heavy code produces. It is a bound on a program that
/// multiplies itself, not a budget ordinary code approaches.
#[cfg(feature = "syn-frontend")]
const EXPANDED_TOKENS_LIMIT: usize = 8_388_608;

/// The most files one crate may `include!`. A file that includes itself, or two
/// that include each other, would splice without end and each splice is a read and
/// a parse of a file; this is a bound on that shape rather than a budget ordinary
/// code approaches — `serde`'s generated code is a few dozen files.
#[cfg(feature = "syn-frontend")]
const INCLUDE_LIMIT: usize = 256;

/// The macro aliases one `use` declaration's leaves write in this crate: each as
/// the name the leaf binds and the path it names, as written.
///
/// A `macro_rules!` macro lives in the macro namespace of its own module, and a
/// `#[macro_export]` one in the crate root's, so the path is kept whole: a bare
/// name is the macro beside the import, `use crate::a::b;` is the name `b` in
/// module `a`, and `use crate::b;` is the crate root's. Which of those is a macro
/// is a question only the definition can answer, and the arms are looked up when
/// the name is *invoked*. A dependency's macro is
/// [`BuiltinExpansion::imported_leaves`]' business, and a glob binds no single
/// name.
fn local_alias_leaves(leaves: &[UseLeaf], shared: bool, aliases: &mut Vec<(String, Vec<String>, bool)>) {
    for leaf in leaves {
        if leaf.leading_colon {
            continue;
        }
        // A glob binds every name the module it names re-exports; which of those
        // is a macro is a question the definition answers, so the path is kept and
        // asked once per invoked name.
        if leaf.glob {
            if leaf.segments.last().is_some_and(|last| !matches!(last.as_str(), "self" | "super" | "crate")) {
                aliases.push((String::new(), leaf.segments.clone(), shared));
            }
            continue;
        }
        let Some(last) = leaf.segments.last() else { continue };
        if matches!(last.as_str(), "self" | "super" | "crate" | "") {
            continue;
        }
        let bound_as = leaf.alias.clone().unwrap_or_else(|| last.clone());
        aliases.push((bound_as, leaf.segments.clone(), shared));
    }
}

/// The module path a `use` leaf's leading segments name, in absolute form: `crate`
/// starts at the crate root, `self` at the module the import was written in, each
/// `super` one left of it, and any other segment a module below the one reached so
/// far.
fn module_base(path: &[String], from: &[String]) -> Option<Vec<String>> {
    let mut base = match path.first().map(String::as_str) {
        None => return Some(from.to_vec()),
        Some("crate") => Vec::new(),
        Some(_) => from.to_vec(),
    };
    let mut segments = path;
    if matches!(path.first().map(String::as_str), Some("crate" | "self")) {
        segments = &segments[1..];
    }
    for segment in segments {
        match segment.as_str() {
            "super" => {
                base.pop()?;
            }
            name => base.push(name.to_owned()),
        }
    }
    Some(base)
}

#[cfg(feature = "syn-frontend")]
impl BuiltinExpansion {
    /// An engine that judges the `#[cfg]`s an expansion writes against this crate.
    pub fn for_target(specs: &[String]) -> BuiltinExpansion {
        BuiltinExpansion { cfg: CfgSet::for_target(specs), ..BuiltinExpansion::default() }
    }

    /// Expansion against a complete cfg table: `--print cfg`'s list for the crate.
    pub fn from_lines(lines: &[String]) -> BuiltinExpansion {
        BuiltinExpansion { cfg: CfgSet::new(lines), ..BuiltinExpansion::default() }
    }

    /// The shipped macro a path like `dep::__private::format_args!` expands as,
    /// when `dep`'s metadata image records a re-export at that path: anyhow writes
    /// `pub use core::{concat, format_args, stringify};` in `pub mod __private`, and
    /// its own arms reach them by path.
    ///
    /// A re-export is not a definition — the arms belong to the compiler — so what
    /// this answers is the shipped macro's *name*, which [`expand_macro`] already
    /// expands. A path that names nothing here keeps the refusal that names the
    /// path the source wrote.
    fn exported_macro_reexport(&self, path: &[String], at: Span) -> Option<String> {
        let (head, rest) = path.split_first()?;
        let inside = rest.join("::");
        if inside.is_empty() {
            // A bare name: `use dep::__private::fmt;` binds `fmt` to the shipped
            // `format`, and a re-export carries no arms for `definition` to find.
            return self.imported_macro_reexport(head, at);
        }
        let krate = self
            .crate_aliases
            .iter()
            .find(|(bound, _)| bound == head)
            .map(|(_, krate)| krate.as_str())
            .unwrap_or(head);
        let (_, reexports) = self.foreign_macro_reexports.iter().find(|(name, _)| name == krate)?;
        reexports.iter().find(|(at, _)| *at == inside).map(|(_, name)| name.clone())
    }

    /// The shipped macro a bare name an import bound expands as: `use
    /// dep::__private::fmt;` binds `fmt` to `format`. A definition this crate
    /// writes or exports under that name wins, which is the textual-scope rule
    /// every other macro lookup here follows.
    fn imported_macro_reexport(&self, name: &str, at: Span) -> Option<String> {
        if self.definition(name, at).is_some() || self.root_exports.iter().any(|def| def.name == name) {
            return None;
        }
        let caller = self.context.as_ref()?;
        self.macro_reexport_imports
            .iter()
            .rev()
            .find(|(bound, _, scope)| bound == name && self.scope_sees(scope, caller))
            .map(|(_, shipped, _)| shipped.clone())
    }

    /// The definition in scope for a call at `at`: the last `macro_rules!` of that
    /// name written before it in the same file.
    fn definition(&self, name: &str, at: Span) -> Option<&macro_rules::Definition> {
        self.definition_within(name, at, 0)
    }

    /// [`BuiltinExpansion::definition`], following a macro alias a `use` bound:
    /// `depth` bounds that walk so a program whose aliases point at each other
    /// answers "no such macro" instead of recursing for ever.
    fn definition_within(&self, name: &str, at: Span, depth: usize) -> Option<&macro_rules::Definition> {
        let written = self
            .definitions
            .iter()
            .zip(self.definition_scopes.iter())
            .zip(self.definition_imported.iter())
            .rev()
            .find(|((def, scope), imported)| {
                def.name == name
                    && match &self.context {
                        // Textual scope is a rule about modules, not files: a
                        // definition reaches its own module and the `mod`s
                        // declared after it, and a module's items may be written
                        // in another file (`fmt/mod.rs` writing `fmt_impl!` for
                        // `fmt/hex.rs`).
                        Some(caller) => **imported || self.scope_sees(scope, caller),
                        // No caller scope — an engine stood up for a unit test
                        // sees the file's definitions only.
                        None => def.span.file == at.file || **imported,
                    }
            })
            .map(|((def, _), _)| def);
        written
            // `#[macro_export]` is crate-root scope, not textual scope: a call
            // above its definition, or in another file, reaches it.
            .or_else(|| self.root_exports.iter().find(|def| def.name == name))
            // An invocation written by another crate's macro resolves in *that*
            // crate's macro namespace, which is the scope the definition was
            // written in — `serde`'s exported macro invoking a second exported one
            // of its own by bare name.
            .or_else(|| match &self.origin {
                Some(krate) => self.foreign.iter().find(|(name, _)| name == krate)?.1.iter().find(|def| def.name == name),
                None => None,
            })
            // `pub use own_macro as second_name;` — the call is the alias, and the
            // arms are the macro the import named.
            .or_else(|| self.alias_definition(name, at, depth))
    }

    /// Whether a definition written in `scope` reaches a call in `caller`: in the
    /// definition's own module or one below it, and entered from a `mod`
    /// declaration that comes after the definition.
    ///
    /// Textual scope crosses a `mod` boundary — `mod fmt` writing `fmt_impl!` and
    /// then `mod hex;` puts the macro in `hex`'s scope too — which is why the
    /// files are not compared. What decides is where the walk met the two: a
    /// definition after the `mod` that opened the caller's module is not text the
    /// caller follows, and neither is anything the definition's own module wrote
    /// after that.
    fn scope_sees(&self, scope: &MacroScope, caller: &MacroScope) -> bool {
        if !caller.modules.starts_with(&scope.modules) {
            return false;
        }
        for depth in scope.modules.len()..caller.modules.len() {
            match self.module_entry.get(depth) {
                Some(entry) if *entry > scope.seq => {}
                Some(_) => return false,
                // The walk is not standing in that module: a body expanded from
                // the item's stamp rather than from the item walk, which carries
                // no `mod` places. The definition's module still encloses it.
                None => break,
            }
        }
        scope.seq <= caller.seq
    }

    /// The macro a `use` alias in scope at this point names, as its own arms.
    ///
    /// The scope is the module the import was written in, exactly: an import is
    /// not textual scope, so it reaches every call in that module whatever order
    /// the file writes them in, and reaches a module *below* it not at all —
    /// rustc's `cannot find macro` for a call in a child module that the parent
    /// aliased.
    fn alias_definition(&self, name: &str, at: Span, depth: usize) -> Option<&macro_rules::Definition> {
        if depth >= 8 {
            return None;
        }
        let caller = self.context.as_ref().map(|caller| caller.modules.clone());
        let mut globs: Vec<&[String]> = Vec::new();
        for (bound, target, _, scope) in self.macro_aliases.iter().rev() {
            if !match &caller {
                Some(caller) => scope.modules == *caller,
                None => true,
            } {
                continue;
            }
            // `use crate::m::*;` binds every name `m` re-exports, so the import's
            // own path is asked about once, below, and not once per name it could
            // bring in.
            if bound.is_empty() {
                globs.push(target.as_slice());
                continue;
            }
            if bound != name {
                continue;
            }
            return match target.split_last() {
                // `use local as other;`: a bare name is the macro beside the import,
                // which textual scope answers — the definition may be written above
                // the import in the same module or in a module around it.
                Some((last, [])) if last != name => self.definition_within(last, at, depth + 1),
                // `use crate::m::mac;`: the path names a module, and the macro is a
                // name that module *binds* — its own `pub(crate) use mac;`, not a
                // `macro_rules!` it merely writes.
                Some((last, path)) => {
                    let base = module_base(path, &scope.modules)?;
                    self.binding_in_module(&base, last, false, depth + 1)
                }
                None => None,
            };
        }
        for path in globs {
            let empty: Vec<String> = Vec::new();
            let Some(base) = module_base(path, caller.as_deref().unwrap_or(&empty)) else { continue };
            if let Some(def) = self.binding_in_module(&base, name, true, depth + 1) {
                return Some(def);
            }
        }
        None
    }

    /// The macro a `use` path reaching the module at `base` binds under `name`: the
    /// module's own re-export of it, or — at the crate root — an exported macro.
    ///
    /// A `macro_rules!` written in a module is not path-addressable through that
    /// module (rustc's `E0432`), so nothing here answers from
    /// [`BuiltinExpansion::module_macros`] directly: a path needs a binding.
    fn binding_in_module(
        &self,
        base: &[String],
        name: &str,
        shared_only: bool,
        depth: usize,
    ) -> Option<&macro_rules::Definition> {
        if depth >= 8 {
            return None;
        }
        if base.is_empty() {
            if let Some(def) = self.root_exports.iter().find(|def| def.name == name) {
                return Some(def);
            }
        }
        let (_, target, _, _) = self
            .macro_aliases
            .iter()
            .rev()
            .find(|(bound, _, shared, scope)| {
                bound == name && scope.modules.as_slice() == base && (!shared_only || *shared)
            })?;
        let (last, path) = target.split_last()?;
        // A bare name may be the macro written beside the import; a path must name
        // a re-export of that module, exactly as resolution reads it.
        if path.is_empty() {
            return self.macro_in_module(base, last, depth + 1);
        }
        let base = module_base(path, base)?;
        self.binding_in_module(&base, last, false, depth + 1)
    }

    /// The macro named `name` that the module at `base` writes or imports.
    ///
    /// This is the *inner* question, asked once a binding has named the module the
    /// arms live in: `pub(crate) use mac;` names the `macro_rules!` beside it, and a
    /// binding may itself name another module's binding. Module scope, not textual
    /// scope: the definition may be written below the import that names it.
    fn macro_in_module(&self, base: &[String], name: &str, depth: usize) -> Option<&macro_rules::Definition> {
        if depth >= 8 {
            return None;
        }
        if let Some(def) = self
            .module_macros
            .iter()
            .rev()
            .find(|(modules, macro_name, _)| modules.as_slice() == base && macro_name == name)
            .map(|(_, _, def)| def)
        {
            return Some(def);
        }
        // `#[macro_export]` is the crate root's macro namespace whoever writes it,
        // in whatever module.
        if base.is_empty() {
            if let Some(def) = self.root_exports.iter().find(|def| def.name == name) {
                return Some(def);
            }
        }
        // `pub(crate) use mac as other;` written *in* that module: `other` is the
        // module's name for a macro that alias points at.
        let (_, target, _, _) = self
            .macro_aliases
            .iter()
            .rev()
            .find(|(bound, _, _, scope)| bound == name && scope.modules.as_slice() == base)?;
        let (last, path) = target.split_last()?;
        let base = module_base(path, base)?;
        self.macro_in_module(&base, last, depth + 1)
    }

    /// The macro a path like `dep::name!` names: the macro `dep` `#[macro_export]`ed
    /// under `name`, which the metadata image carries as the crate's exported set.
    ///
    /// A path is how a dependent reaches an exported macro without a `use`, and how
    /// a macro of another crate reaches its own sibling — an arm of the image's
    /// macros writes `$crate::name!`, which this build renders `::dep::name!`, and
    /// `anyhow`'s `bail!` is exactly that one level in (`$crate::__anyhow!`). The
    /// crate is looked up through `crate_aliases` first, so `extern crate dep as
    /// other;` and then `other::name!` is the same macro.
    ///
    /// Only the crate's exported root is addressable, so a longer path (`dep::m::n!`)
    /// answers nothing here — rustc's `E0433` for a plain `macro_rules!`, and this
    /// build's refusal for anything else.
    fn exported_macro(&self, krate: &str, name: &str) -> Option<&macro_rules::Definition> {
        if matches!(krate, "crate" | "self" | "super" | "::") {
            return None;
        }
        let krate_name = self
            .crate_aliases
            .iter()
            .find(|(bound, _)| bound == krate)
            .map(|(_, krate)| krate.as_str())
            .unwrap_or(krate);
        let (_, macros) = self.foreign.iter().find(|(name, _)| name == krate_name)?;
        macros.iter().find(|def| def.name == name)
    }

    /// The definition an item-position invocation written as a path names:
    /// `name!` through textual scope, `crate::name!` through the crate root's
    /// exported set, and `dep::name!` through a dependency's.
    ///
    /// An item-level call site carries its path as one string (`syn`'s segments
    /// joined), because a `macro_rules!` definition shares the item kind with an
    /// invocation and only a path keeps the two apart.
    fn call_definition(&self, name: &str, at: Span) -> Option<macro_rules::Definition> {
        let segments: Vec<&str> = name.split("::").filter(|segment| !segment.is_empty()).collect();
        match segments.as_slice() {
            [only] => self.definition(only, at).cloned(),
            ["crate", last] => self.definition_at_root(last, at).cloned(),
            [krate, last] => self.exported_macro(krate, last).cloned(),
            _ => None,
        }
    }

    /// The refusal for an item-position invocation written as a path: which of the
    /// things the path could name is missing, in the path's own words.
    ///
    /// A name absent from a set this build holds — this crate's exported root, or a
    /// crate whose `--extern` image it read — is rustc's `E0433`: the program is
    /// wrong and the import is what to fix. A path this build cannot resolve for its
    /// own reasons stays `BUSTY002`, which is the honest "wait for us".
    fn no_path_definition(&self, name: &str, span: Span, diags: &mut Diags) {
        let segments: Vec<&str> = name.split("::").filter(|segment| !segment.is_empty()).collect();
        let (code, message) = match segments.as_slice() {
            [krate, last] if *krate == "crate" => (
                busty_diag::Code::RESOLVE_FAILED,
                format!(
                    "cannot find macro `{last}!` in this crate's root: a path reaches only a macro `#[macro_export]` put there, and this crate writes none of that name"
                ),
            ),
            [krate, last] if matches!(*krate, "self" | "super") => (
                busty_diag::Code::UNSUPPORTED,
                format!(
                    "cannot find macro `{last}!` by the path `{name}!`: a path reaches a macro at a crate's root, this one names a module of this crate, and the macro it names is not one this module chain writes"
                ),
            ),
            [krate, last] => match self.foreign.iter().find(|(name, _)| name == krate) {
                Some((_, macros)) => {
                    let mut exported: Vec<&str> = macros.iter().map(|def| def.name.as_str()).collect();
                    exported.sort_unstable();
                    let carries = match exported.is_empty() {
                        true => "it exports no macro at all".to_owned(),
                        false => format!("the macros it exports are {}", exported.iter().map(|name| format!("`{name}!`")).collect::<Vec<_>>().join(", ")),
                    };
                    (
                        busty_diag::Code::UNSUPPORTED,
                        format!("crate `{krate}` exports no macro `{last}!` in the metadata image this build read, and {carries}: a re-export `{krate}` made of another crate's macro leaves no record here, so a name missing from it cannot be proved absent"),
                    )
                }
                None => (
                    busty_diag::Code::UNSUPPORTED,
                    format!("the path `{name}!` names no macro this build can expand: `{krate}` is not a crate this build was given with `--extern`, and only a path through one reaches a dependency's macro"),
                ),
            },
            _ => (
                busty_diag::Code::UNSUPPORTED,
                format!("the path `{name}!` names no macro this build can expand: an exported macro is reachable at its crate's root and nowhere below it"),
            ),
        };
        diags.error(code, span, message);
    }

    /// The macro named `name` that `#[macro_export]` put in the crate root, for a
    /// `crate::name!` path: a definition whose scope is the crate root (`modules`
    /// empty) and written before this point. `crate::` is an absolute path, so a
    /// local macro of the same name in a module the caller sits in does not answer
    /// it — rustc reaches only the exported root one.
    fn definition_at_root(&self, name: &str, at: Span) -> Option<&macro_rules::Definition> {
        self.definitions.iter().zip(self.definition_scopes.iter())
            .rev()
            .find(|(def, scope)| {
                def.name == name
                    && scope.modules.is_empty()
                    && scope.seq <= self.position
                    && (def.span.file == at.file || self.definition_imported.iter().any(|_| true))
            })
            .map(|(def, _)| def)
            // An exported macro is at the crate root from the moment the crate is
            // read, whatever the file order says: a `crate::name!` above the
            // definition reaches it in rustc.
            .or_else(|| self.root_exports.iter().find(|def| def.name == name))
    }

    /// Register every `#[macro_export]` definition the crate writes, before the
    /// walk, so a call above its definition reaches it.
    ///
    /// `#[macro_export]` does not extend a definition's textual scope; it puts the
    /// name in the crate root's macro namespace, and rustc resolves a bare
    /// invocation through that namespace wherever it is written. The walk registers
    /// definitions in source order, which is right for a plain `macro_rules!` and
    /// wrong for an exported one, so the exported ones are read here — through
    /// nested modules and inline modules alike, since an export inside `mod inner`
    /// is still at the crate root.
    fn register_root_exports(&mut self, items: &[ItemTree]) {
        for item in items {
            match item.kind {
                ItemKind::MacroDef if item.attrs.has("macro_export") => {
                    let ItemData::Macro(name) = &item.data else { continue };
                    if self.root_exports.iter().any(|def| def.name == *name) {
                        continue;
                    }
                    let Ok(parsed) = syn::parse2::<syn::ItemMacro>(item.tokens.as_deref().cloned().unwrap_or_default()) else { continue };
                    self.root_exports
                        .push(macro_rules::Definition::read(name, item.span, parsed.mac.tokens));
                }
                ItemKind::Mod => {
                    if let ItemData::Mod(tree) = &item.data {
                        if let Some(nested) = &tree.items {
                            self.register_root_exports(nested);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// Record every `macro_rules!` the crate writes in an inline module, by the
    /// module path it is written in, before the walk.
    ///
    /// A `use` reaches a macro through the module that writes it
    /// (`use crate::m::mac;`), and module scope does not depend on which of the two
    /// the file writes first — the walk registers definitions in source order, so a
    /// module written below its importer would otherwise be invisible. A `mod` whose
    /// body is another file is not in this tree; its definitions are recorded as the
    /// walk reads them.
    fn register_module_macros(&mut self, items: &[ItemTree], path: &[String]) {
        for item in items {
            match item.kind {
                ItemKind::MacroDef => {
                    let ItemData::Macro(name) = &item.data else { continue };
                    if self
                        .module_macros
                        .iter()
                        .any(|(modules, macro_name, _)| modules == path && macro_name == name)
                    {
                        continue;
                    }
                    let Ok(parsed) = syn::parse2::<syn::ItemMacro>(item.tokens.as_deref().cloned().unwrap_or_default()) else { continue };
                    self.module_macros.push((
                        path.to_vec(),
                        name.clone(),
                        macro_rules::Definition::read(name, item.span, parsed.mac.tokens),
                    ));
                }
                ItemKind::Mod => {
                    if let ItemData::Mod(tree) = &item.data {
                        if let Some(nested) = &tree.items {
                            let mut below = path.to_vec();
                            below.push(tree.name.clone());
                            self.register_module_macros(nested, &below);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// Record every `extern crate name as bind;` the crate writes, by the name it
    /// binds and the crate it names, before the walk.
    ///
    /// An `extern crate` is crate-root scope for the module it is written in and a
    /// `use` resolves its first segment through it, so the rename has to be known
    /// wherever a `use` is bound — including in a module file the walk reads later
    /// than the rename. Only a rename is recorded: `extern crate serde_core;`
    /// binds the crate's own name, which is what `foreign` is already keyed by.
    fn register_crate_aliases(&mut self, items: &[ItemTree]) {
        for item in items {
            match item.kind {
                ItemKind::ExternCrate => {
                    let ItemData::ExternCrate { krate, bind, .. } = &item.data else { continue };
                    if bind != krate
                        && !self.crate_aliases.iter().any(|(bound, _)| bound == bind)
                    {
                        self.crate_aliases.push((bind.clone(), krate.clone()));
                    }
                }
                ItemKind::Mod => {
                    if let ItemData::Mod(tree) = &item.data {
                        if let Some(nested) = &tree.items {
                            self.register_crate_aliases(nested);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// Bind the macros a module's `use` declarations ask a dependency for.
    ///
    /// A `use dep::name;` is how a dependent reaches a macro another crate
    /// `#[macro_export]`ed, and `use dep::name as other;` is the same binding under
    /// a second name. An import is not textual scope — rustc resolves it for the
    /// whole module — so this runs before the module's walk rather than where the
    /// `use` is written. A glob (`use dep::*;`) brings in every macro `dep`
    /// exports, which is the reading rustc gives it.
    fn bind_imports(&mut self, items: &[ItemTree]) {
        let mut bound = Vec::new();
        let mut reexported = Vec::new();
        let mut aliases = Vec::new();
        for item in items {
            let ItemData::Use(tree) = &item.data else { continue };
            self.imported_leaves(&tree.leaves, &mut bound, &mut reexported);
            // A glob binds every name the module it names re-exports, and only the
            // ones a `use` outside the module can see: a plain `use mac as other;`
            // is that module's own business.
            let shared = matches!(tree.visibility, Vis::Public | Vis::Crate | Vis::Super | Vis::In(_));
            local_alias_leaves(&tree.leaves, shared, &mut aliases);
        }
        self.bind_at_module_scope(bound, reexported);
        self.bind_aliases(aliases);
    }

    /// The macros one `use` declaration's leaves ask a dependency for: each as the
    /// name the leaf binds and the definition its arms belong to.
    fn imported_leaves(
        &mut self,
        leaves: &[UseLeaf],
        bound: &mut Vec<(String, macro_rules::Definition)>,
        reexported: &mut Vec<(String, String)>,
    ) {
        for leaf in leaves {
            let Some(first) = leaf.segments.first() else { continue };
            let krate_name = self
                .crate_aliases
                .iter()
                .find(|(bound, _)| bound == first)
                .map(|(_, krate)| krate.clone())
                .unwrap_or_else(|| first.clone());
            let rest = &leaf.segments[1..];
            let Some(last) = rest.last() else { continue };
            // A path into the dependency's **re-exported** shipped macros: `use
            // dep::__private::fmt;` binds `fmt` to the shipped macro `format`, and
            // there are no arms to bind beside it. This is asked before the exported
            // set, because a crate whose macros are all re-exports of shipped ones
            // has no `#[macro_export]` name at all and is not in `foreign`.
            let inside = rest.join("::");
            let shipped = self
                .foreign_macro_reexports
                .iter()
                .find(|(name, _)| *name == krate_name)
                .and_then(|(_, paths)| paths.iter().find(|(at, _)| *at == inside))
                .map(|(_, name)| name.clone());
            if !leaf.glob {
                if let Some(shipped) = shipped {
                    reexported.push((leaf.alias.clone().unwrap_or_else(|| last.clone()), shipped));
                    continue;
                }
            }
            let Some((krate, macros)) = self.foreign.iter().find(|(krate, _)| *krate == krate_name) else { continue };
            if leaf.glob {
                if rest.is_empty() {
                    bound.extend(macros.iter().map(|def| (def.name.clone(), def.clone())));
                }
                continue;
            }
            match macros.iter().find(|def| def.name == *last) {
                Some(def) => {
                    // The name the import binds, not the name the dependency
                    // exports it under: `use dep::shout as yell;` is invoked as
                    // `yell!`, and the arms are still `shout`'s.
                    let bound_as = leaf.alias.clone().unwrap_or_else(|| last.clone());
                    bound.push((bound_as.clone(), def.clone().renamed(&bound_as)));
                }
                // A name `dep` exports no macro by. The import is not this phase's
                // to refuse — resolution owns the `use` — but a *call* of the name
                // must say which import it came from rather than that this file
                // never defined it.
                None if rest.len() == 1 => {
                    let bound_as = leaf.alias.clone().unwrap_or_else(|| last.clone());
                    let seen = self.failed_imports.iter().any(|(name, _)| name == &bound_as);
                    if !seen {
                        self.failed_imports.push((bound_as, krate.clone()));
                    }
                }
                None => {}
            }
        }
    }

    /// Bind the macro aliases a module's `use` declarations wrote, each under the
    /// scope the walk is in.
    ///
    /// A `use` naming a `macro_rules!` this crate wrote binds the macro under a
    /// second name — `pub use anyhow as format_err;` is how a crate re-exports its
    /// own macro — and the arms are looked up when the name is *invoked* rather
    /// than here: the target may be a `#[macro_export]` definition in a file the
    /// walk has not reached yet, and an import is not textual scope.
    fn bind_aliases(&mut self, aliases: Vec<(String, Vec<String>, bool)>) {
        if aliases.is_empty() {
            return;
        }
        let modules = self.module_path();
        let seq = self.position;
        for (bound_as, target, shared) in aliases {
            self.macro_aliases.push((
                bound_as,
                target,
                shared,
                MacroScope { modules: std::sync::Arc::clone(&modules), seq },
            ));
        }
    }

    /// Bind imported macros for the module the walk is in. Each module binds its
    /// own copies: two modules that both `use dep::shout;` each get their own
    /// binding, because a binding is visible in the module that wrote it and the
    /// later `use` in a *sibling* must not shadow the earlier one.
    fn bind_at_module_scope(&mut self, bound: Vec<(String, macro_rules::Definition)>, reexported: Vec<(String, String)>) {
        if bound.is_empty() && reexported.is_empty() {
            return;
        }
        let modules = self.module_path();
        let seq = self.position;
        let scope = MacroScope { modules, seq };
        for (_, def) in bound {
            self.definitions.push(def);
            self.definition_scopes.push(scope.clone());
            self.definition_imported.push(true);
        }
        for (bound_as, shipped) in reexported {
            self.macro_reexport_imports.push((bound_as, shipped, scope.clone()));
        }
    }

    /// Bind the macros a block's own `use` statements bring in, for the length of
    /// that block, and answer how many this pushed so the walk can take them back.
    ///
    /// A `use` written inside a body is scoped to the block: rustc hoists it to the
    /// whole block and nothing outside sees it. The binding is pushed under the
    /// scope the block is walked in and popped when the block ends, so a later item
    /// of the same module cannot reach it.
    fn bind_block_imports(&mut self, body: &BodyTree) -> (usize, usize) {
        if self.foreign.is_empty() && self.foreign_macro_reexports.is_empty() {
            return (0, 0);
        }
        let mut bound = Vec::new();
        let mut reexported = Vec::new();
        for stmt in &body.stmts {
            if let StmtForm::Use(leaves) = &stmt.form {
                self.imported_leaves(leaves, &mut bound, &mut reexported);
            }
        }
        let Some(scope) = self.context.clone() else { return (0, 0) };
        let count = bound.len();
        let reexport_mark = self.macro_reexport_imports.len();
        for (bound_as, shipped) in reexported {
            self.macro_reexport_imports.push((bound_as, shipped, scope.clone()));
        }
        for (_, def) in bound {
            self.definitions.push(def);
            self.definition_scopes.push(scope.clone());
            self.definition_imported.push(true);
        }
        (count, reexport_mark)
    }

    /// Take back the bindings one block pushed.
    fn unbind_block_imports(&mut self, (count, reexport_mark): (usize, usize)) {
        self.macro_reexport_imports.truncate(reexport_mark);
        if count == 0 {
            return;
        }
        let keep = self.definitions.len() - count;
        self.definitions.truncate(keep);
        self.definition_scopes.truncate(keep);
        self.definition_imported.truncate(keep);
    }

    /// The place the next item the walk reaches holds.
    fn next_position(&mut self) -> u32 {
        self.position += 1;
        self.position
    }

    /// The scope an item written at this point in the walk is in.
    fn written_scope(&mut self) -> MacroScope {
        let seq = self.next_position();
        let modules = self.module_path();
        MacroScope { modules, seq }
    }

    /// The path of the module the walk is in, as the stamp shares it: rebuilt only
    /// when the walk has moved, so a crate's items share one list per module.
    fn module_path(&mut self) -> std::sync::Arc<Vec<String>> {
        if *self.module_shared != self.module {
            self.module_shared = std::sync::Arc::new(self.module.clone());
        }
        std::sync::Arc::clone(&self.module_shared)
    }

    /// Register one `macro_rules!` item. Its arms are read back out of the item's
    /// own tokens, because a matcher and a transcriber are token trees and nothing
    /// else in this front end is.
    fn define(&mut self, item: &ItemTree, diags: &mut Diags) {
        let ItemData::Macro(name) = &item.data else {
            diags.error(
                busty_diag::Code::UNSUPPORTED,
                item.span,
                "a `macro_rules!` definition this front end could not name",
            );
            return;
        };
        match syn::parse2::<syn::ItemMacro>(item.tokens.as_deref().cloned().unwrap_or_default()) {
            Ok(parsed) => {
                // `#[macro_export]` puts the macro in the crate root's macro
                // namespace. Two exported macros of one name claim the same root
                // slot, which rustc refuses (`E0428`) rather than letting the later
                // definition win silently. A non-exported macro of the same name in
                // another module is module-scoped and does not collide.
                let exported = item.attrs.has("macro_export");
                if exported
                    && self
                        .definitions
                        .iter()
                        .zip(self.definition_scopes.iter())
                        .any(|(def, scope)| def.name == *name && scope.modules.is_empty())
                {
                    diags.error(
                        busty_diag::Code::DUPLICATE_DEFINITION,
                        item.span,
                        format!("the name `{name}` is defined multiple times"),
                    );
                    return;
                }
                // A definition a macro wrote is written *in that macro's crate*: a
                // `$crate` inside its arms means the crate that wrote them, which is
                // the outer definition's crate and not this one.
                self.definitions.push(match &self.origin {
                    Some(krate) => macro_rules::Definition::imported(name, item.span, parsed.mac.tokens.clone(), krate),
                    None => macro_rules::Definition::read(name, item.span, parsed.mac.tokens.clone()),
                });
                // The same definition, by the module it is written in, for a `use`
                // that reaches it through that module rather than textually. A
                // `mod` whose body is another file is walked here and nowhere
                // earlier, so this is where its macros become nameable that way.
                if let Some(def) = self.definitions.last() {
                    // The pre-walk pass already recorded an inline module's macros;
                    // this is the definition the walk read, so it replaces that
                    // entry rather than adding a second copy of the same name.
                    let path = self.module.clone();
                    self.module_macros.retain(|(modules, macro_name, _)| !(modules == &path && macro_name == name));
                    self.module_macros.push((path, name.clone(), def.clone()));
                }
                // The arms as written, for a dependent's metadata image: the same
                // tokens the reader here will be handed back, so a macro re-read
                // from an image matches and transcribes exactly as this one does.
                if exported {
                    let body = parsed.mac.tokens.to_string();
                    match self.exported_bodies.iter_mut().find(|(recorded, _)| recorded == name) {
                        Some(slot) => slot.1 = body,
                        None => self.exported_bodies.push((name.clone(), body)),
                    }
                }

                // A definition written directly in a `#[macro_use]` module is
                // imported into the parent module at the `mod` item's place —
                // that is what the attribute means — so it is recorded under
                // the parent scope, from another file.
                let imported = self
                    .macro_use
                    .as_ref()
                    .is_some_and(|(path, _)| self.module == *path);
                let scope = if exported {
                    MacroScope { modules: std::sync::Arc::new(Vec::new()), seq: self.position }
                } else {
                    match (&self.macro_use, imported) {
                        (Some((_, scope)), true) => scope.clone(),
                        _ => match self.context.clone() {
                            Some(context) => context,
                            None => MacroScope { modules: self.module_path(), seq: self.position },
                        },
                    }
                };
                self.definition_scopes.push(scope);
                self.definition_imported.push(imported);
            }
            Err(err) => diags.error(
                busty_diag::Code::UNSUPPORTED,
                item.span,
                format!("the `macro_rules!` definition `{name}` could not be read back from its tokens: {err}"),
            ),
        }
    }

    /// Expand one item-level invocation into the items it produced — expanding
    /// those in turn, because a macro may write a macro call. `dir` is the
    /// directory of the file the invocation was written in, for the same reason
    /// `expand_items` takes one.
    fn expand_item(
        &mut self,
        item: &ItemTree,
        diags: &mut Diags,
        depth: usize,
        dir: Option<&std::path::Path>,
        mod_dir: Option<&std::path::Path>,
    ) -> Vec<ItemTree> {
        let mut made = Vec::new();
        let ItemData::Macro(name) = &item.data else {
            diags.error(
                busty_diag::Code::UNSUPPORTED,
                item.span,
                "an item-level macro invocation this front end could not name",
            );
            return made;
        };
        let Some(definition) = self.call_definition(name, item.span) else {
            // A path's refusal names the crate it went through: `dep::name!` is a
            // question about that crate's exported set, not about this file's
            // textual scope.
            match name.contains("::") {
                true => self.no_path_definition(name, item.span, diags),
                false => self.no_definition(name, item.span, diags, "item"),
            }
            return made;
        };
        let tokens = match syn::parse2::<syn::ItemMacro>(item.tokens.as_deref().cloned().unwrap_or_default()) {
            Ok(parsed) => parsed.mac.tokens,
            Err(err) => {
                diags.error(
                    busty_diag::Code::UNSUPPORTED,
                    item.span,
                    format!("the invocation `{name}!` could not be read back from its tokens: {err}"),
                );
                return made;
            }
        };
        let Some(expanded) = self.expand_tokens(name, &definition, tokens, item.span, depth, diags) else {
            return made;
        };
        // What this expansion writes is written *in the defining crate*: a macro call
        // among it resolves there, not here.
        let caller_origin = std::mem::replace(&mut self.origin, definition.origin().map(str::to_owned));
        // An expansion is items at an item-level call site, so it is parsed as a
        // file: an arm that writes a function writes a function.
        // Parsed under the expansion count, for the same reason a body is: an
        // inline format argument in a function a macro wrote is written in the
        // macro's context, not the caller's.
        let literals = std::mem::take(&mut self.expansion_literals);
        let items = match as_expansion(literals, || parse_items(&expanded.to_string(), item.span, &self.cfg)) {
            Ok(items) => items,
            Err(err) => {
                diags.error(
                    busty_diag::Code::MACRO_FAILED,
                    item.span,
                    format!(
                        "the macro `{name}!` expanded to tokens that are not items, because {err}: `{}`",
                        one_line(&expanded.to_string())
                    ),
                );
                return made;
            }
        };
        let origin = format!("`{name}!`, written in this file");
        // A spliced `include!` inside what the macro wrote pushes its items back
        // here, so they are walked like the rest of the expansion's output — each
        // with the directory of the file it was read from.
        let mut queue: std::collections::VecDeque<(
            ItemTree,
            Option<std::path::PathBuf>,
            Option<std::path::PathBuf>,
        )> = items
            .into_iter()
            .map(|item| {
                (
                    item,
                    dir.map(std::path::Path::to_path_buf),
                    mod_dir.map(std::path::Path::to_path_buf),
                )
            })
            .collect();
        while let Some((mut item, item_dir, item_mod_dir)) = queue.pop_front() {
            item.origin = Some(Box::new(origin.clone()));
            // What a macro writes holds a place of its own in the walk, which is what
            // orders it against the file's definitions and the expansion's own.
            let seq = self.next_position();
            item.scope = Some(MacroScope { modules: self.module_path(), seq });
            self.context = item.scope.clone();
            match item.kind {
                ItemKind::MacroDef => self.define(&item, diags),
                ItemKind::MacroCall => match self.include_tokens(&item) {
                    Some(tokens) => {
                        if let Some((spliced, file)) = self.splice_include(&item, tokens, diags, item_dir.as_deref()) {
                            // A textual splice: the included file's items are this
                            // module's, so both the `include!` and the `mod` search
                            // inside them use the included file's own directory.
                            let beside = file.parent().map(std::path::Path::to_path_buf);
                            for entry in spliced.into_iter().rev() {
                                queue.push_front((entry, beside.clone(), beside.clone()));
                            }
                        }
                    }
                    None => made.extend(self.expand_item(&item, diags, depth + 1, item_dir.as_deref(), item_mod_dir.as_deref())),
                },
                ItemKind::Mod => {
                    // A `mod name;` names a *file*: normally the parse phase loads
                    // it, but a macro wrote this declaration after that phase ran, so
                    // it is read here — beside the invocation (`dir/name.rs` or
                    // `dir/name/mod.rs`), which is `serde`'s `crate_root!` emitting
                    // `mod de;`.
                    //
                    // Its *items* are not expanded here: this arm runs inside
                    // `expand_item` and the module is spliced back into the list the
                    // caller walks, so `expand_items` reaches it once and expands it
                    // there — with the module path, the module-entry mark and
                    // `#[macro_use]` the walk carries. Expanding them here as well
                    // walked every one of them twice and registered every macro the
                    // module writes twice, which rustc refuses as `E0428` for an
                    // exported one (`serde_core`'s `private::doc`, reached through
                    // `crate_root!()`).
                    if matches!(&item.data, ItemData::Mod(module) if module.items.is_none()) {
                        let (module_name, has_path) = match &item.data {
                            ItemData::Mod(module) => (module.name.clone(), module.attrs.has("path")),
                            _ => unreachable!("only a module reaches here"),
                        };
                        if let Some((loaded, path)) = self.load_file_module(&module_name, has_path, item_mod_dir.as_deref(), item.span, diags) {
                            if let ItemData::Mod(module) = &mut item.data {
                                module.file = Some(path.display().to_string());
                                module.items = Some(loaded);
                            }
                        }
                    }
                    made.push(item);
                }
                ItemKind::Impl => {
                    // A macro may write the `impl` itself, and the block it wrote
                    // may invoke one at item position: expanded here, under this
                    // expansion's place in the walk.
                    self.expand_impl_macros(&mut item, diags, depth + 1);
                    made.push(item);
                }
                _ => made.push(item),
            }
        }
        self.origin = caller_origin;
        made
    }

    /// Expand the macro invocations written at item position inside an `impl`
    /// block, splicing what each writes into the block's own item lists where
    /// the invocation stood.
    ///
    /// This is the whole of what an item macro inside an `impl` means: the
    /// items are the block's items, indistinguishable from written ones, so a
    /// method an expansion writes shares the block's namespace with a written
    /// method and its duplicate is the same `E0592` rustc reports. Nothing
    /// downstream has a second list to consult.
    fn expand_impl_macros(&mut self, item: &mut ItemTree, diags: &mut Diags, depth: usize) {
        let ItemData::Impl(tree) = &mut item.data else { return };
        if tree.macro_items.is_empty() {
            return;
        }
        let entry_origin = self.origin.clone();
        let mut queue: std::collections::VecDeque<(ImplMacroTree, Option<String>)> =
            tree.macro_items.drain(..).map(|invocation| (invocation, entry_origin.clone())).collect();
        while let Some((invocation, origin)) = queue.pop_front() {
            // The origin the invocation expands under is settled before its
            // definition is looked up, because the lookup itself resolves in that
            // crate's macro namespace: an imported macro's arm naming a second
            // exported macro of its own by bare name is written in the defining
            // crate, and so is the call this turn is expanding.
            let caller_origin = std::mem::replace(&mut self.origin, origin);
            let Some(definition) = self.call_definition(&invocation.name, invocation.span) else {
                // The invocation's place in the walk decides which definitions it
                // can see, so a macro defined below the block is not in scope —
                // rustc's "cannot find macro" is the same rule. A path names a
                // crate's exported set instead, which no place in the walk governs.
                match invocation.name.contains("::") {
                    true => self.no_path_definition(&invocation.name, invocation.span, diags),
                    false => self.no_definition(&invocation.name, invocation.span, diags, "item"),
                }
                continue;
            };
            let Some(expanded) = self.expand_tokens(&invocation.name, &definition, invocation.tokens, invocation.span, depth, diags)
            else {
                continue;
            };
            // Parsed under the expansion count for the same reason an item-level
            // expansion is: an inline format argument in a body the macro wrote is
            // written in the macro's context, not the caller's.
            let literals = std::mem::take(&mut self.expansion_literals);
            let read = match as_expansion(literals, || parse_impl_items(&expanded.to_string(), invocation.span, &self.cfg)) {
                Ok(read) => read,
                Err(err) => {
                    diags.error(
                        busty_diag::Code::MACRO_FAILED,
                        invocation.span,
                        format!(
                            "the macro `{}!` expanded to tokens that are not items of an `impl` block, because {err}: `{}`",
                            invocation.name,
                            one_line(&expanded.to_string())
                        ),
                    );
                    continue;
                }
            };
            tree.methods.extend(read.methods);
            tree.consts.extend(read.consts);
            tree.assoc_types.extend(read.assoc_types);
            tree.other_items += read.other_items;
            // An arm that writes another invocation at item position expands in
            // turn, in the order the expansion wrote it — under the defining
            // crate, which is where that invocation was written.
            for nested in read.macro_items {
                queue.push_back((nested, definition.origin().map(str::to_owned)));
            }
            self.origin = caller_origin;
        }
        self.origin = entry_origin;
    }

    /// The tokens of an item-level `include!` this build splices, or `None` when
    /// the item is not one.
    ///
    /// `include!` is a builtin macro rather than a `macro_rules!`, so it is
    /// answered before the definition lookup — but only when no definition of that
    /// name is in scope, because a crate's own `macro_rules! include` shadows it
    /// exactly as it shadows any other builtin.
    fn include_tokens(&self, item: &ItemTree) -> Option<TokenStream> {
        let ItemData::Macro(name) = &item.data else { return None };
        if name != "include" || self.definition("include", item.span).is_some() {
            return None;
        }
        syn::parse2::<syn::ItemMacro>(item.tokens.as_deref().cloned().unwrap_or_default()).ok().map(|parsed| parsed.mac.tokens)
    }

    /// Splice one `include!`'s file in the place the invocation was written.
    ///
    /// rustc's `include!` is a textual splice: the named file is read and parsed as
    /// items where the invocation stands, so an item it writes is this module's item
    /// and a `macro_rules!` it defines is in scope for the rest of the including
    /// file. Splicing into the walk (rather than answering with a finished list)
    /// keeps both readings: the engine registers what the file defines before it
    /// reads the items after the invocation, and an `include!` inside an included
    /// file is spliced in turn.
    ///
    /// This is how a build script's `OUT_DIR` code reaches a crate —
    /// `include!(concat!(env!("OUT_DIR"), "/generated.rs"))` — which is the shape
    /// `serde`, `serde_core` and `serde_json` are built from.
    ///
    /// Answers the items and the file they were read from: the walk descends into
    /// them in that file's directory, because a relative `include!` inside the
    /// included file names a file beside it and not beside the file that included
    /// it. `None` is a refusal, already reported, and splices nothing.
    fn splice_include(
        &mut self,
        item: &ItemTree,
        tokens: TokenStream,
        diags: &mut Diags,
        dir: Option<&std::path::Path>,
    ) -> Option<(Vec<ItemTree>, std::path::PathBuf)> {
        // The argument is a compile-time string the same way `env!`'s is: a
        // literal, or a `concat!` of literals and `env!`s. What this build cannot
        // fold is refused by name rather than resolved at run time, because rustc
        // reads the file at build time and there is nothing left to read later.
        let path = match fold_value(&tokens) {
            LiteralMacro::Value(path) => path,
            LiteralMacro::Missing(variable) => {
                diags.error(
                    busty_diag::Code::UNSUPPORTED,
                    item.span,
                    format!("`include!` names the environment variable `{variable}`, and this build does not have it"),
                );
                return None;
            }
            LiteralMacro::NotLiteral => {
                diags.error(
                    busty_diag::Code::UNSUPPORTED,
                    item.span,
                    format!(
                        "`include!({})`: this build splices a path that is a string literal or a `concat!` of literals and `env!`s, because the file is read at compile time",
                        one_line(&tokens.to_string())
                    ),
                );
                return None;
            }
        };
        if self.included >= INCLUDE_LIMIT {
            diags.error(
                busty_diag::Code::UNSUPPORTED,
                item.span,
                format!(
                    "this crate reached {INCLUDE_LIMIT} `include!`s and `include!(\"{path}\")` asked for one more: refusing rather than splicing without a bound, which is what a file that includes itself would do"
                ),
            );
            return None;
        }
        self.included += 1;
        let resolved = match resolve_include(&path, dir) {
            Ok(resolved) => resolved,
            Err(reason) => {
                diags.error(busty_diag::Code::UNSUPPORTED, item.span, reason);
                return None;
            }
        };
        let text = match std::fs::read_to_string(&resolved) {
            Ok(text) => text,
            Err(error) => {
                diags.error(
                    busty_diag::Code::UNSUPPORTED,
                    item.span,
                    format!("`include!(\"{path}\")` could not read {}: {error}", resolved.display()),
                );
                return None;
            }
        };
        // Parsed as a `syn::File`, which is what rustc parses an included file as,
        // and under this crate's `cfg` set: an `#[cfg]` the file writes is decided
        // here exactly as one the source wrote.
        let items = match parse_items(&text, item.span, &self.cfg) {
            Ok(items) => items,
            Err(err) => {
                diags.error(
                    busty_diag::Code::UNSUPPORTED,
                    item.span,
                    format!("`include!(\"{path}\")` names {} which is not a list of items, because {err}", resolved.display()),
                );
                return None;
            }
        };
        let origin = format!("`include!(\"{path}\")`");
        let dir = std::sync::Arc::new(included_dir(&resolved).to_path_buf());
        let mut made = Vec::new();
        for mut entry in items {
            entry.origin = Some(Box::new(origin.clone()));
            // The spliced text keeps the invocation's span, so this is the only
            // record that its own relative paths name files beside the fragment.
            entry.dir = Some(std::sync::Arc::clone(&dir));
            made.push(entry);
        }
        Some((made, resolved))
    }

    /// A call whose name no definition before it declares. The message tells the
    /// two cases apart — a macro written later in the file is a different
    /// mistake from a macro that does not exist here at all.
    /// The module chain an import or a call stands in: the scope of the item being
    /// expanded when there is one, the walk's own module otherwise.
    fn import_modules(&self) -> Vec<String> {
        match &self.context {
            Some(scope) => scope.modules.as_ref().clone(),
            None => self.module.clone(),
        }
    }

    /// Remember the names one `use` item brings into scope, so a call whose name
    /// arrives that way is refused as an import.
    fn record_imports(&mut self, tree: &UseTree) {
        let modules = self.import_modules();
        let mut made: Vec<ImportedItem> = Vec::new();
        for leaf in &tree.leaves {
            // A glob or a single-segment leaf binds no one name: `use serde::*;`
            // and `use serde;` are the two spellings this record cannot answer.
            if leaf.glob || leaf.segments.len() < 2 {
                continue;
            }
            let Some(last) = leaf.segments.last().cloned() else { continue };
            made.push(ImportedItem { name: leaf.alias.clone().unwrap_or(last), path: leaf.describe(), modules: modules.clone() });
        }
        self.imported_items.extend(made);
    }

    /// The `use` item that binds `name` in a module the caller is in, deepest
    /// first. `None` when the name arrived any other way, which leaves the
    /// definition-order explanation as the one the program earns.
    fn imported_name(&self, name: &str) -> Option<&ImportedItem> {
        let caller = self.import_modules();
        self.imported_items
            .iter()
            .filter(|import| import.name == name && caller.starts_with(&import.modules))
            .max_by_key(|import| import.modules.len())
    }

    fn no_definition(&self, name: &str, span: Span, diags: &mut Diags, at: &str) {
        // A name a `use` asked a dependency for, where that dependency exports no
        // macro of that name. "Not in scope" would blame this file for a name it
        // imported; the import is the thing that does not resolve, and it says
        // which one.
        if let Some((_, krate)) = self.failed_imports.iter().find(|(failed, _)| failed == name) {
            diags.error(
                busty_diag::Code::UNSUPPORTED,
                span,
                format!(
                    "`{name}!` is imported from crate `{krate}`, and `{krate}` exports no macro by that name:                      a `#[macro_export]` macro is reachable by `use`, and this `use` names something else"
                ),
            );
            return;
        }
        let elsewhere = self
            .definitions
            .iter()
            .zip(self.definition_imported.iter())
            .any(|(def, imported)| !*imported && def.name == name && def.span.file != span.file);
        // A definition of that name the caller cannot see, and whether it is one of
        // its own module's — written after the call, or written into the same module
        // by an expansion that has finished. Those are different mistakes from a
        // definition in a module the call is not in.
        let hidden: Vec<&MacroScope> = self
            .definitions
            .iter()
            .zip(self.definition_scopes.iter())
            .zip(self.definition_imported.iter())
            .filter(|((def, scope), imported)| {
                !**imported
                    && def.name == name
                    && def.span.file == span.file
                    && !matches!(&self.context, Some(caller) if scope.visible_in(caller))
            })
            .map(|((_, scope), _)| scope)
            .collect();
        // A definition the caller's own module chain wrote, only later: `mod a`'s
        // body calling a macro the file writes below it.
        let same_module = hidden.iter().any(|scope| match &self.context {
            Some(caller) => caller.modules.starts_with(&scope.modules),
            None => false,
        });
        let message = match (elsewhere, hidden.is_empty(), same_module) {
            (false, false, true) => format!(
                "`{name}!` is used before its `macro_rules!` definition: a macro_rules macro is in scope only for the code after the definition that writes it"
            ),
            (false, false, false) => format!(
                "`{name}!` is defined in another module of this file, and a macro_rules macro is in scope only inside the module that writes it"
            ),
            // The definition exists, in another file, and no `mod` between its
            // module and the call's is declared after it: textual scope ends
            // where the module's text does, and this call is outside it. An
            // `#[macro_export]` definition is not this case — it is crate-root
            // scope and is found wherever it is written.
            (true, _, _) => format!(
                "`{name}!` is defined in another file of this crate, in a module whose text does not reach this call: a `macro_rules!` is in scope from its definition to the end of the module that writes it and of every `mod` that file declares after it"
            ),
            // No definition the walk has reached is in scope: either none is
            // written where the call can see it, or one is written below it —
            // and a `macro_rules!` is in scope only after the definition that
            // writes it, which is the rule the missing arm broke in the first
            // place.
            // No definition the walk has reached is in scope: either none is
            // written where the call can see it, or one is written below it — and a
            // `macro_rules!` is in scope only after the definition that writes it.
            // A name that arrived through a `use` is neither: the file is not
            // missing a definition written before the call, it is reaching for one
            // this build does not read, and saying "out of scope" sends the crate
            // looking for a definition that was never going to be there
            // (serde_json's `use serde::forward_to_deserialize_any;`).
            (false, true, _) => match self.imported_name(name) {
                Some(import) => format!(
                    "the {at}-level macro `{name}!` arrives through `use {};`, and this build expands a `macro_rules!` only in the file that writes it: a name a `use` brings in is not resolved to a macro",
                    import.path
                ),
                None => format!(
                    "the {at}-level macro `{name}!` is not in scope where it is used: no `macro_rules!` of that name is written before it in its module or in a module this call's `mod` declarations follow"
                ),
            },
        };
        diags.error(busty_diag::Code::UNSUPPORTED, span, message);
    }

    /// Run one invocation through its definition, with the two bounds every
    /// expansion needs: a chain this long has expanded to itself, and a file that
    /// has expanded this many times is doing more work than any program means to.
    fn expand_tokens(
        &mut self,
        name: &str,
        definition: &macro_rules::Definition,
        tokens: TokenStream,
        at: Span,
        depth: usize,
        diags: &mut Diags,
    ) -> Option<TokenStream> {
        if self.halted {
            return None;
        }
        if depth >= macro_rules::RECURSION_LIMIT {
            self.halted = true;
            diags.error(
                busty_diag::Code::MACRO_FAILED,
                at,
                format!(
                    "the macro `{name}!` reached this build's expansion depth of {}: refusing rather than expanding without a bound",
                    macro_rules::RECURSION_LIMIT
                ),
            );
            return None;
        }
        if self.expanded >= EXPANSION_LIMIT {
            self.halted = true;
            diags.error(
                busty_diag::Code::MACRO_FAILED,
                at,
                format!(
                    "this crate reached {EXPANSION_LIMIT} macro expansions and the macro `{name}!` asked for one more: refusing rather than expanding without a bound"
                ),
            );
            return None;
        }
        self.expanded += 1;
        let mut literals = Vec::new();
        let expanded = match definition.expand(tokens, self.expanded as u64, &mut literals) {
            Ok(expanded) => expanded,
            Err(failure) => {
                report_expansion(diags, name, at, failure);
                return None;
            }
        };
        self.expanded_tokens += token_volume(&expanded);
        if self.expanded_tokens > EXPANDED_TOKENS_LIMIT {
            self.halted = true;
            diags.error(
                busty_diag::Code::MACRO_FAILED,
                at,
                format!(
                    "this crate's macro expansions produced more than {EXPANDED_TOKENS_LIMIT} tokens and the macro `{name}!` produced another: refusing rather than expanding without a bound"
                ),
            );
            return None;
        }
        self.expansion_literals = literals;
        Some(expanded)
    }

    /// Expand one expression. A macro call whose definition is in scope is
    /// expanded and the tokens are parsed again as an expression — rustc's shape,
    /// where expansion is over token trees and the result is parsed as whatever
    /// the call site stood for.
    fn expr(&mut self, expr: &ExprTree, diags: &mut Diags, failed: &mut bool, depth: usize) -> ExprTree {
        let keep = |kind: ExprKind| ExprTree { span: expr.span, kind };
        match &expr.kind {
            ExprKind::Macro(payload) => {
                let MacroExpr { path, leading_colon, format, first, args, tokens, arguments_error, from_expansion, .. } = &**payload;
                // The body parser writes a leading `::` as a segment of its own so a
                // reader that only takes the segments cannot lose the difference
                // between `m!` and `::m!`. It is the path's absoluteness rather than a
                // name, and reading it as one made the refusal print `::::::dep::m!`
                // — and made every path test below see a first segment that names no
                // crate.
                let (path, leading_colon) = match path.first().map(String::as_str) {
                    Some("::") => (&path[1..], true),
                    _ => (path.as_slice(), *leading_colon),
                };
                // And a macro the dependency **re-exported out of a crate this build
                // ships** is that shipped macro: anyhow writes `pub use
                // core::{concat, format_args, stringify};` in `__private`, so its
                // `anyhow!` expands to `::anyhow::__private::format_args!`. The arms
                // of a shipped macro are the compiler's, so the invocation becomes
                // the macro's own name and is expanded by it. See
                // [`BuiltinExpansion::exported_macro_reexport`].
                let rebinding = self.exported_macro_reexport(path, expr.span).map(|name| vec![name]);
                // The rewrite answers with the shipped macro's own name, which is a
                // bare name however absolute the path that reached it was.
                let leading_colon = leading_colon && rebinding.is_none();
                let path: &[String] = rebinding.as_deref().unwrap_or(path);
                // `syn::__private::quote::quote!` reaches the `quote` crate's exported
                // macro through a module re-export; this build's crate images carry
                // exported macros and no crate-module re-export table, so read the
                // one standard path the derives use through its own crate.
                if path.len() >= 2 && path[path.len() - 2] == "quote" && path[path.len() - 1] == "quote" {
                    if let Some(definition) = self.exported_macro("quote", "quote").cloned() {
                        return match self.expand_expression("quote", &definition, tokens.clone(), expr.span, diags, depth) {
                            Some(expanded) => expanded,
                            None => {
                                *failed = true;
                                keep(ExprKind::Unsupported(kind_name(&expr.kind)))
                            }
                        };
                    }
                }
                // `crate::name!` reaches the macro `#[macro_export]` put in the crate
                // root; a path that does not name one is rustc's E0433, not a macro
                // this build declines to read. `crate::a::b!` for a plain `macro_rules!`
                // is E0433 in rustc too (only exported macros are path-addressable),
                // so a middle segment never resolves here.
                if !leading_colon && path.len() >= 2 && path[0] == "crate" {
                    let mname = path.last().cloned().unwrap_or_default();
                    let root = if path.len() == 2 { self.definition_at_root(&mname, expr.span).cloned() } else { None };
                    return match root {
                        Some(definition) => match self.expand_expression(&mname, &definition, tokens.clone(), expr.span, diags, depth) {
                            Some(expanded) => expanded,
                            None => {
                                *failed = true;
                                keep(ExprKind::Unsupported(kind_name(&expr.kind)))
                            }
                        },
                        None => {
                            diags.error(
                                busty_diag::Code::RESOLVE_FAILED,
                                expr.span,
                                format!("cannot find macro `{mname}!` in this scope"),
                            );
                            *failed = true;
                            keep(ExprKind::Unsupported(kind_name(&expr.kind)))
                        }
                    };
                }
                // `dep::name!` reaches a macro `dep` `#[macro_export]`ed without an
                // import: an exported macro is at its crate's root, and rustc
                // resolves a path there as readily as an imported name. The
                // absolute spelling `::dep::name!` is the same path, and is the one
                // that matters most: `$crate::name!` in an arm the image carried is
                // written that way here, so `anyhow::bail!` — a `$crate::__anyhow!`
                // one level in — is this arm.
                if path.len() == 2 {
                    if let Some(definition) = self.exported_macro(&path[0], &path[1]).cloned() {
                        return match self.expand_expression(&path[1], &definition, tokens.clone(), expr.span, diags, depth) {
                            Some(expanded) => expanded,
                            None => {
                                *failed = true;
                                keep(ExprKind::Unsupported(kind_name(&expr.kind)))
                            }
                        };
                    }
                    // A name missing from that set is **not** rustc's `E0433`: a
                    // crate's namespace at a path is its `#[macro_export]` set *and*
                    // whatever it re-exported, and the image leaves no record for a
                    // macro re-exported out of another crate (`pub use inner::m;`
                    // writes nothing), so this build cannot prove the name is absent.
                    // `mid::m!()` for exactly that shape is a program rustc builds and
                    // runs, which the corpus pins as `cross_crate_macro_reexported`.
                    // Declining is the true answer; the sentence says why, rather than
                    // naming a path this build never read.
                    if let Some((_, macros)) = self.foreign.iter().find(|(name, _)| *name == path[0]) {
                        let mut exported: Vec<&str> = macros.iter().map(|def| def.name.as_str()).collect();
                        exported.sort_unstable();
                        let carries = match exported.is_empty() {
                            true => "it carries none".to_owned(),
                            false => format!("it carries {}", exported.iter().map(|name| format!("`{name}!`")).collect::<Vec<_>>().join(", ")),
                        };
                        diags.error(
                            busty_diag::Code::UNSUPPORTED,
                            expr.span,
                            format!(
                                "`{name}!` through crate `{krate}` is not expanded in this build: that crate's metadata image carries the macros it `#[macro_export]`ed ({carries}) and no record of a macro it re-exported from another crate, so a name missing from it cannot be proved absent",
                                name = path[1],
                                krate = path[0]
                            ),
                        );
                        *failed = true;
                        return keep(ExprKind::Unsupported(kind_name(&expr.kind)));
                    }
                }
                if !leading_colon && path.len() == 1 {
                    if let Some(definition) = self.definition(&path[0], expr.span).cloned() {
                        return match self.expand_expression(&path[0], &definition, tokens.clone(), expr.span, diags, depth) {
                            Some(expanded) => expanded,
                            None => {
                                *failed = true;
                                keep(ExprKind::Unsupported(kind_name(&expr.kind)))
                            }
                        };
                    }
                    // A definition exists, below this call: that is a scope
                    // mistake with its own message, not an unknown macro. The
                    // builtin fmt macros are exempt because a program that
                    // defines its own `println!` (or `write!`) still has std's
                    // in scope above it: the definition lookup above already
                    // took the user's where it is in scope, and where it is
                    // not, the builtin is the macro rustc reaches — which is
                    // also what generated code (a derived `Debug` writing
                    // through `write!`) needs in a file that writes no such
                    // definition of its own.
                    if !is_std_prelude_macro(&path[0]) && self.definitions.iter().any(|def| def.name == path[0]) {
                        self.no_definition(&path[0], expr.span, diags, "expression");
                        *failed = true;
                        return keep(ExprKind::Unsupported(kind_name(&expr.kind)));
                    }
                    // Expression-position `include!`: rustc's textual splice where a
                    // value is wanted — `let x = include!("n.rs");`, `f(include!("n.rs"))`,
                    // a `const`'s initialiser. The file holds one expression and its
                    // tree stands where the invocation is.
                    if path[0] == "include" {
                        return match self.expression_include(tokens, expr.span, diags, depth) {
                            Some(expanded) => expanded,
                            None => {
                                *failed = true;
                                keep(ExprKind::Unsupported(kind_name(&expr.kind)))
                            }
                        };
                    }
                }
                // The builtin `println!` takes expressions, and an expression it
                // takes may be another macro call: `println!("{}", seven!())`.
                // `vec!` reads its own tokens (the `;` form is not an expression
                // list), so a failed generic parse is no refusal for it.
                // `vec!` reads its own tokens (the `;` form is not an expression
                // list) and so does `asm!` (`inout(reg) p` is not one either), so a
                // failed generic parse is no refusal for either.
                let reads_its_own_tokens = (path.last().map(|name| name.as_str()) == Some("quote"))
                    || (!leading_colon
                    && ((path.len() == 1 && path[0] == "vec")
                        // `stringify!` prints whatever tokens it is given, and its
                        // argument need not be an expression: `syn` writes
                        // `stringify!(self)` for the keyword set, which is the shape
                        // that made this a parse error before the expansion ran.
                        || (path.len() == 1 && path[0] == "stringify")
                        || (path.len() == 1 && path[0] == "matches")
                        || (path.len() == 1 && path[0] == "asm")
                        || (path.len() == 3
                            && (path[0] == "core" || path[0] == "std")
                            && path[1] == "arch"
                            && path[2] == "asm")));
                if let Some(why) = arguments_error {
                    if !reads_its_own_tokens {
                    diags.error(
                        busty_diag::Code::UNSUPPORTED,
                        expr.span,
                        format!("a `{}!` whose arguments are not expressions, because {why},", path.join("::")),
                    );
                    *failed = true;
                    return keep(ExprKind::Unsupported(kind_name(&expr.kind)));
                    }
                }
                // A prelude macro is built from the invocation's own tokens rather
                // than from the parsed argument list below (`matches!` takes a
                // pattern, which is not an expression), and the trees it builds are
                // walked here, so a macro written inside one of its arguments is
                // expanded too: `assert_eq!(format!(…).len(), 1)`,
                // `vec![concat!("a", "b")]`, `assert!(matches!(…))`. The arguments
                // are not expanded first — that would expand the same invocation
                // twice, once here and once in the walk, and `assert!(assert!(…))`
                // would then cost 2^depth expansions instead of one per level.
                //
                // `panic!` is the exception: a message that is formatted rather than
                // static falls through to the formatter below, whose arguments are
                // the expanded ones.
                if !leading_colon && path.len() == 1 && PRELUDE_MACROS.contains(&path[0].as_str()) {
                    let debug_assertions = self.cfg.holds(&Cfg::Name("debug_assertions".to_owned()));
                    if let Some(kind) =
                        builtin_prelude_macro(&path[0], tokens, expr.span, *from_expansion, debug_assertions, diags)
                    {
                        return match self.expand_fragment(&path[0], keep(kind), diags, failed, depth) {
                            Some(tree) => tree,
                            None => {
                                *failed = true;
                                keep(ExprKind::Unsupported(kind_name(&expr.kind)))
                            }
                        };
                    }
                    if diags.has_errors() || path[0] != "panic" {
                        *failed = true;
                        return keep(ExprKind::Unsupported(kind_name(&expr.kind)));
                    }
                }
                // The leading expression of a writer macro is expanded like any
                // other argument: `write!(make(), "…")` may hold a macro call.
                let first = first.as_ref().map(|first| self.expr(first, diags, failed, depth));
                let args: Vec<ExprTree> = args.iter().map(|arg| self.expr(arg, diags, failed, depth)).collect();
                match expand_macro(
                    path,
                    leading_colon,
                    format.as_deref(),
                    first.as_ref(),
                    &args,
                    tokens,
                    &self.cfg,
                    *from_expansion,
                    expr.span,
                    self.span_dir(expr.span),
                    self.file_paths.get(&expr.span.file).map(std::path::PathBuf::as_path),
                    diags,
                ) {
                    Some(kind) => keep(kind),
                    None => {
                        *failed = true;
                        keep(ExprKind::Unsupported(kind_name(&expr.kind)))
                    }
                }
            }
            ExprKind::Unary(op, inner) => keep(ExprKind::Unary(*op, Box::new(self.expr(inner, diags, failed, depth)))),
            ExprKind::Binary(op, left, right) => keep(ExprKind::Binary(
                *op,
                Box::new(self.expr(left, diags, failed, depth)),
                Box::new(self.expr(right, diags, failed, depth)),
            )),
            ExprKind::Call(payload) => {
                let CallExpr { callee, callee_span, type_args, args } = &**payload;
                let mut written = type_args.clone();
                for ty in written.iter_mut() {
                    self.expand_one_type(ty, *callee_span, diags, depth);
                }
                keep(ExprKind::Call(Box::new(CallExpr {
                callee: callee.clone(),
                callee_span: *callee_span,
                type_args: written,
                args: args.iter().map(|arg| self.expr(arg, diags, failed, depth)).collect(),
            })))
            }
            ExprKind::CallValue(payload) => {
                let CallValueExpr { callee, args } = &**payload;
                keep(ExprKind::CallValue(Box::new(CallValueExpr {
                callee: Box::new(self.expr(callee, diags, failed, depth)),
                args: args.iter().map(|arg| self.expr(arg, diags, failed, depth)).collect(),
            })))
            }
            // A closure's body is expanded like the block it is, and its
            // parameters stay as written: expansion does not name them.
            ExprKind::Closure(payload) => {
                let ClosureExpr { params, body, by_move, ret } = &**payload;
                keep(ExprKind::Closure(Box::new(ClosureExpr {
                params: params.clone(),
                body: Box::new(self.expr(body, diags, failed, depth)),
                by_move: *by_move,
                ret: ret.clone(),
            })))
            }
            ExprKind::If(payload) => {
                let IfExpr { cond, then, otherwise } = &**payload;
                keep(ExprKind::If(Box::new(IfExpr {
                cond: Box::new(self.expr(cond, diags, failed, depth)),
                then: self.block(then, diags, failed, depth),
                otherwise: otherwise.as_ref().map(|branch| Box::new(self.expr(branch, diags, failed, depth))),
            })))
            }
            ExprKind::While(payload) => {
                let WhileExpr { label, cond, body } = &**payload;
                keep(ExprKind::While(Box::new(WhileExpr {
                label: label.clone(),
                cond: Box::new(self.expr(cond, diags, failed, depth)),
                body: self.block(body, diags, failed, depth),
            })))
            }
            ExprKind::Loop(payload) => {
                let LoopExpr { label, body } = &**payload;
                keep(ExprKind::Loop(Box::new(LoopExpr { label: label.clone(), body: self.block(body, diags, failed, depth) })))
            }
            ExprKind::Block(body) => keep(ExprKind::Block(Box::new(self.block(body, diags, failed, depth)))),
            ExprKind::Return(value) => {
                keep(ExprKind::Return(value.as_ref().map(|v| Box::new(self.expr(v, diags, failed, depth)))))
            }
            ExprKind::Assign(payload) => {
                let AssignExpr { place, compound, value } = &**payload;
                keep(ExprKind::Assign(Box::new(AssignExpr {
                place: place.clone(),
                compound: *compound,
                value: Box::new(self.expr(value, diags, failed, depth)),
            })))
            }
            ExprKind::Field(payload) => {
                let FieldExpr { base, field, field_span } = &**payload;
                keep(ExprKind::Field(Box::new(FieldExpr {
                base: Box::new(self.expr(base, diags, failed, depth)),
                field: field.clone(),
                field_span: *field_span,
            })))
            }
            ExprKind::StructLit(payload) => {
                let StructLitExpr { path, path_span, type_args, fields, rest } = &**payload;
                let mut written = type_args.clone();
                for ty in written.iter_mut() {
                    self.expand_one_type(ty, *path_span, diags, depth);
                }
                keep(ExprKind::StructLit(Box::new(StructLitExpr {
                path: path.clone(),
                path_span: *path_span,
                type_args: written,
                fields: fields
                    .iter()
                    .map(|(name, expr, span)| (name.clone(), self.expr(expr, diags, failed, depth), *span))
                    .collect(),
                rest: rest.as_ref().map(|base| Box::new(self.expr(base, diags, failed, depth))),
            })))
            }
            ExprKind::Path(payload) => {
                let mut payload = (**payload).clone();
                for ty in payload.type_args.iter_mut() {
                    self.expand_one_type(ty, payload.span, diags, depth);
                }
                for ty in payload.qualifier_type_args.iter_mut() {
                    self.expand_one_type(ty, payload.span, diags, depth);
                }
                keep(ExprKind::Path(Box::new(payload)))
            }
            ExprKind::Str(_) | ExprKind::ByteStr(_) | ExprKind::Unit => keep(expr.kind.clone()),
            ExprKind::Try(inner) => keep(ExprKind::Try(Box::new(self.expr(inner, diags, failed, depth)))),
            ExprKind::AddrOfRaw { mutable, inner } => keep(ExprKind::AddrOfRaw {
                mutable: *mutable,
                inner: Box::new(self.expr(inner, diags, failed, depth)),
            }),
            ExprKind::Ref { mutable, inner } => {
                keep(ExprKind::Ref { mutable: *mutable, inner: Box::new(self.expr(inner, diags, failed, depth)) })
            }
            ExprKind::MethodCall(payload) => {
                let MethodCallExpr { receiver, name, name_span, type_args, args } = &**payload;
                let mut written = type_args.clone();
                for ty in written.iter_mut() {
                    self.expand_one_type(ty, *name_span, diags, depth);
                }
                keep(ExprKind::MethodCall(Box::new(MethodCallExpr {
                receiver: Box::new(self.expr(receiver, diags, failed, depth)),
                name: name.clone(),
                type_args: written,
                name_span: *name_span,
                args: args.iter().map(|arg| self.expr(arg, diags, failed, depth)).collect(),
            })))
            }
            ExprKind::Match(payload) => {
                let MatchExpr { scrutinee, arms, for_head } = &**payload;
                keep(ExprKind::Match(Box::new(MatchExpr {
                scrutinee: Box::new(self.expr(scrutinee, diags, failed, depth)),
                for_head: *for_head,
                arms: arms
                    .iter()
                    .map(|arm| ArmTree {
                        pattern: self.pattern(&arm.pattern, diags, failed, depth),
                        guard: arm.guard.as_ref().map(|guard| self.expr(guard, diags, failed, depth)),
                        body: self.expr(&arm.body, diags, failed, depth),
                        span: arm.span,
                    })
                    .collect(),
            })))
            }
            // An expansion's arguments were expanded before it was built, so a
            // panic's message is already the text the program prints.
            ExprKind::Panic { .. } => keep(expr.kind.clone()),
            ExprKind::Array { elements } => keep(ExprKind::Array {
                elements: elements.iter().map(|element| self.expr(element, diags, failed, depth)).collect(),
            }),
            ExprKind::VecLit { elements, repeat } => keep(ExprKind::VecLit {
                elements: elements.iter().map(|element| self.expr(element, diags, failed, depth)).collect(),
                repeat: repeat.as_ref().map(|count| Box::new(self.expr(count, diags, failed, depth))),
            }),
            ExprKind::Tuple(elements) => keep(ExprKind::Tuple(
                elements.iter().map(|element| self.expr(element, diags, failed, depth)).collect(),
            )),
            ExprKind::Repeat { value, len, len_span } => keep(ExprKind::Repeat {
                value: Box::new(self.expr(value, diags, failed, depth)),
                len: Box::new(self.expr(len, diags, failed, depth)),
                len_span: *len_span,
            }),
            ExprKind::Index { base, index } => keep(ExprKind::Index {
                base: Box::new(self.expr(base, diags, failed, depth)),
                index: Box::new(self.expr(index, diags, failed, depth)),
            }),
            ExprKind::IndexAssign { base, index, value } => keep(ExprKind::IndexAssign {
                base: Box::new(self.expr(base, diags, failed, depth)),
                index: Box::new(self.expr(index, diags, failed, depth)),
                value: Box::new(self.expr(value, diags, failed, depth)),
            }),
            ExprKind::DerefAssign { place, value } => keep(ExprKind::DerefAssign {
                place: Box::new(self.expr(place, diags, failed, depth)),
                value: Box::new(self.expr(value, diags, failed, depth)),
            }),
            ExprKind::FieldAssign(payload) => {
                let mut payload = (**payload).clone();
                payload.base = Box::new(self.expr(&payload.base, diags, failed, depth));
                payload.value = Box::new(self.expr(&payload.value, diags, failed, depth));
                keep(ExprKind::FieldAssign(Box::new(payload)))
            }
            ExprKind::Unsafe(inner) => keep(ExprKind::Unsafe(Box::new(self.expr(inner, diags, failed, depth)))),
            ExprKind::Cast(payload) => {
                let CastExpr { value, ty } = &**payload;
                let mut written = ty.clone();
                self.expand_one_type(&mut written, expr.span, diags, depth);
                keep(ExprKind::Cast(Box::new(CastExpr {
                value: Box::new(self.expr(value, diags, failed, depth)),
                ty: written,
            })))
            }
            ExprKind::Range { start, end, inclusive } => keep(ExprKind::Range {
                start: start.as_ref().map(|bound| Box::new(self.expr(bound, diags, failed, depth))),
                end: end.as_ref().map(|bound| Box::new(self.expr(bound, diags, failed, depth))),
                inclusive: *inclusive,
            }),
            ExprKind::For(payload) => {
                let ForExpr { label, head, iter, body } = &**payload;
                keep(ExprKind::For(Box::new(ForExpr {
                label: label.clone(),
                head: head.clone(),
                iter: Box::new(self.expr(iter, diags, failed, depth)),
                body: self.block(body, diags, failed, depth),
            })))
            }
            ExprKind::Int { .. }
            | ExprKind::Float { .. }
            | ExprKind::Bool(_)
            | ExprKind::Char(_)
            | ExprKind::Str(_)
            | ExprKind::Unit
            | ExprKind::Break { .. }
            | ExprKind::Continue { .. }
            | ExprKind::Unsupported(_)
            | ExprKind::NotAValue => keep(expr.kind.clone()),
            ExprKind::QualifiedPath(p) => {
                let mut p = (**p).clone();
                self.expand_one_type(&mut p.self_ty, p.span, diags, depth);
                keep(ExprKind::QualifiedPath(Box::new(p)))
            }
            ExprKind::Discard(value) => keep(ExprKind::Discard(Box::new(self.expr(value, diags, failed, depth)))),
            // An expansion's arguments were expanded before it was built, so the
            // pieces a `Fmt` holds are already final.
            ExprKind::Fmt(_) => keep(expr.kind.clone()),
        }
    }

    /// Walk what a prelude macro built from its own tokens, so a macro written
    /// inside one of its arguments is expanded too. The walk is the same one every
    /// expansion gets, and it carries the same bound: a fragment whose calls expand
    /// to themselves is refused at [`macro_rules::RECURSION_LIMIT`] with an error
    /// naming the macro, never walked without end.
    fn expand_fragment(
        &mut self,
        name: &str,
        tree: ExprTree,
        diags: &mut Diags,
        failed: &mut bool,
        depth: usize,
    ) -> Option<ExprTree> {
        if self.halted {
            return None;
        }
        if depth >= macro_rules::RECURSION_LIMIT {
            self.halted = true;
            diags.error(
                busty_diag::Code::MACRO_FAILED,
                tree.span,
                format!(
                    "the macro `{name}!` reached this build's expansion depth of {}: refusing rather than expanding without a bound",
                    macro_rules::RECURSION_LIMIT
                ),
            );
            return None;
        }
        let mut nested = false;
        let walked = self.expr(&tree, diags, &mut nested, depth + 1);
        if nested {
            *failed = true;
            return None;
        }
        Some(walked)
    }

    /// Expand one expression-position invocation and parse the result as an
    /// expression, then expand whatever that expression itself calls.
    fn expand_expression(
        &mut self,
        name: &str,
        definition: &macro_rules::Definition,
        tokens: TokenStream,
        at: Span,
        diags: &mut Diags,
        depth: usize,
    ) -> Option<ExprTree> {
        let expanded = self.expand_tokens(name, definition, tokens, at, depth, diags)?;
        // The expression this macro writes is written in the defining crate: a
        // macro call among its tokens resolves there.
        let caller_origin = std::mem::replace(&mut self.origin, definition.origin().map(str::to_owned));
        let walked = match syn::parse_str::<syn::Expr>(&expanded.to_string()) {
            Ok(parsed) => {
                let literals = std::mem::take(&mut self.expansion_literals);
                let tree = as_expansion(literals.clone(), || expr_tree(&parsed, &SpanMap(at, Some(&self.cfg)), at.file));
                let mut failed = false;
                // The walk is inside the frame too: a macro this expansion calls
                // parses its own output on top of it, and a literal the outer
                // transcriber wrote must still read as that transcriber's.
                let was_expanding = std::mem::replace(&mut self.expanding, true);
                let expanded = as_expansion(literals, || self.expr(&tree, diags, &mut failed, depth + 1));
                self.expanding = was_expanding;
                match failed {
                    true => None,
                    false => Some(expanded),
                }
            }
            Err(err) => {
                diags.error(
                    busty_diag::Code::MACRO_FAILED,
                    at,
                    format!(
                        "the macro `{name}!` expanded to tokens that are not an expression, because {err}: `{}`",
                        one_line(&expanded.to_string())
                    ),
                );
                None
            }
        };
        self.origin = caller_origin;
        walked
    }

    /// Expand one invocation written as a statement. A statement is the one place
    /// an expansion may be *several* statements (`let a = 1; let b = 2;` is a
    /// legal arm), so the tokens are parsed as a block and its statements spliced
    /// into the body rather than parsed as one expression.
    fn statement(&mut self, call: &ExprTree, diags: &mut Diags, failed: &mut bool, depth: usize) -> Vec<StmtTree> {
        let ExprKind::Macro(payload) = &call.kind else {
            return vec![StmtTree { span: call.span, form: StmtForm::Expr(self.expr(call, diags, failed, depth)) }];
        };
        let MacroExpr { path, leading_colon, tokens, .. } = &**payload;
        let (path, leading_colon) = match path.first().map(String::as_str) {
            Some("::") => (&path[1..], true),
            _ => (path.as_slice(), *leading_colon),
        };
        let statement_macro: Option<(String, macro_rules::Definition)> = if !leading_colon && path.len() == 1 {
            self.definition(&path[0], call.span).cloned().map(|def| (path[0].clone(), def))
        } else if !leading_colon && path.len() == 2 && path[0] == "crate" {
            self.definition_at_root(&path[1], call.span).cloned().map(|def| (path[1].clone(), def))
        } else if path.len() == 2 {
            self.exported_macro(&path[0], &path[1]).cloned().map(|def| (path[1].clone(), def))
        } else {
            None
        };
        if let Some((name, definition)) = statement_macro {
            match self.expand_statements(&name, &definition, tokens.clone(), call.span, diags, depth) {
                Some(stmts) => return stmts,
                None => {
                    *failed = true;
                    return vec![StmtTree {
                        span: call.span,
                        form: StmtForm::Unsupported(kind_name(&call.kind)),
                    }];
                }
            }
        }
        if !leading_colon && path.len() == 1 {
            if !is_std_prelude_macro(&path[0]) && self.definitions.iter().any(|def| def.name == path[0]) {
                self.no_definition(&path[0], call.span, diags, "statement");
                *failed = true;
                return vec![StmtTree { span: call.span, form: StmtForm::Unsupported(kind_name(&call.kind)) }];
            }
            // Statement-position `include!`: rustc's textual splice inside a block.
            // The file is parsed as a single expression — statement position is
            // expression position in rustc — and its text stands where the
            // invocation is. Its items and any `macro_rules!` are not hoisted.
            if path[0] == "include" {
                return match self.statement_include(tokens, call.span, diags, depth) {
                    Some(stmts) => stmts,
                    None => {
                        *failed = true;
                        vec![StmtTree { span: call.span, form: StmtForm::Unsupported(kind_name(&call.kind)) }]
                    }
                };
            }
        }
        vec![StmtTree { span: call.span, form: StmtForm::Expr(self.expr(call, diags, failed, depth)) }]
    }

    /// The directory a relative path written at `at` resolves in: the directory of
    /// the file the item being expanded was *read from* when `include!` spliced it
    /// out of another file, then the directory recorded for the span's file, then
    /// the crate root's.
    fn span_dir(&self, at: Span) -> Option<&std::path::Path> {
        self.item_dir
            .as_deref()
            .map(|dir| dir.as_path())
            .or_else(|| self.file_dirs.get(&at.file).map(|dir| dir.as_path()))
            .or(self.root.as_deref())
    }

    /// Walk a tree a splice moved in, with relative paths resolving in `dir`.
    ///
    /// The same rule the item-position splice follows, one layer down: a fragment's
    /// text is written *in the fragment*, so a statement `include!("b/body.rs")`
    /// whose body reads `include_str!("t.txt")` names the file beside `b/body.rs` —
    /// not beside the file that invoked the splice. The directory replaces the
    /// item's own for the length of the walk (the splice is the innermost scope) and
    /// is restored after, so the rest of the including body still resolves beside
    /// itself.
    ///
    /// It scopes the *item's* directory slot and not the `FileId` map: the spliced
    /// text carries the invocation's `FileId`, so a map entry for it would be the
    /// including file's own entry — the leak this walk exists to avoid.
    fn with_splice_dir<T>(&mut self, dir: &std::path::Path, walk: impl FnOnce(&mut Self) -> T) -> T {
        let saved = self.item_dir.replace(std::sync::Arc::new(dir.to_path_buf()));
        let out = walk(self);
        self.item_dir = saved;
        out
    }

    /// The file a body-position `include!` names, and its text: the path folded
    /// the same way an item-level splice folds it, resolved beside the file the
    /// invocation is written in. A file that includes itself, or two that include
    /// each other, would read and parse without end, so the crate's
    /// [`INCLUDE_LIMIT`] is spent here too. `None` is a refusal, already reported.
    fn include_text(&mut self, tokens: &TokenStream, at: Span, diags: &mut Diags) -> Option<(String, std::path::PathBuf, String)> {
        let path = match fold_value(tokens) {
            LiteralMacro::Value(path) => path,
            LiteralMacro::Missing(variable) => {
                diags.error(
                    busty_diag::Code::UNSUPPORTED,
                    at,
                    format!("`include!` names the environment variable `{variable}`, and this build does not have it"),
                );
                return None;
            }
            LiteralMacro::NotLiteral => {
                diags.error(
                    busty_diag::Code::UNSUPPORTED,
                    at,
                    format!(
                        "`include!({})`: this build splices a path that is a string literal or a `concat!` of literals and `env!`s, because the file is read at compile time",
                        one_line(&tokens.to_string())
                    ),
                );
                return None;
            }
        };
        if self.included >= INCLUDE_LIMIT {
            diags.error(
                busty_diag::Code::UNSUPPORTED,
                at,
                format!(
                    "this crate reached {INCLUDE_LIMIT} `include!`s and `include!(\"{path}\")` asked for one more: refusing rather than splicing without a bound, which is what a file that includes itself would do"
                ),
            );
            return None;
        }
        self.included += 1;
        let dir = self.span_dir(at);
        let resolved = match resolve_include(&path, dir) {
            Ok(resolved) => resolved,
            Err(reason) => {
                diags.error(busty_diag::Code::UNSUPPORTED, at, reason);
                return None;
            }
        };
        let text = match std::fs::read_to_string(&resolved) {
            Ok(text) => text,
            Err(error) => {
                diags.error(
                    busty_diag::Code::UNSUPPORTED,
                    at,
                    format!("`include!(\"{path}\")` could not read {}: {error}", resolved.display()),
                );
                return None;
            }
        };
        Some((path, resolved, text))
    }

    /// Splice a statement-position `include!`: read the file beside the invoking
    /// file, parse its text as a block, and hand back the block's statements. Its
    /// items reach the enclosing block as [`StmtForm::Item`] (the driver hoists
    /// them), and a `macro_rules!` it writes is registered for the statements after
    /// the splice. `None` is a refusal, already reported.
    fn statement_include(
        &mut self,
        tokens: &TokenStream,
        at: Span,
        diags: &mut Diags,
        depth: usize,
    ) -> Option<Vec<StmtTree>> {
        let (path, resolved, text) = self.include_text(tokens, at, diags)?;
        // rustc parses an `include!` in statement position as an **expression**:
        // the file must hold exactly one expression (no trailing semicolon), and a
        // `let`, an item or a second expression is refused there ("include macro
        // expected single expression in source"). Match that exactly.
        let parsed = match syn::parse_str::<syn::Expr>(&text) {
            Ok(expr) => expr,
            Err(_) => {
                diags.error(
                    busty_diag::Code::UNSUPPORTED,
                    at,
                    format!(
                        "statement-position `include!(\"{path}\")` reads {}, and rustc requires a single expression there (include macro expected single expression in source)",
                        resolved.display()
                    ),
                );
                return None;
            }
        };
        let tree = expr_tree(&parsed, &SpanMap(at, Some(&self.cfg)), at.file);
        let mut failed = false;
        // Everything written in the fragment is resolved in the fragment: the file
        // this splice read was found beside the invoking file, and a relative path
        // *inside* it names a file beside the fragment, at any depth of a mix of
        // item and statement splices.
        let expanded = self.with_splice_dir(included_dir(&resolved), |engine| engine.expr(&tree, diags, &mut failed, depth + 1));
        if failed {
            return None;
        }
        Some(vec![StmtTree { span: at, form: StmtForm::Expr(expanded) }])
    }

    /// Splice an expression-position `include!`: the file holds one expression and
    /// its tree stands where the invocation is written, so `let x = include!("n.rs");`
    /// and `f(include!("n.rs"))` read the file at build time as rustc does.
    /// Statement position reaches [`Self::statement_include`] instead, through the
    /// statement walk. `None` is a refusal, already reported.
    fn expression_include(&mut self, tokens: &TokenStream, at: Span, diags: &mut Diags, depth: usize) -> Option<ExprTree> {
        let (path, resolved, text) = self.include_text(tokens, at, diags)?;
        let parsed = match syn::parse_str::<syn::Expr>(&text) {
            Ok(expr) => expr,
            Err(_) => {
                diags.error(
                    busty_diag::Code::UNSUPPORTED,
                    at,
                    format!(
                        "`include!(\"{path}\")` reads {}, and rustc requires a single expression in that file (include macro expected single expression in source)",
                        resolved.display()
                    ),
                );
                return None;
            }
        };
        let tree = expr_tree(&parsed, &SpanMap(at, Some(&self.cfg)), at.file);
        let mut failed = false;
        let expanded = self.with_splice_dir(included_dir(&resolved), |engine| engine.expr(&tree, diags, &mut failed, depth + 1));
        match failed {
            true => None,
            false => Some(expanded),
        }
    }

    fn expand_statements(
        &mut self,
        name: &str,
        definition: &macro_rules::Definition,
        tokens: TokenStream,
        at: Span,
        diags: &mut Diags,
        depth: usize,
    ) -> Option<Vec<StmtTree>> {
        let expanded = self.expand_tokens(name, definition, tokens, at, depth, diags)?;
        let caller_origin = std::mem::replace(&mut self.origin, definition.origin().map(str::to_owned));
        let wrapped = format!("{{ {} }}", expanded);
        let made = match syn::parse_str::<syn::Block>(&wrapped) {
            Ok(block) => {
                let literals = std::mem::take(&mut self.expansion_literals);
                let tree = as_expansion(literals.clone(), || {
                    let lines = SpanMap(at, Some(&self.cfg));
                    block_tree(&block, &lines, at.file)
                });
                let mut failed = false;
                let was_expanding = std::mem::replace(&mut self.expanding, true);
                let mut body = as_expansion(literals, || self.block(&tree, diags, &mut failed, depth + 1));
                self.expanding = was_expanding;
                if failed {
                    return None;
                }
                if let Some(tail) = body.tail.take() {
                    body.stmts.push(StmtTree { span: at, form: StmtForm::Expr(*tail) });
                }
                Some(std::mem::take(&mut body.stmts))
            }
            Err(err) => {
                diags.error(
                    busty_diag::Code::MACRO_FAILED,
                    at,
                    format!("the macro `{name}!` expanded to tokens that are not statements, because {err}: `{}`", one_line(&wrapped)),
                );
                None
            }
        };
        self.origin = caller_origin;
        made
    }

    fn block(&mut self, body: &BodyTree, diags: &mut Diags, failed: &mut bool, depth: usize) -> BodyTree {
        // A `use` written in this block is in scope for the whole block and for
        // nothing outside it, so its bindings are pushed for this walk only.
        let block_imports = self.bind_block_imports(body);
        let block_macros = self.definitions.len();
        let walked = self.block_statements(body, diags, failed, depth);
        self.unbind_block_imports(block_imports);
        self.definitions.truncate(block_macros);
        self.definition_scopes.truncate(block_macros);
        self.definition_imported.truncate(block_macros);
        walked
    }

    fn block_statements(&mut self, body: &BodyTree, diags: &mut Diags, failed: &mut bool, depth: usize) -> BodyTree {
        let mut stmts = Vec::with_capacity(body.stmts.len());
        for stmt in &body.stmts {
            match &stmt.form {
                StmtForm::Let(payload) => {
                    let mut ty = payload.ty.clone();
                    if let Some(written) = ty.as_mut() {
                        self.expand_one_type(written, stmt.span, diags, depth);
                    }
                    stmts.push(StmtTree {
                        span: stmt.span,
                        form: StmtForm::Let(Box::new(LetStmt {
    is_const: payload.is_const,
                            name: payload.name.clone(),
                            name_span: payload.name_span,
                            mutable: payload.mutable,
                            ty,
                            init: payload.init.as_ref().map(|init| self.expr(init, diags, failed, depth)),
                        })),
                    })
                }
                StmtForm::LetPat(payload) => {
                    let mut ty = payload.ty.clone();
                    if let Some(written) = ty.as_mut() {
                        self.expand_one_type(written, stmt.span, diags, depth);
                    }
                    stmts.push(StmtTree {
                        span: stmt.span,
                        form: StmtForm::LetPat(Box::new(LetPatStmt {
                            pattern: self.pattern(&payload.pattern, diags, failed, depth),
                            ty,
                            init: self.expr(&payload.init, diags, failed, depth),
                            otherwise: payload
                                .otherwise
                                .as_ref()
                                .map(|block| self.expr(block, diags, failed, depth)),
                        })),
                    })
                }
                // A macro call that *is* a statement: its expansion may be one
                // statement or several, so it is spliced rather than kept whole.
                StmtForm::Expr(call @ ExprTree { kind: ExprKind::Macro(_), .. }) => {
                    stmts.extend(self.statement(call, diags, failed, depth))
                }
                StmtForm::Expr(expr) => {
                    stmts.push(StmtTree { span: stmt.span, form: StmtForm::Expr(self.expr(expr, diags, failed, depth)) })
                }
                // A block's `use` names no expression: it arrives whole and is
                // resolved where the block's scope is built.
                StmtForm::Use(leaves) => {
                    stmts.push(StmtTree { span: stmt.span, form: StmtForm::Use(leaves.clone()) })
                }
                // A nested item arrives whole for the same reason: the driver
                // hoists its definition to the enclosing module and expands
                // that copy's body there, so this statement's own copy is
                // carried without expansion — nothing downstream of the
                // checker reads it.
                //
                // A `macro_rules!` written in a block is the exception: its
                // scope is textual from the definition to the end of the block,
                // so it is registered here and not hoisted.
                StmtForm::Item(item) if item.kind == ItemKind::MacroDef => {
                    self.define(item, diags);
                }
                StmtForm::Item(item) => {
                    stmts.push(StmtTree { span: stmt.span, form: StmtForm::Item(item.clone()) })
                }
                StmtForm::Unsupported(what) => {
                    stmts.push(StmtTree { span: stmt.span, form: StmtForm::Unsupported(what.clone()) })
                }
            }
        }
        // A macro call in the tail is a macro call in the *statement* slot it was
        // written in, and rustc splices it there: the arm may write several
        // statements and the block's value is the last of them. Expanding it as one
        // expression instead read `memchr`'s `debug!` as `log!(log::debug!(…))`,
        // whose `#[cfg(feature = "logging")]` block is a statement and not an
        // expression — so the dead block was expanded and refused by name rather
        // than dropped.
        let tail = match body.tail.as_deref() {
            None => None,
            Some(call @ ExprTree { kind: ExprKind::Macro(_), .. })
                if !self.expanding && !matches!(&call.kind, ExprKind::Macro(payload) if payload.brace_delimited) =>
            {
                Some(Box::new(self.expr(call, diags, failed, depth)))
            }
            Some(call @ ExprTree { kind: ExprKind::Macro(_), .. }) => {
                let mut spliced = self.statement(call, diags, failed, depth);
                match spliced.pop() {
                    Some(last) => match last.form {
                        StmtForm::Expr(expr) => {
                            stmts.extend(spliced);
                            Some(Box::new(expr))
                        }
                        form => {
                            stmts.extend(spliced);
                            stmts.push(StmtTree { span: last.span, form });
                            None
                        }
                    },
                    None => None,
                }
            }
            Some(tail) => Some(Box::new(self.expr(tail, diags, failed, depth))),
        };
        BodyTree::new(BodyInner { stmts, tail })
    }

    /// A pattern's literal is an expression, so it is expanded like one. A macro
    /// in pattern position is still a construct this build does not have.
    fn pattern(&mut self, pat: &PatTree, diags: &mut Diags, failed: &mut bool, depth: usize) -> PatTree {
        match pat {
            PatTree::Literal(expr) => PatTree::Literal(self.expr(expr, diags, failed, depth)),
            PatTree::At { name, mutable, by_ref, pattern, span } => PatTree::At {
                name: name.clone(),
                mutable: *mutable,
                by_ref: *by_ref,
                pattern: Box::new(self.pattern(pattern, diags, failed, depth)),
                span: *span,
            },
            PatTree::Variant { path, path_span, args, parens, rest } => PatTree::Variant {
                path: path.clone(),
                path_span: *path_span,
                args: args.iter().map(|arg| self.pattern(arg, diags, failed, depth)).collect(),
                parens: *parens,
                rest: *rest,
            },
            PatTree::Slice { elems, rest, bound, span } => PatTree::Slice {
                elems: elems.iter().map(|elem| self.pattern(elem, diags, failed, depth)).collect(),
                rest: *rest,
                bound: bound.clone(),
                span: *span,
            },
            PatTree::Tuple { elems, span } => PatTree::Tuple {
                elems: elems.iter().map(|elem| self.pattern(elem, diags, failed, depth)).collect(),
                span: *span,
            },
            PatTree::Struct { path, path_span, fields, rest } => PatTree::Struct {
                path: path.clone(),
                path_span: *path_span,
                fields: fields
                    .iter()
                    .map(|(name, field)| (name.clone(), self.pattern(field, diags, failed, depth)))
                    .collect(),
                rest: *rest,
            },
            other => other.clone(),
        }
    }
}

/// Turn a refusal from the matcher into the diagnostic a program reads. Naming
/// the macro is this function's job because the matcher is only told tokens.
#[cfg(feature = "syn-frontend")]
fn report_expansion(diags: &mut Diags, name: &str, at: Span, failure: macro_rules::Failure) {
    match failure {
        macro_rules::Failure::Unsupported(message) => diags.error(
            busty_diag::Code::UNSUPPORTED,
            at,
            format!("the macro `{name}!` is not expanded by this build: {message}"),
        ),
        macro_rules::Failure::NoRule { expected, found } => {
            let arms: Vec<String> = expected.iter().map(|arm| format!("`{arm}`")).collect();
            diags.error(
                busty_diag::Code::MACRO_FAILED,
                at,
                format!("the macro `{name}!` has no rule matching `{found}`; its matchers are {}", arms.join(", ")),
            )
        }
        macro_rules::Failure::Unguarded(variable) => diags.error(
            busty_diag::Code::MACRO_FAILED,
            at,
            format!("the macro `{name}!` writes `${variable}` outside the repetition that binds it"),
        ),
        macro_rules::Failure::Hygiene { name: local } => diags.error(
            busty_diag::Code::UNSUPPORTED,
            at,
            format!(
                "the macro `{name}!` writes a local named `{local}` and this invocation writes that name too; this build has no macro hygiene, so it cannot tell the macro's `{local}` from the call site's and refuses rather than compile the wrong one"
            ),
        ),
    }
}

/// How many tokens a stream holds, counting the ones inside groups: a token
/// stream's top level is a handful of tokens however much a group contains, and a
/// budget that counts only the top level never sees the volume grow.
#[cfg(feature = "syn-frontend")]
fn token_volume(tokens: &TokenStream) -> usize {
    let mut total = 0usize;
    for token in tokens.clone() {
        total += 1;
        if let proc_macro2::TokenTree::Group(group) = token {
            total += token_volume(&group.stream());
        }
    }
    total
}

/// One line of an expansion for a diagnostic: a macro can produce a page of
/// tokens, and a message that quotes all of it is a message nobody reads.
#[cfg(feature = "syn-frontend")]
fn one_line(tokens: &str) -> String {
    let flat = tokens.split_whitespace().collect::<Vec<_>>().join(" ");
    match flat.chars().count() > 200 {
        true => format!("{}…", flat.chars().take(200).collect::<String>()),
        false => flat,
    }
}

#[cfg(feature = "syn-frontend")]
impl BuiltinExpansion {
    /// The item walk itself: one engine serves the file, so the place a call holds
    /// keeps rising across modules and across the items macros write.
    /// `dir` is the directory of the file whose items these are: a relative
    /// `include!` inside them names a file beside it, which is rustc's rule. The
    /// crate root gets its directory from `set_crate_root`; an engine that was
    /// never told one walks with `None` and falls back to the package-root search
    /// `resolve_include` documents.
    fn expand_items(
        &mut self,
        items: &mut Vec<ItemTree>,
        diags: &mut Diags,
        depth: usize,
        dir: Option<&std::path::Path>,
        mod_dir: Option<&std::path::Path>,
    ) {
        // Remember this file's directory, so an `include_str!`/`include_bytes!`
        // whose body/expression is expanded in a later pass still resolves its
        // relative path beside the file that wrote it.
        // Remember this file's directory, so an `include_str!`/`include_bytes!`
        // whose body/expression is expanded in a later pass still resolves its
        // relative path beside the file that wrote it.
        //
        // **A spliced list records nothing here, on purpose.** `splice_include`
        // parses the fragment with the invocation's span, so every item it produced
        // carries the *includer's* `FileId`; writing `dir` (the fragment's) against
        // that id would move every later relative path in the including file beside
        // the fragment — `include!("sub/mods.rs")` then `static S: &str =
        // include_str!("expr.rs")` printed `sub/expr.rs`, with no diagnostic. The
        // fragment's directory travels on the items instead ([`ItemTree::dir`]),
        // which is also the only place it can live: the includer's own bodies need
        // the includer's directory from this map at the same time.
        if let (Some(d), Some(first)) = (dir, items.first()) {
            if first.dir.is_none() {
                self.file_dirs.entry(first.span.file).or_insert_with(|| d.to_path_buf());
            }
        }
        // A `use dep::name;` is in scope for the whole of its module, whatever
        // order the module writes it in, so the module's imports register before
        // its items are walked.
        self.bind_imports(items);
        let mut at = 0usize;
        while at < items.len() {
            // Every item records the scope it is in, so a call in its body — expanded
            // in its own pass — is answered from the item rather than from a span.
            if items[at].scope.is_none() {
                items[at].scope = Some(self.written_scope());
            }
            self.context = items[at].scope.clone();
            self.expand_item_field_types(&mut items[at], diags);
            match items[at].kind {
                ItemKind::MacroDef => {
                    let item = items[at].clone();
                    self.define(&item, diags);
                    at += 1;
                }
                ItemKind::MacroCall => {
                    let item = items[at].clone();
                    if let Some(tokens) = self.include_tokens(&item) {
                        // A splice's items are walked like the file's own — they get
                        // scopes, definitions register and calls expand in source
                        // order — so the walk descends into them where the invocation
                        // stood, which is what a textual splice means. The directory
                        // they are walked in is the included file's, because a
                        // relative `include!` inside it names a file beside *it*.
                        let made = match self.splice_include(&item, tokens, diags, dir) {
                            Some((mut spliced, file)) => {
                                // `include!` is a textual splice: the file's items are
                                // the including module's, so both the `include!` and the
                                // `mod` search inside them use the included file's own
                                // directory, exactly as a written file beside it would.
                                self.expand_items(&mut spliced, diags, depth, file.parent(), file.parent());
                                spliced
                            }
                            None => Vec::new(),
                        };
                        let count = made.len();
                        items.splice(at..=at, made);
                        at += count;
                        continue;
                    }
                    let mut made = self.expand_item(&item, diags, depth, dir, mod_dir);
                    // An item a macro *wrote* has its types expanded here, under the
                    // scope the call was made in: `syn` declares every syntax node with
                    // `ast_struct!`, so its 158 `Token![…]` field types are all inside
                    // expansions, and a pass over the written items alone would see
                    // none of them.
                    for written in &mut made {
                        self.expand_item_field_types(written, diags);
                    }
                    let count = made.len();
                    // The call is replaced by what it wrote, in the place it was
                    // written: an item-level macro inside a module produces items
                    // inside that module.
                    items.splice(at..=at, made);
                    // The spliced items are visited by this same walk rather than
                    // skipped: `syn`'s `ast_enum_of_structs!` writes `ast_struct!`
                    // calls, whose own expansions are where the `Token![…]` field
                    // types finally appear. Re-visiting is safe — an expanded item is
                    // no longer a call — and the engine's expansion limits bound a
                    // macro that writes itself.
                    let _ = count;
                }
                ItemKind::Mod => {
                    // A `mod name;` whose file nothing has read yet — one a macro
                    // wrote after the parse phase ran, or one declared inside a
                    // module this walk itself loaded — is read here. A module the
                    // driver already loaded carries its items, so nothing is read.
                    let mut loaded_child: Option<std::path::PathBuf> = None;
                    if matches!(&items[at].data, ItemData::Mod(module) if module.items.is_none()) {
                        let (name, has_path) = match &items[at].data {
                            ItemData::Mod(module) => (module.name.clone(), module.attrs.has("path")),
                            _ => unreachable!("only a module reaches here"),
                        };
                        if let Some((loaded, path)) = self.load_file_module(&name, has_path, mod_dir, items[at].span, diags) {
                            loaded_child = module_dir_of(&path);
                            if let ItemData::Mod(module) = &mut items[at].data {
                                module.file = Some(path.display().to_string());
                                module.items = Some(loaded);
                            }
                        }
                    }
                    if let ItemData::Mod(tree) = &mut items[at].data {
                        if let Some(nested) = &mut tree.items {
                            // `#[macro_use] mod m;` imports m's own definitions
                            // into this module from this item on — recorded by
                            // `define` under this scope while the walk is in m.
                            let saved = self.macro_use.take();
                            if tree.attrs.has("macro_use") {
                                let seq = self.context.as_ref().map(|scope| scope.seq).unwrap_or(0);
                                let modules = self.module_path();
                                self.macro_use = Some((
                                    self.module.iter().cloned().chain(std::iter::once(tree.name.clone())).collect(),
                                    MacroScope { modules, seq },
                                ));
                            }
                            // Two directories, because a module file's own `mod name;`
                            // children and its relative `include!` resolve in different
                            // places. A `mod name;` this walk just read has its children
                            // in `module_dir_of` — `src/a/mod.rs` and `src/a.rs` both
                            // look for `a/*.rs`; a module the driver loaded has its
                            // children there too (`module_dir_of(tree.file)`), even
                            // though its relative `include!` resolves beside the file
                            // itself (that file's parent). An inline module's items are
                            // its own declaring file's, so they keep the walk's both.
                            let child_include = tree
                                .file
                                .as_ref()
                                .and_then(|file| std::path::Path::new(file).parent().map(std::path::Path::to_path_buf))
                                .or_else(|| dir.map(std::path::Path::to_path_buf));
                            let child_mod = loaded_child
                                .clone()
                                .or_else(|| tree.file.as_ref().and_then(|file| module_dir_of(std::path::Path::new(file))))
                                .or_else(|| mod_dir.map(std::path::Path::to_path_buf));
                            self.module.push(tree.name.clone());
                            let entry = self.position;
                            self.module_entry.push(entry);
                            self.expand_items(nested, diags, depth, child_include.as_deref(), child_mod.as_deref());
                            self.module_entry.pop();
                            self.module.pop();
                            self.macro_use = saved;
                        }
                    }
                    at += 1;
                }
                ItemKind::Impl => {
                    // A macro invoked at item position inside an `impl` block
                    // writes items of that block, so they are spliced in where
                    // the invocation stood, in the walk's own order.
                    self.expand_impl_macros(&mut items[at], diags, depth);
                    at += 1;
                }
                ItemKind::Use => {
                    if let ItemData::Use(tree) = &items[at].data {
                        self.record_imports(tree);
                    }
                    at += 1;
                }
                _ => at += 1,
            }
        }
    }

    /// Read the file a `mod name;` names, for a module the parse phase never saw —
    /// one a macro wrote, or one declared inside a module this walk loaded (an
    /// `include!`ed fragment included). `mod x;` beside `dir` is `dir/x.rs` or
    /// `dir/x/mod.rs`, the by-name search rustc uses; this walk reads no `#[path]`
    /// attribute, so a declaration carrying one is refused by name rather than
    /// read from the wrong place. Returns the parsed items and the file they came
    /// from.
    ///
    /// The count is `INCLUDE_LIMIT`, shared with `include!`, so a module that
    /// (through a macro) declares itself again reads a bounded number of files and
    /// is then refused — a cycle ends with a diagnostic, not a read loop.
    fn load_file_module(
        &mut self,
        name: &str,
        has_path: bool,
        dir: Option<&std::path::Path>,
        span: Span,
        diags: &mut Diags,
    ) -> Option<(Vec<ItemTree>, std::path::PathBuf)> {
        if has_path {
            diags.error(
                busty_diag::Code::UNSUPPORTED,
                span,
                format!("a `mod {name};` carrying `#[path]` that this walk loads (one a macro wrote, or one inside a module file it read — an `include!`ed fragment included) is not implemented in this build: this walk reads no `#[path]` attribute, and finds the file by name beside the declaring file"),
            );
            return None;
        }
        let Some(dir) = dir else {
            diags.error(
                busty_diag::Code::UNSUPPORTED,
                span,
                format!("a macro wrote `mod {name};`, and this build has no directory to look for its file in"),
            );
            return None;
        };
        if self.included >= INCLUDE_LIMIT {
            diags.error(
                busty_diag::Code::UNSUPPORTED,
                span,
                format!("this crate reached {INCLUDE_LIMIT} `include!`s and module files and `mod {name};` asked for one more: refusing rather than reading without a bound"),
            );
            return None;
        }
        let flat = dir.join(format!("{name}.rs"));
        let nested = dir.join(name).join("mod.rs");
        let path = match (flat.is_file(), nested.is_file()) {
            (true, true) => {
                diags.error(
                    busty_diag::Code::AMBIGUOUS_MODULE_FILE,
                    span,
                    format!("file for module `{name}` found at both {name}.rs and {name}/mod.rs"),
                );
                return None;
            }
            (true, false) => flat,
            (false, true) => nested,
            (false, false) => {
                diags.error(
                    busty_diag::Code::FILE_NOT_FOUND_FOR_MODULE,
                    span,
                    format!("file not found for module `{name}`: no {name}.rs or {name}/mod.rs beside it"),
                );
                return None;
            }
        };
        self.included += 1;
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => {
                diags.error(busty_diag::Code::FILE_NOT_FOUND_FOR_MODULE, span, format!("could not read {}: {error}", path.display()));
                return None;
            }
        };
        // The file this `mod` names is a file like the crate root: its items get
        // its own offsets rather than the invocation's, so two of them are two
        // items and a `struct` in one function is that function's. The caller
        // registers the text under the id once the walk is over.
        let named = path.display().to_string();
        let read = self.file_base.and_then(|base| {
            let id = u32::from(base).checked_add(self.read_files.len() as u32)?;
            (id < u32::from(u16::MAX)).then_some(FileId(id as u16))
        });
        let items = match read {
            Some(file) => match parse_items_in(file, &text, &self.cfg) {
                Ok((items, header)) => {
                    self.read_files.push((named, text, header));
                    items
                }
                Err(err) => {
                    diags.error(
                        busty_diag::Code::UNSUPPORTED,
                        span,
                        format!("module `{name}` at {} is not a list of items, because {err}", path.display()),
                    );
                    return None;
                }
            },
            None => match parse_items(&text, span, &self.cfg) {
                Ok(items) => items,
                Err(err) => {
                    diags.error(
                        busty_diag::Code::UNSUPPORTED,
                        span,
                        format!("module `{name}` at {} is not a list of items, because {err}", path.display()),
                    );
                    return None;
                }
            },
        };
        Some((items, path))
    }
}

/// The directory a *module file*'s own `mod name;` children resolve in: a `mod.rs`
/// uses its own directory and any other file a directory named after its stem — so
/// `src/a/mod.rs` and `src/a.rs` both look for `a/*.rs`, as rustc has it. The crate
/// root is not a module and uses its own directory instead. Mirrors the driver's
/// `module_dir_of`, which a macro-produced module never reaches.
#[cfg(feature = "syn-frontend")]
fn module_dir_of(path: &std::path::Path) -> Option<std::path::PathBuf> {
    let name = path.file_name()?.to_str()?;
    let parent = path.parent()?;
    if name == "mod.rs" {
        return Some(parent.to_path_buf());
    }
    let stem = path.file_stem()?.to_str()?;
    Some(parent.join(stem))
}

#[cfg(feature = "syn-frontend")]
impl BuiltinExpansion {
    /// A type written with a `macro_rules!` where a type goes — `Token![#]`.
    ///
    /// The type grammar carries a macro invocation as the spelling it was written
    /// with (`TySrc::Unsupported("the type `Token ! [#]`")`): an item's types are
    /// read before any `macro_rules!` is registered and no pass expanded them, so
    /// rustc expands the arm and this build refused the field by name. `syn` writes
    /// 158 field types this way and they all failed together, because one arm of its
    /// `Token!` definition had a matcher this build would not read.
    ///
    /// The invocation sits at any depth of the type, not only at its head:
    /// [`BuiltinExpansion::expand_one_type`] descends to it.
    ///
    /// It runs **per item inside the walk**, where the item's own scope is current:
    /// a pass over the finished tree resolves a definition written in `mod token;`
    /// and used in `mod attr;` against whatever scope the walk ended in, which is
    /// how the first cut covered the crate root and nothing else.
    ///
    /// A macro this pass cannot expand is left exactly as it was, so the refusal
    /// that names it still fires: a wall that moves is not a wall that fell.
    fn expand_item_field_types(&mut self, item: &mut ItemTree, diags: &mut Diags) {
        match &mut item.data {
            ItemData::Struct(tree) | ItemData::Union(tree) => self.expand_field_types(&mut tree.fields, diags, 0),
            ItemData::Enum(tree) => {
                for variant in &mut tree.variants {
                    self.expand_field_types(&mut variant.fields, diags, 0);
                }
            }
            // A parameter or a return type is the same question: `syn`'s
            // `Token![…]` is written in `ast_struct!`'s `impl` blocks
            // (`fn from(token__x: Token![self])`) as well as in fields.
            ItemData::Fn(tree) => self.expand_fn_types(tree, diags),
            ItemData::Impl(tree) => {
                for method in &mut tree.methods {
                    self.expand_fn_types(method, diags);
                }
            }
            _ => {}
        }
    }

    /// One function's parameter and return types.
    fn expand_fn_types(&mut self, f: &mut FnTree, diags: &mut Diags) {
        for param in &mut f.params {
            self.expand_one_type(&mut param.ty, param.span, diags, 0);
        }
        self.expand_one_type(&mut f.ret, f.name_span, diags, 0);
    }

    /// One written type: the invocation is reached **wherever it sits** in it.
    ///
    /// `syn` writes `Token![…]` a level down as often as at the head —
    /// `Option<(Token![=], Expr)>` for a variant's discriminant, `Punctuated<Field,
    /// Token![,]>` for a struct's fields — so a walk that reads only the type's
    /// head expands a bare `Token![#]` field and refuses every nested one. The
    /// descent below is the positions a type can hold another type in: a generic
    /// argument, a tuple element, an array's element, the pointee of a `&`, a bare
    /// or reference slice, a pointer, a `fn`'s parameters and return, and a
    /// qualified path's self type and trait arguments.
    ///
    /// What this widens is where an invocation is *found*, never what it accepts:
    /// an expansion whose tokens are not a type — a *statement* or an *item* macro
    /// invoked where a type goes — leaves the written type exactly as it was, so
    /// the refusal that names it still fires.
    fn expand_one_type(&mut self, ty: &mut TySrc, span: Span, diags: &mut Diags, depth: usize) {
        if matches!(ty, TySrc::Unsupported(_)) {
            self.expand_written_invocation(ty, span, diags, depth);
            return;
        }
        match ty {
            TySrc::App { args, .. } => {
                for arg in args.iter_mut() {
                    self.expand_one_type(arg, span, diags, depth);
                }
            }
            TySrc::Tuple(elements) => {
                for element in elements.iter_mut() {
                    self.expand_one_type(element, span, diags, depth);
                }
            }
            TySrc::Ref { of, .. } | TySrc::Slice { of, .. } | TySrc::Ptr { of, .. } => {
                self.expand_one_type(of, span, diags, depth);
            }
            TySrc::Array { elem, .. } => self.expand_one_type(elem, span, diags, depth),
            TySrc::Fn { params, ret, .. } => {
                for param in params.iter_mut() {
                    self.expand_one_type(param, span, diags, depth);
                }
                self.expand_one_type(ret, span, diags, depth);
            }
            TySrc::Qualified(q) => {
                self.expand_one_type(&mut q.self_ty, span, diags, depth);
                for arg in q.trait_args.iter_mut() {
                    self.expand_one_type(arg, span, diags, depth);
                }
            }
            _ => {}
        }
    }

    /// A type the grammar carried as a spelling, replaced by what the macro it
    /// names expands to — and then read again, because an expansion may write
    /// another invocation (`Token![,]`'s arm could write `Option<Token![,]>`).
    /// `depth` is the expansion depth the same [`macro_rules::RECURSION_LIMIT`]
    /// bounds for a body, so a type that expands to itself refuses instead of
    /// growing without a bound.
    fn expand_written_invocation(&mut self, ty: &mut TySrc, span: Span, diags: &mut Diags, depth: usize) {
        let TySrc::Unsupported(text) = ty else { return };
        // The grammar carries the refusal's own sentence, `the type `Token ! [#]``,
        // so the type is what the backticks hold.
        let written = match (text.find('`'), text.rfind('`')) {
            (Some(open), Some(close)) if close > open => &text[open + 1..close],
            _ => text.as_str(),
        };
        let Ok(syn::Type::Macro(invocation)) = syn::parse_str::<syn::Type>(written) else { return };
        let Some(name) = invocation.mac.path.segments.last().map(|segment| segment.ident.to_string()) else {
            return;
        };
        let Some(definition) = self.definition(&name, span).cloned() else { return };
        let Some(expanded) = self.expand_tokens(&name, &definition, invocation.mac.tokens.clone(), span, depth, diags) else {
            return;
        };
        let Ok(read_syn) = syn::parse2::<syn::Type>(expanded) else { return };
        let read = ty_src(&read_syn, Some(&self.cfg));
        if !matches!(read, TySrc::Unsupported(_)) {
            *ty = read;
            self.expand_one_type(ty, span, diags, depth + 1);
        }
    }

    /// One field list: every field whose written type is a macro invocation is
    /// replaced by the type its expansion writes.
    fn expand_field_types(&mut self, fields: &mut [FieldTree], diags: &mut Diags, depth: usize) {
        for field in fields.iter_mut() {
            self.expand_one_type(&mut field.ty, field.span, diags, depth);
        }
    }
}

impl Expand for BuiltinExpansion {
    fn expand_file(&mut self, items: &mut Vec<ItemTree>, diags: &mut Diags) {
        // Out of the engine for the walk, which takes `&mut self`, and back after:
        // the root's directory is read once per crate, not per item.
        let root = self.root.take();
        self.register_root_exports(items);
        self.register_module_macros(items, &[]);
        self.register_crate_aliases(items);
        // The crate root is not a module: `include!` and `mod name;` both resolve in
        // its own directory, so the two are the same here.
        self.expand_items(items, diags, 0, root.as_deref(), root.as_deref());
        self.root = root;
    }

    fn expand_impl_items(&mut self, items: &mut [ItemTree], diags: &mut Diags) {
        for item in items.iter_mut() {
            match &mut item.data {
                ItemData::Impl(_) => self.expand_impl_macros(item, diags, 0),
                ItemData::Mod(tree) => {
                    if let Some(nested) = &mut tree.items {
                        self.expand_impl_items(nested, diags);
                    }
                }
                _ => {}
            }
        }
    }


    fn exported_macros(&self) -> Vec<(String, String)> {
        self.exported_bodies.clone()
    }

    fn import_macros(&mut self, krate: &str, macros: &[(String, String)]) {
        let read = macros
            .iter()
            .filter(|(_, body)| !body.is_empty())
            .filter_map(|(name, body)| {
                let tokens: TokenStream = body.parse().ok()?;
                Some(macro_rules::Definition::imported(name, Span::DUMMY, tokens, krate))
            })
            .collect::<Vec<_>>();
        if !read.is_empty() {
            self.foreign.push((krate.to_owned(), read));
        }
    }

    fn import_macro_reexports(&mut self, krate: &str, paths: &[(String, String)]) {
        if !paths.is_empty() {
            self.foreign_macro_reexports.push((krate.to_owned(), paths.to_vec()));
        }
    }

    fn set_scope(&mut self, scope: Option<MacroScope>) {
        self.context = scope;
    }

    fn set_crate_root(&mut self, file: Option<&std::path::Path>) {
        self.root = file.and_then(std::path::Path::parent).map(std::path::Path::to_path_buf);
    }

    fn set_item_dir(&mut self, dir: Option<&std::path::Path>) {
        self.item_dir = dir.map(|dir| std::sync::Arc::new(dir.to_path_buf()));
    }

    fn set_file_base(&mut self, base: Option<u16>) {
        self.file_base = base;
    }

    fn set_file_path(&mut self, file: busty_span::FileId, path: &std::path::Path) {
        self.file_paths.insert(file, path.to_path_buf());
    }

    fn read_files(&mut self) -> Vec<(String, String, Vec<String>)> {
        std::mem::take(&mut self.read_files)
    }

    fn expand_body(&mut self, body: &BodyTree, diags: &mut Diags) -> Option<BodyTree> {
        let mut failed = false;
        let expanded = self.block(body, diags, &mut failed, 0);
        match failed {
            true => None,
            false => Some(expanded),
        }
    }

    fn probe_body(&mut self, body: &BodyTree, diags: &mut Diags) -> Option<BodyTree> {
        let (halted, expanded, tokens, included) = (self.halted, self.expanded, self.expanded_tokens, self.included);
        let out = self.expand_body(body, diags);
        self.halted = halted;
        self.expanded = expanded;
        self.expanded_tokens = tokens;
        self.included = included;
        out
    }
}

/// The x86 CPU features `is_x86_feature_detected!` answers, and the id
/// `busty_cpu_feature` in `std_runtime.c` reads. Both halves are one list in
/// practice because a corpus case runs every one of them beside rustc's own
/// answer on the same machine: a bit attached to the wrong name is a red case,
/// not a `false` nobody notices.
///
/// The bits are Intel's, and the ones that describe a state the *operating
/// system* has to enable (`avx`, `avx2`, `fma`, `f16c`, `avx512f`) are checked
/// together with `XCR0` by the runtime, which is what `std_detect` does too — a
/// CPU that has AVX2 and an OS that saves only the first 128 bits of its state
/// is a machine where executing `vpxor` is a fault, and rustc answers `false`
/// there.
#[cfg(feature = "syn-frontend")]
const CPU_FEATURES: &[(&str, u32)] = &[
    ("sse", 0),
    ("sse2", 1),
    ("sse3", 2),
    ("ssse3", 3),
    ("sse4.1", 4),
    ("sse4.2", 5),
    ("popcnt", 6),
    ("aes", 7),
    ("pclmulqdq", 8),
    ("movbe", 9),
    ("cmpxchg16b", 10),
    ("f16c", 11),
    ("avx", 12),
    ("avx2", 13),
    ("fma", 14),
    ("bmi1", 15),
    ("bmi2", 16),
    ("rdrand", 17),
    ("rdseed", 18),
    ("sha", 19),
    ("adx", 20),
    ("lzcnt", 21),
    ("avx512f", 22),
];

#[cfg(feature = "syn-frontend")]
fn expand_macro(
    path: &[String],
    leading_colon: bool,
    format: Option<&str>,
    first: Option<&ExprTree>,
    args: &[ExprTree],
    tokens: &proc_macro2::TokenStream,
    cfg: &CfgSet,
    from_expansion: bool,
    span: Span,
    dir: Option<&std::path::Path>,
    source_path: Option<&std::path::Path>,
    diags: &mut Diags,
) -> Option<ExprKind> {
    let dotted = path.join("::");
    let refuse = |diags: &mut Diags, message: String| {
        diags.error(busty_diag::Code::UNSUPPORTED, span, message);
    };
    // A format argument that is itself a literal macro — `format!(concat!("{}",
    // stringify!($kind)), n)`, which is how `proc-macro2` writes every
    // suffixed-literal constructor — folds to the same string a literal would
    // have been. The caller only reads a *literal* as a format, so without this
    // fold the invocation is refused for a format "that is not one", when in fact
    // its expansion is one.
    let folded_format: Option<String> = if format.is_none() && !tokens.is_empty() {
        let mut first_argument = proc_macro2::TokenStream::new();
        for tree in tokens.clone() {
            let comma = matches!(&tree, proc_macro2::TokenTree::Punct(punct)
                if punct.as_char() == ',' && punct.spacing() == proc_macro2::Spacing::Alone);
            if comma {
                break;
            }
            first_argument.extend([tree]);
        }
        // Only an *invocation* folds here. A bare literal first argument is the
        // caller's own refusal to make — `println!(1)` is not a format string, and
        // folding it to `"1"` would print the argument instead of refusing it.
        let trees: Vec<proc_macro2::TokenTree> = first_argument.clone().into_iter().collect();
        let invocation = matches!(
            trees.as_slice(),
            [
                proc_macro2::TokenTree::Ident(_),
                proc_macro2::TokenTree::Punct(punct),
                proc_macro2::TokenTree::Group(_)
            ] if punct.as_char() == '!'
        );
        match invocation.then(|| fold_value(&first_argument)) {
            Some(LiteralMacro::Value(value)) => Some(value),
            _ => None,
        }
    } else {
        None
    };
    let folded = folded_format.is_some();
    let format = format.map(str::to_owned).or(folded_format);
    let format = format.as_deref();
    // The folded invocation *is* the format, not one of its arguments: the parser
    // built it as an expression because it was not a literal, so it is dropped
    // here rather than counted as a placeholder's argument.
    let args: &[ExprTree] = if folded && !args.is_empty() { &args[1..] } else { args };
    // `asm!`, and the path a crate reaches it by: `zmij` writes
    // `use core::arch::asm;` and then `asm!("/*{0}*/", inout(reg) p)`. The one
    // shape this build lowers is a template that is a comment over a single
    // `inout(reg)`/`inout(vreg)` place — an optimisation barrier whose block
    // emits nothing and changes nothing, which is a no-op this build may keep.
    // Every other form names the form it met rather than the macro.
    if !leading_colon
        && ((path.len() == 1 && path[0] == "asm")
            || (path.len() == 3
                && (path[0] == "core" || path[0] == "std")
                && path[1] == "arch"
                && path[2] == "asm"))
    {
        return builtin_asm_macro(tokens, span, diags);
    }
    // `cfg!(predicate)` is a `bool` literal, decided before the program runs:
    // rustc's expansion is `true` or `false` in place of the invocation, and a
    // build script that picks a code path from `cfg!(target_pointer_width = "64")`
    // needs that path chosen here rather than at run time. The predicate is read
    // by the same [`cfg_expr`] a `#[cfg]` attribute goes through and decided
    // against the same [`CfgSet`], so an item and an expression cannot disagree
    // about one build.
    //
    // **A predicate this build cannot read is refused, never folded to `false`.**
    // A wrong `false` silently compiles the other arm of the program, and the
    // result is a binary that differs from rustc's without any diagnostic saying
    // so; a refusal names the shape that is missing.
    if !leading_colon && path.len() == 1 && path[0] == "cfg" {
        let read = syn::parse2::<syn::Meta>(tokens.clone())
            .map_err(|err| format!("`cfg!({tokens})` is not a predicate, because {err}"))
            .and_then(|meta| cfg_expr(&meta));
        match read {
            Ok(predicate) => return Some(ExprKind::Bool(cfg.holds(&predicate))),
            Err(reason) => {
                refuse(
                    diags,
                    format!(
                        "`cfg!({tokens})` is a predicate this build cannot evaluate ({reason}): it is refused rather than folded to `false`, because a wrong `false` compiles the other arm of the program"
                    ),
                );
                return None;
            }
        }
    }
    // The compile-time literal macros. `env!` is how a `cargo:rustc-env` value
    // reaches a crate and how `OUT_DIR` reaches an `include!`, and `concat!` is
    // the only way those two are written together; both are folded to a string
    // literal here, before any expression exists.
    if !leading_colon && path.len() == 1 && matches!(path[0].as_str(), "env" | "concat" | "option_env") {
        match literal_macro(&path[0], tokens) {
            LiteralMacro::Value(value) => return Some(ExprKind::Str(value)),
            LiteralMacro::Missing(variable) => {
                refuse(diags, format!("`env!(\"{variable}\")` names an environment variable this build does not have"));
                return None;
            }
            LiteralMacro::NotLiteral => {
                // `option_env!` is not a literal shape here, whatever its
                // argument: saying "not a literal" would blame the wrong thing.
                match path[0].as_str() {
                    "option_env" => refuse(
                        diags,
                        "`option_env!` is not implemented in this build: the prelude has no `Option` at a compile-time fold".to_owned(),
                    ),
                    name => refuse(
                        diags,
                        format!("`{name}!` is only expanded here when every argument is a string literal or another of `env!`/`concat!`"),
                    ),
                }
                return None;
            }
        }
    }
    // `include_str!`/`include_bytes!` read a file at compile time and fold it to a
    // value: the text as a `&str`, or the bytes as a `&[u8; N]` whose length is the
    // file's exactly. The path is the same compile-time string `include!` takes,
    // resolved beside the file that writes the invocation, as rustc reads it.
    if !leading_colon && path.len() == 1 && matches!(path[0].as_str(), "include_str" | "include_bytes") {
        let which = path[0].as_str();
        let path_str = match fold_value(tokens) {
            LiteralMacro::Value(value) => value,
            LiteralMacro::Missing(variable) => {
                refuse(diags, format!("`{which}!` names the environment variable `{variable}`, and this build does not have it"));
                return None;
            }
            LiteralMacro::NotLiteral => {
                refuse(
                    diags,
                    format!(
                        "`{which}!({})`: this build folds a path that is a string literal or a `concat!` of literals and `env!`s, because the file is read at compile time",
                        one_line(&tokens.to_string())
                    ),
                );
                return None;
            }
        };
        let target = match dir {
            Some(dir) => dir.join(&path_str),
            None => match resolve_include(&path_str, None) {
                Ok(resolved) => resolved,
                Err(reason) => {
                    refuse(diags, reason);
                    return None;
                }
            },
        };
        let bytes = match std::fs::read(&target) {
            Ok(bytes) => bytes,
            Err(error) => {
                refuse(diags, format!("couldn't read `{path_str}`: {error}"));
                return None;
            }
        };
        return if which == "include_bytes" {
            Some(ExprKind::ByteStr(bytes))
        } else {
            match String::from_utf8(bytes) {
                Ok(text) => Some(ExprKind::Str(text)),
                Err(_) => {
                    refuse(diags, format!("`include_str!(\"{path_str}\")` reads {}, which is not valid UTF-8", target.display()));
                    None
                }
            }
        };
    }
    // `stringify!` writes its argument tokens back as a string literal, before any
    // expression exists. `serde` writes `stringify!($primitive)` and
    // `stringify!($name)` this way; the tokens are JS-adjacent-printed by the same
    // joint/spacing rule rustc's `stringify!` uses.
    let stringify_name = match path {
        [name] if name == "stringify" => true,
        [root, name] if (root == "std" || root == "core") && name == "stringify" => true,
        _ => false,
    };
    if stringify_name {
        return Some(ExprKind::Str(stringify_text(tokens)));
    }
    // `ptr::addr_of!(place)` / `addr_of_mut!(place)`: the address of a place as a
    // raw pointer of its own pointee. rustc declares both in `core::ptr` and
    // re-exports them at `std::ptr`, and a crate reaches them by any of those
    // paths or bare through a `use`. The fold is the place and nothing else: the
    // checker reads it as the address the `&` walk would form, typed as the
    // pointer instead of the reference, which is the reason the macro exists (a
    // place that may be unaligned or uninitialised still has an address, and a
    // reference may not be formed to it).
    // Only the qualified spellings: the macro's name is not in the prelude, so a
    // bare `addr_of!` is a name rustc cannot resolve and this build must not
    // either. (`use core::ptr::addr_of;` is still refused — a macro name is not
    // an item this build's imports carry — so the bare form buys nothing until
    // that exists.)
    let addr_of = match path {
        [head, name] if head == "ptr" && (name == "addr_of" || name == "addr_of_mut") => Some(name.as_str()),
        [root, module, name] if (root == "core" || root == "std") && module == "ptr" && (name == "addr_of" || name == "addr_of_mut") => {
            Some(name.as_str())
        }
        _ => None,
    };
    if let Some(name) = addr_of {
        let mutable = name == "addr_of_mut";
        let [operand] = args else {
            refuse(diags, format!("`{dotted}!` takes exactly one place, and {} were given", args.len()));
            return None;
        };
        if format.is_some() {
            refuse(diags, format!("`{dotted}!` takes a place, and a string literal is not one"));
            return None;
        }
        return Some(ExprKind::AddrOfRaw { mutable, inner: Box::new(operand.clone()) });
    }
    // `is_x86_feature_detected!("avx2")` asks the machine the program *runs* on
    // which CPU features it has, so the answer is not a fact about this build. rustc
    // answers it with a call and not a constant — it expands the macro to
    // `::std_detect::detect::__is_feature_detected::avx2()`, a routine in the
    // standard library that runs `cpuid` once per process — and this build answers
    // it the same way: `__busty_cpu_feature(<id>)` is one `cpuid` in the C runtime
    // every binary already links, so the answer belongs to the running machine and
    // not to whichever host compiled the crate. The feature is read here because it
    // picks the id; a name this runtime does not answer is refused by name rather
    // than folded to `false`, which would print a different program.
    if path.last().map(String::as_str) == Some("is_x86_feature_detected") {
        let Some(feature) = format else {
            refuse(diags, format!("`{dotted}!` takes one CPU feature name as a string literal, and this call does not have one"));
            return None;
        };
        let Some(id) = CPU_FEATURES.iter().find_map(|(name, id)| (*name == feature).then_some(*id)) else {
            let names = CPU_FEATURES.iter().map(|(name, _)| format!("`{name}`")).collect::<Vec<_>>().join(", ");
            refuse(
                diags,
                format!("`{dotted}!` names the CPU feature `{feature}`, which this build's run-time detection has no `cpuid` bit for: it answers {names}. Refused rather than folded to `false`, which would build a different program from the one rustc builds"),
            );
            return None;
        };
        return Some(ExprKind::Call(Box::new(CallExpr {
            callee: vec!["core".to_owned(), "arch".to_owned(), "x86_64".to_owned(), "__busty_cpu_feature".to_owned()],
            callee_span: span,
            type_args: Vec::new(),
            args: vec![ExprTree { span, kind: ExprKind::Int { value: IntValue::from_i128(i128::from(id)), suffix: Some(IntTy::U32) } }],
        })));
    }
    // The aarch64 sibling asks about a CPU this backend does not emit for: rustc on
    // an x86_64 target has no such macro at all, so there is no routine to call and
    // the query is refused by name.
    if path.last().map(String::as_str) == Some("is_aarch64_feature_detected") {
        refuse(diags, format!("`{dotted}!` asks about an aarch64 CPU, and this compiler targets x86_64: rustc has no such macro for an x86_64 crate, and this build has no aarch64 run-time detection to call"));
        return None;
    }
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
    // A one-segment name that reaches here is not a path this build declines to
    // read: nothing is in scope for it, and a `macro_rules!` written in a body is
    // one thing this build does not register.
    let refuse_unknown = |diags: &mut Diags| {
        refuse(
            diags,
            format!("`{dotted}!` is not defined where this build can see it: a `macro_rules!` written inside a body is not registered here"),
        );
    };
    // `line!()`: the line its own invocation sits on, which is the position the
    // span already carries — rustc answers a `u32` and a program that prints it
    // compares the number. The file is read here rather than indexed: a line table
    // for every crate file is resident bytes the peak would carry for one rare
    // invocation, and the file is the one the compiler has just read.
    if name == "line" && args.is_empty() && format.is_none() {
        let Some(path) = source_path.map(std::path::Path::to_path_buf) else {
            refuse(diags, "`line!` in a file this build did not read from disk (a spliced fragment), where its own position is not a number the program would see under rustc".to_owned());
            return None;
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            refuse(diags, format!("`line!` whose file `{}` could not be read back", path.display()));
            return None;
        };
        let at = (span.lo as usize).min(text.len());
        let line = text.as_bytes()[..at].iter().filter(|byte| **byte == b'\n').count() as i128 + 1;
        return Some(ExprKind::Int { value: IntValue::from_i128(line), suffix: Some(IntTy::U32) });
    }
    // Where each macro writes. `panic!` writes to stderr and then exits 101, the
    // status rustc's panic leaves behind; the newline is the one `println!`,
    // `writeln!`, `eprintln!` and `panic!` carry and the others do not.
    let (target, newline) = match name {
        "print" => (FmtTarget::Stdout, false),
        "println" => (FmtTarget::Stdout, true),
        "eprint" => (FmtTarget::Stderr, false),
        "eprintln" => (FmtTarget::Stderr, true),
        "format" => (FmtTarget::Buffer, false),
        // `format_args!` is `format!`'s text wrapped in the type every `write!`
        // and `Display` impl carries: the buffer is taken exactly as `format!` takes
        // it, and the target differs only in the value that is built from it. The
        // formatting is eager here, and the value owns its text — the corpus README
        // names both.
        "format_args" => (FmtTarget::Args, false),
        "panic" => (FmtTarget::Panic, true),
        "write" | "writeln" => {
            let Some(writer) = first else {
                refuse(diags, format!("`{name}!` needs a writer as its first argument, and this call does not have one that is an expression"));
                return None;
            };
            (FmtTarget::Writer(Box::new(writer.clone())), name == "writeln")
        }
        _ => {
            refuse_unknown(diags);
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
    // `println!()` and `eprintln!()` write one newline and nothing else. rustc
    // accepts both with no arguments at all — `println!()` is a program it runs and
    // prints `"\n"` for — and the empty format is exactly what the newline below
    // already appends, so the only thing missing was a reading of "no format" as a
    // refusal. `print!()`, `eprint!()` and `format!()` are refused by rustc on
    // arity (`requires at least a format string argument`), so they keep the
    // refusal, and so does a bare `println!(value)` with no literal.
    let format = match format {
        Some(format) => format,
        None if args.is_empty() && matches!(name, "println" | "eprintln") => "",
        None => {
            refuse(
                diags,
                format!("`{name}!` needs a string literal as its format argument in this build, so a call whose format is not one is not expanded"),
            );
            return None;
        }
    };
    // `puts`/`printf` stop at a NUL, so a format carrying one would print a prefix
    // and drop the rest: the object holds the bytes and the program is still wrong.
    if format.contains('\0') {
        refuse(diags, format!("`{name}!` of a literal containing a NUL byte is not implemented in this build"));
        return None;
    }
    let (mut pieces, specs) = match format_pieces(format, args, name, from_expansion, span, diags) {
        Some(pieces) => pieces,
        None => return None,
    };
    if newline {
        pieces.push(FmtPiece::Lit("\n".to_owned()));
    }
    Some(ExprKind::Fmt(Box::new(FmtExpr { target, pieces, specs })))
}

/// What a compile-time literal macro folded to.
#[cfg(feature = "syn-frontend")]
#[derive(Debug)]
enum LiteralMacro {
    Value(String),
    Missing(String),
    NotLiteral,
}

/// Print tokens the way `stringify!` does: a space between a mark and what follows
/// unless the mark is joined to it, and a group's own delimiters hugging its
/// contents.
///
/// An identifier or a literal prints exactly as rustc prints it, which is what real
/// crates stringify (`serde` writes `stringify!($primitive)`/`stringify!($name)`).
/// A multi-mark operator is spaced a little differently than rustc's own printer
/// (`a::b` reads `a :: b` here): the printer joins by adjacency, and rustc's
/// `stringify!` also knows which marks bind tight. It is a known difference for
/// compound-token arguments, not for the identifiers and literals that reach it.
#[cfg(feature = "syn-frontend")]
fn stringify_text(tokens: &proc_macro2::TokenStream) -> String {
    use proc_macro2::{Delimiter, Spacing, TokenTree};
    fn render(tokens: proc_macro2::TokenStream, out: &mut String) {
        let list: Vec<TokenTree> = tokens.into_iter().collect();
        for (at, tree) in list.iter().enumerate() {
            if at > 0 {
                let joined = matches!(list.get(at - 1), Some(TokenTree::Punct(p)) if p.spacing() == Spacing::Joint);
                if !joined {
                    out.push(' ');
                }
            }
            match tree {
                TokenTree::Group(group) => {
                    let (open, close) = match group.delimiter() {
                        Delimiter::Parenthesis => ("(", ")"),
                        Delimiter::Bracket => ("[", "]"),
                        Delimiter::Brace => ("{", "}"),
                        Delimiter::None => ("", ""),
                    };
                    out.push_str(open);
                    render(group.stream(), out);
                    out.push_str(close);
                }
                other => out.push_str(&other.to_string()),
            }
        }
    }
    let mut out = String::new();
    render(tokens.clone(), &mut out);
    out
}

/// Fold `env!`, `option_env!` and `concat!` over their tokens.
///
/// These three exist so a build script's output can reach the crate: cargo turns
/// `cargo:rustc-env=K=V` into an environment variable on the compiler process and
/// `OUT_DIR` is the same channel, so `env!("K")` is the only way either is read.
/// A variable that is not set is rustc's `E0425` shape — the macro names the
/// variable — and anything but a literal argument is refused rather than guessed.
#[cfg(feature = "syn-frontend")]
fn literal_macro(name: &str, tokens: &proc_macro2::TokenStream) -> LiteralMacro {
    match name {
        "env" => match syn::parse2::<syn::LitStr>(tokens.clone()) {
            Ok(variable) => match std::env::var(variable.value()) {
                Ok(value) => LiteralMacro::Value(value),
                Err(_) => LiteralMacro::Missing(variable.value()),
            },
            Err(_) => LiteralMacro::NotLiteral,
        },
        // `option_env!` is `None` at compile time or `Some("…")`, and `Option`
        // here is the prelude's type rather than a literal: refused by name
        // instead of folded to a shape the expression layer cannot build.
        "option_env" => LiteralMacro::NotLiteral,
        "concat" => {
            let mut out = String::new();
            let mut segment = proc_macro2::TokenStream::new();
            let tokens: Vec<proc_macro2::TokenTree> = tokens.clone().into_iter().collect();
            for (at, token) in tokens.iter().enumerate() {
                let comma = matches!(token, proc_macro2::TokenTree::Punct(punct) if punct.as_char() == ',' && punct.spacing() == proc_macro2::Spacing::Alone);
                if comma || at + 1 == tokens.len() {
                    if !comma {
                        segment.extend([token.clone()]);
                    }
                    // A trailing comma is legal (`concat!("a",)`) and adds nothing.
                    if segment.is_empty() {
                        continue;
                    }
                    match fold_value(&segment) {
                        LiteralMacro::Value(value) => out.push_str(&value),
                        LiteralMacro::Missing(variable) => return LiteralMacro::Missing(variable),
                        LiteralMacro::NotLiteral => return LiteralMacro::NotLiteral,
                    }
                    segment = proc_macro2::TokenStream::new();
                } else {
                    segment.extend([token.clone()]);
                }
            }
            LiteralMacro::Value(out)
        }
        _ => LiteralMacro::NotLiteral,
    }
}

/// One macro argument as a compile-time string: a string literal, or a nested
/// `env!`/`concat!`. A missing variable is carried up so the diagnostic names it,
/// however deep inside a `concat!` it sits.
#[cfg(feature = "syn-frontend")]
fn fold_value(tokens: &proc_macro2::TokenStream) -> LiteralMacro {
    let trees: Vec<proc_macro2::TokenTree> = tokens.clone().into_iter().collect();
    match trees.as_slice() {
        [proc_macro2::TokenTree::Literal(literal)] => {
            let parsed = match syn::parse2::<syn::Lit>(proc_macro2::TokenTree::Literal(literal.clone()).into()) {
                Ok(parsed) => parsed,
                Err(_) => return LiteralMacro::NotLiteral,
            };
            match parsed {
                syn::Lit::Str(text) => LiteralMacro::Value(text.value()),
                syn::Lit::Int(int) => match int.base10_digits().parse() {
                    Ok(text) => LiteralMacro::Value(text),
                    Err(_) => LiteralMacro::NotLiteral,
                },
                syn::Lit::Float(float) => LiteralMacro::Value(float.base10_digits().to_owned()),
                syn::Lit::Bool(boolean) => LiteralMacro::Value(boolean.value.to_string()),
                syn::Lit::Char(character) => LiteralMacro::Value(character.value().to_string()),
                _ => LiteralMacro::NotLiteral,
            }
        }
        [proc_macro2::TokenTree::Ident(name), proc_macro2::TokenTree::Punct(punct), proc_macro2::TokenTree::Group(group)]
            if punct.as_char() == '!' && group.delimiter() == proc_macro2::Delimiter::Parenthesis =>
        {
            match name.to_string().as_str() {
                "env" => match syn::parse2::<syn::LitStr>(group.stream()) {
                    Ok(variable) => match std::env::var(variable.value()) {
                        Ok(value) => LiteralMacro::Value(value),
                        Err(_) => LiteralMacro::Missing(variable.value()),
                    },
                    Err(_) => LiteralMacro::NotLiteral,
                },
                "concat" => literal_macro("concat", &group.stream()),
                // `concat!("{}", stringify!($kind))` is how `proc-macro2` builds
                // every suffixed-literal constructor: `stringify!` prints its
                // tokens and the result is a string literal like any other, so it
                // folds here rather than leaving `concat!` unexpanded and the
                // `format!` around it with no literal to read.
                "stringify" => LiteralMacro::Value(stringify_text(&group.stream())),
                _ => LiteralMacro::NotLiteral,
            }
        }
        _ => LiteralMacro::NotLiteral,
    }
}

/// Which file an `include!` names.
///
/// An absolute path is used as written, and that is the shape a cargo build
/// produces: `OUT_DIR` is absolute, so `include!(concat!(env!("OUT_DIR"),
/// "/generated.rs"))` needs no search at all.
///
/// rustc resolves a *relative* path against the directory of the file that writes
/// the invocation and nothing else — a file beside the including file is the only
/// file a relative path names. `dir` is that directory, and the walk knows it for
/// every file it did not itself read: a `mod name;` the driver loaded records the
/// file it came from, and the file a splice read is the one the walk descends
/// into. Resolution there is therefore exact, with no search and no fallback.
///
/// The crate root is named through `set_crate_root`, because the parse boundary
/// hands the expander its text (`FileId` and `&str`) and not its path, so a
/// relative `include!` written in `[lib] path = "other/lib.rs"` resolves beside
/// that file exactly as one in `src/lib.rs` does. An engine that was never told
/// the file — a unit test's, `BuiltinExpansion::default()` — falls back to
/// looking beside the two places a cargo build keeps a crate's sources: the
/// package root (`CARGO_MANIFEST_DIR`, which cargo sets for the crate being
/// compiled) with its `src/` directory, then the working directory with its
/// `src/`. Exactly one file has to match: more than one is a choice this build
/// cannot make, so it is refused by name rather than resolved from a guess. The
/// fallback never applies to a file whose directory the walk knows, and a driver
/// always names the root, so it is the shape a caller without paths gets.
/// The directory a spliced file's own relative paths resolve in: the included
/// file's parent, or the current directory when the path carries none.
#[cfg(feature = "syn-frontend")]
fn included_dir(path: &std::path::Path) -> &std::path::Path {
    path.parent().filter(|dir| !dir.as_os_str().is_empty()).unwrap_or(std::path::Path::new("."))
}


#[cfg(feature = "syn-frontend")]
fn resolve_include(path: &str, dir: Option<&std::path::Path>) -> Result<std::path::PathBuf, String> {
    let written = std::path::Path::new(path);
    if written.is_absolute() {
        return match written.is_file() {
            true => Ok(written.to_path_buf()),
            false => Err(format!("`include!(\"{path}\")` names a file that does not exist at {}", written.display())),
        };
    }
    if let Some(dir) = dir {
        let beside = dir.join(written);
        return match beside.is_file() {
            true => Ok(beside),
            false => Err(format!(
                "`include!(\"{path}\")` names a relative path, and rustc reads one beside the file that writes the invocation: {} is not a file",
                beside.display()
            )),
        };
    }
    let mut roots: Vec<std::path::PathBuf> = Vec::new();
    if let Some(manifest) = std::env::var_os("CARGO_MANIFEST_DIR") {
        roots.push(std::path::PathBuf::from(manifest));
    }
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd);
    }
    let mut found = include_beside(&roots, written);
    match found.len() {
        0 => Err(format!(
            "`include!(\"{path}\")` names a relative path, and this build looks for one beside `CARGO_MANIFEST_DIR`, its `src/` directory, the working directory and its `src/` directory, and no file is at any of them"
        )),
        1 => Ok(found.remove(0)),
        _ => {
            let places: Vec<String> = found.iter().map(|place| place.display().to_string()).collect();
            Err(format!("`include!(\"{path}\")` matches {} files ({}), and a relative path has to name one", found.len(), places.join(", ")))
        }
    }
}

/// The files a relative `include!` path names under `roots`: each root itself and
/// its `src/` directory, canonicalised so one file reached two ways is counted
/// once.
#[cfg(feature = "syn-frontend")]
fn include_beside(roots: &[std::path::PathBuf], written: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut found: Vec<std::path::PathBuf> = Vec::new();
    for root in roots {
        for candidate in [root.join(written), root.join("src").join(written)] {
            if candidate.is_file() {
                let canonical = candidate.canonicalize().unwrap_or(candidate);
                if !found.contains(&canonical) {
                    found.push(canonical);
                }
            }
        }
    }
    found
}

/// Split a format string into literal text, the arguments its placeholders name,
/// and the spec each placeholder wrote. A brace is literal only when doubled
/// (`{{`/`}}`); a spec this build cannot print is refused by name rather than
/// printed wrong.
#[cfg(feature = "syn-frontend")]
fn format_pieces(
    format: &str,
    args: &[ExprTree],
    macro_name: &str,
    from_expansion: bool,
    span: Span,
    diags: &mut Diags,
) -> Option<(Vec<FmtPiece>, Vec<FmtSpec>)> {
    let refuse = |diags: &mut Diags, message: String| {
        diags.error(busty_diag::Code::UNSUPPORTED, span, message);
    };
    let mut pieces = Vec::new();
    let mut specs = Vec::new();
    let mut text = String::new();
    let mut used = 0usize;
    // `format!` arguments can be named (`format!("{note}", note = value)`). The
    // assignment is not a positional value: it binds the placeholder of that name.
    let mut positional: Vec<ExprTree> = Vec::new();
    let mut named_args: Vec<(String, ExprTree)> = Vec::new();
    for arg in args {
        if let ExprKind::Assign(payload) = &arg.kind {
            if payload.compound.is_none() && payload.place.derefs == 0 && payload.place.fields.is_empty() {
                named_args.push((payload.place.base.clone(), (*payload.value).clone()));
                continue;
            }
        }
        positional.push(arg.clone());
    }
    let mut used_named: Vec<String> = Vec::new();
    let mut used_explicit: std::collections::HashSet<usize> = std::collections::HashSet::new();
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
                let placeholder: String = chars[index + 1..end].iter().collect();
                // A placeholder's text cannot hold a `{`: the scan above ends it at
                // the first `}`, so a `{` here is a fill character no spec can use
                // and no brace this build can read.
                if placeholder.contains('{') {
                    refuse(
                        diags,
                        format!("`{macro_name}!` has a `{{` inside the placeholder `{{{placeholder}}}`: a placeholder ends at its `}}`, so a fill character cannot be a brace"),
                    );
                    return None;
                }
                // A placeholder is either positional (`{}`, `{:?}`) or it names
                // a value itself (`{key}`, `{key:?}`), which is rustc's inline
                // format argument: the name is an expression of its own and takes
                // no slot in the argument list. What stands after the colon is the
                // spec — the flags, counts and type character this build now reads.
                let (name, written) = match placeholder.split_once(':') {
                    None => (placeholder.as_str(), None),
                    Some((name, rest)) => (name, Some(rest)),
                };
                let named = match name.is_empty() {
                    true => None,
                    false => Some(name),
                };
                let spec = match written {
                    None => FmtSpec::default(),
                    Some(text) => match parse_format_spec(text) {
                        Ok(spec) => spec,
                        Err(reason) => {
                            refuse(
                                diags,
                                format!("`{macro_name}!` has an invalid format spec in `{{{placeholder}}}`: {reason}"),
                            );
                            return None;
                        }
                    },
                };
                let expr = match named {
                    Some(name) if !name.is_empty() && name.chars().all(|c| c.is_ascii_digit()) => {
                        let Some(slot) = name.parse::<usize>().ok() else {
                            refuse(diags, format!("`{macro_name}!` has an invalid positional index `{{{name}}}`"));
                            return None;
                        };
                        let Some(expr) = positional.get(slot) else {
                            refuse(
                                diags,
                                format!(
                                    "`{macro_name}!` names positional argument `{{{slot}}}`, but only {} argument{} supplied",
                                    positional.len(),
                                    if positional.len() == 1 { " was" } else { "s were" }
                                ),
                            );
                            return None;
                        };
                        used_explicit.insert(slot);
                        expr.clone()
                    }
                    Some(name) if named_args.iter().any(|(arg_name, _)| arg_name == name) => {
                        used_named.push(name.to_owned());
                        named_args
                            .iter()
                            .find(|(arg_name, _)| arg_name == name)
                            .map(|(_, value)| value.clone())
                            .expect("the named argument is present")
                    }
                    Some(name) => {
                        // The spec is classified first, so a shape this build does
                        // not read at all (`{a.b}`) is answered as that, whichever
                        // side wrote the string.
                        if !is_inline_arg(name) {
                            refuse(
                                diags,
                                format!(
                                    "`{macro_name}!` with the placeholder `{{{name}}}`: a format string here has `{{}}`, `{{:?}}`, `{{name}}` and `{{name:?}}`, where a name is one identifier"
                                ),
                            );
                            return None;
                        }
                        if from_expansion {
                            // rustc resolves a name written in a transcriber in
                            // the macro's own syntax context, where a caller's
                            // local is not visible; this build has no contexts, so
                            // the name is unresolved rather than the caller's.
                            diags.error(
                                busty_diag::Code::NAME_NOT_FOUND,
                                span,
                                format!("cannot find value `{name}` in this scope"),
                            );
                            return None;
                        }
                        ExprTree {
                            span,
                            kind: ExprKind::Path(Box::new(PathExpr { segments: vec![name.to_owned()], type_args: Vec::new(), span, qualifier_type_args: Vec::new() })),
                        }
                    }
                    None => {
                        let Some(expr) = positional.get(used) else {
                            refuse(
                                diags,
                                format!(
                                    "`{macro_name}!` has more format placeholders than the {n} argument{s} it was given",
                                    n = positional.len(),
                                    s = if positional.len() == 1 { "" } else { "s" }
                                ),
                            );
                            return None;
                        };
                        used += 1;
                        expr.clone()
                    }
                };
                // A spec the parser understands is carried on the tree whatever it
                // asks for: whether it can be printed, and whether the value's type
                // has the trait it names, is the checker's question — a parser that
                // answered it would be deciding types it does not know.
                if !text.is_empty() {
                    pieces.push(FmtPiece::Lit(std::mem::take(&mut text)));
                }
                pieces.push(FmtPiece::Arg { expr, debug: spec.debug });
                specs.push(spec);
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
    let all_positional_used = if used_explicit.is_empty() {
        used == positional.len()
    } else {
        (0..positional.len()).all(|slot| slot < used || used_explicit.contains(&slot))
    };
    if !all_positional_used {
        // Only positional placeholders take a slot; an inline `{name}` takes none,
        // so the count is named as positional rather than as every placeholder.
        refuse(
            diags,
            format!(
                "`{macro_name}!` takes {used} positional format placeholder{} but {} argument{} {} supplied in this build",
                if used == 1 { "" } else { "s" },
                positional.len(),
                if positional.len() == 1 { "" } else { "s" },
                if positional.len() == 1 { "was" } else { "were" }
            ),
        );
        return None;
    }
    if let Some((name, _)) = named_args.iter().find(|(name, _)| !used_named.iter().any(|used| used == name)) {
        refuse(diags, format!("`{macro_name}!` has an unused named format argument `{name}`"));
        return None;
    }
    Some((pieces, specs))
}

/// One placeholder's spec text — what stands between the `:` and the `}` —
/// parsed into the record the runtime's leaves read.
///
/// The grammar is `rustc`'s, and the mapping onto the record is the one the
/// kernel was verified against (`handoffs/TBE-318/review/gen.py`'s `parse_spec`):
///
/// ```text
/// [[fill]align][sign]['#']['0'][width]['.' precision][type]
/// ```
///
/// `Err` is the reason the text is not a spec, phrased to follow the words
/// `invalid format spec`: the caller names the macro and the placeholder around it.
#[cfg(feature = "syn-frontend")]
fn parse_format_spec(spec: &str) -> Result<FmtSpec, String> {
    const SHAPE: &str = "a format spec is `[[fill]align][sign]['#']['0'][width]['.'precision][type]`";
    // `rustc` ignores a spec's trailing spaces: `{:5 }`, `{:? }` and `{:#x }` are
    // `{:5}`, `{:?}` and `{:#x}`, and a spec of nothing but spaces (`{: }`) is the
    // empty spec, printing the value as `{}` does. Trimming is what makes those
    // the same spec here.
    let chars: Vec<char> = spec.trim_end().chars().collect();
    let mut parsed = FmtSpec::default();
    let mut at = 0usize;
    // A fill character stands only beside an alignment: in `{:*<8}` the `*` pads
    // and the `<` places it. Without an alignment the leading character is a flag
    // or a count, so a lone `*` is not a spec at all.
    if let (Some(&fill), Some(&mark)) = (chars.first(), chars.get(1)) {
        if let Some(align) = align_of(mark) {
            parsed.fill = fill_byte(fill)?;
            parsed.align = align;
            at = 2;
        }
    }
    if at == 0 {
        if let Some(align) = chars.first().copied().and_then(align_of) {
            parsed.align = align;
            at = 1;
        }
    }
    // A space is a fill character, and a fill stands only beside an alignment
    // (`{: >5}` took that branch above). `rustc` has no space sign: `{: }` is the
    // empty spec once its trailing space is trimmed, and `{: 5}`, `{: +}`, `{:  x}`
    // and `{: #5}` are not specs at all — measured on rustc 1.99, all four refuse
    // with `` expected `}`, found … ``.
    if at == 0 && chars.first() == Some(&' ') {
        return Err("a space is a fill character, and a fill needs an alignment after it: `{: }` names nothing, and a space before anything else is not a spec".to_owned());
    }
    match chars.get(at) {
        Some('+') => {
            parsed.sign = FmtSign::Plus;
            at += 1;
        }
        // `rustc` reads `-` as a sign and writes nothing for it: a negative
        // value's own `-` is there either way, and a positive one takes none.
        Some('-') => at += 1,
        _ => {}
    }
    if chars.get(at) == Some(&'#') {
        parsed.alt = true;
        at += 1;
    }
    if chars.get(at) == Some(&'0') {
        parsed.zero = true;
        at += 1;
    }
    let (width, next) = count(&chars, at, "width")?;
    parsed.width = width;
    at = next;
    if chars.get(at) == Some(&'.') {
        let (precision, next) = count(&chars, at + 1, "precision")?;
        parsed.precision = precision;
        at = next;
    }
    let written: String = chars[at..].iter().collect();
    parsed.kind = match written.as_str() {
        "" => FmtKind::Display,
        "?" => FmtKind::Debug,
        "x" | "x?" => FmtKind::LowerHex,
        "X" | "X?" => FmtKind::UpperHex,
        "o" => FmtKind::Octal,
        "b" => FmtKind::Binary,
        "e" => FmtKind::LowerExp,
        "E" => FmtKind::UpperExp,
        other => {
            let first = match other.chars().next() {
                Some(first) => first,
                None => ' ',
            };
            return Err(match first {
                '.' => format!("the precision is named twice, and {SHAPE}"),
                '<' | '>' | '^' => format!("`{first}` is a second alignment, and {SHAPE}"),
                '+' | '#' => format!("`{first}` is a flag after the width, and {SHAPE}"),
                'p' => "the pointer type `p` is not implemented in this build".to_owned(),
                _ => format!("`{other}` is not a format type: a placeholder's type is `?`, `x`, `X`, `o`, `b`, `e`, `E` or none"),
            });
        }
    };
    match parsed.kind {
        FmtKind::Display => {}
        FmtKind::Debug => parsed.debug = true,
        FmtKind::LowerHex => {
            parsed.radix = 16;
            parsed.debug = written.ends_with('?');
        }
        FmtKind::UpperHex => {
            parsed.radix = 16;
            parsed.upper = true;
            parsed.debug = written.ends_with('?');
        }
        FmtKind::Octal => parsed.radix = 8,
        FmtKind::Binary => parsed.radix = 2,
        FmtKind::LowerExp => parsed.exp = true,
        FmtKind::UpperExp => {
            parsed.exp = true;
            parsed.upper = true;
        }
    }
    Ok(parsed)
}

/// A width or precision count: its digits, or `-1` when none stands there. `n$`
/// takes the count from an argument, which a record laid in rodata cannot hold,
/// so it is refused by name; a count past 65535 is one `rustc` refuses too.
#[cfg(feature = "syn-frontend")]
fn count(chars: &[char], at: usize, what: &str) -> Result<(i32, usize), String> {
    let mut end = at;
    while end < chars.len() && chars[end].is_ascii_digit() {
        end += 1;
    }
    let written: String = chars[at..end].iter().collect();
    if chars.get(end) == Some(&'$') {
        return Err(format!(
            "the {what} `{written}$` takes its count from an argument, which this build does not implement: a {what} is digits"
        ));
    }
    if written.is_empty() {
        return Ok((-1, at));
    }
    match written.parse::<u32>() {
        Ok(value) if value <= u32::from(u16::MAX) => Ok((value as i32, end)),
        _ => Err(format!("the {what} `{written}` does not fit the 65535 `rustc` reads a {what} in")),
    }
}

/// The alignment a spec's `<`/`>`/`^` names, if that is what `mark` is.
#[cfg(feature = "syn-frontend")]
fn align_of(mark: char) -> Option<FmtAlign> {
    match mark {
        '<' => Some(FmtAlign::Left),
        '>' => Some(FmtAlign::Right),
        '^' => Some(FmtAlign::Center),
        _ => None,
    }
}

/// The pad byte a fill character names. The record's `fill` is one byte because
/// the runtime pads with `memset`, so a character wider than one is refused rather
/// than truncated to its first byte.
#[cfg(feature = "syn-frontend")]
fn fill_byte(fill: char) -> Result<u8, String> {
    match fill {
        '{' | '}' => Err(format!("`{fill}` cannot be a fill character: a placeholder ends at its `}}`")),
        fill if fill.is_ascii() => Ok(fill as u8),
        fill => Err(format!("the fill character `{fill}` is not one byte, and this build pads with one byte")),
    }
}

/// Whether an inline format argument is a name this build can read: one
/// identifier. rustc allows a name and nothing more — `{a.b}` is not a format
/// argument — so anything else is refused by name rather than parsed as a path.
#[cfg(feature = "syn-frontend")]
fn is_inline_arg(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) if first == '_' || first.is_alphabetic() => {}
        _ => return false,
    }
    chars.all(|c| c == '_' || c.is_alphanumeric())
}

/// The macros the prelude defines besides `println!`.
///
/// A crate from crates.io reaches for these in its first hundred lines — `itoa`
/// opens with `debug_assert_eq!` — and a `macro_rules!` written inside a body is
/// not visible here, so they have to be built in. Each is expanded from its own
/// tokens: `matches!` takes a *pattern*, and a pattern is not an expression, so it
/// cannot go through the parsed argument list the way `println!` does.
#[cfg(feature = "syn-frontend")]
/// The macros std puts in every scope: the [`PRELUDE_MACROS`] above the
/// formatter's, and the fmt macros `expand_macro` answers by name. A user's
/// `macro_rules!` of one of these names shadows it only where the definition
/// is in scope (the lookup that runs first); everywhere else the builtin is
/// still the macro in scope, so a same-named definition in another file or
/// module must not turn the builtin's call sites into refusals.
fn is_std_prelude_macro(name: &str) -> bool {
    PRELUDE_MACROS.contains(&name) || FMT_MACROS.contains(&name)
}

/// Every name this build expands as a builtin macro, whether or not it is also in
/// the prelude: the two lists above, plus the compile-time ones `expand_macro`
/// folds before any expression exists.
///
/// Resolution reads this to accept a `use` that names one — `use alloc::format;`,
/// `use core::{concat, stringify};` — because expansion answers the invocation by
/// its one-segment name and the import binds no item. One list, read by both
/// sides, is what keeps such an import from promising a macro this build does not
/// expand; a name outside it stays the floor's `ships as a module` refusal.
pub fn is_builtin_macro(name: &str) -> bool {
    PRELUDE_MACROS.contains(&name)
        || FMT_MACROS.contains(&name)
        || matches!(
            name,
            "stringify" | "concat" | "env" | "option_env" | "include" | "include_str" | "include_bytes" | "cfg"
        )
}

const FMT_MACROS: &[&str] =
    &["print", "println", "eprint", "eprintln", "format", "format_args", "write", "writeln"];

const PRELUDE_MACROS: &[&str] = &[
    "assert",
    "assert_eq",
    "assert_ne",
    "debug_assert",
    "debug_assert_eq",
    "debug_assert_ne",
    "matches",
    "panic",
    "unreachable",
    "todo",
    "unimplemented",
    "vec",
];

/// Expand one of [`PRELUDE_MACROS`].
///
/// `assert!(cond)` becomes `if !cond { panic!(…) }`, `assert_eq!(a, b)` becomes
/// `if a != b { panic!(…) }`, and `matches!(value, pattern)` becomes
/// `match value { pattern => true, _ => false }` — the same shapes rustc's own
/// definitions have once they are expanded, written as the trees this build
/// lowers rather than as source text, so nothing has to be parsed twice.
///
/// The diverging macros carry a message. rustc formats its operands into the panic
/// text, and so does this: `assert_eq!(a, b)` writes rustc's three lines — the
/// assertion, `  left: <a:?>`, ` right: <b:?>` — and a message the caller wrote
/// joins the first of them after `: `. Both operands are bound to references
/// first, as rustc's expansion binds them, so each is evaluated once and neither is
/// moved; a literal and a borrow are the two operands read where they are written
/// instead, which [`type_is_a_literal`] explains.
#[cfg(feature = "syn-frontend")]
/// Whether a message this build carries as static text holds a brace.
///
/// rustc reads a panic's or an assert's message as a *format string*: a `{}` there
/// is a placeholder whose argument is missing (`E0308`) and a lone brace is an
/// invalid format string. A message with neither brace is a static string and needs
/// no arguments, which is the cheap path; one that holds a brace goes through the
/// format reader, which is where a lone `{` is refused as the invalid format string
/// it is and a `{}` with no argument is refused for the argument it never had.
fn brace_in_static_message(text: &str) -> bool {
    text.contains('{') || text.contains('}')
}

/// Whether an `asm!` template holds nothing but comments: `/*{0}*/`, or an empty
/// string, and whitespace between them. rustc substitutes the operand into the
/// placeholder *inside* the comment, so a template that survives this check
/// assembles to nothing and its block changes neither its operand nor memory.
fn asm_template_is_a_comment(template: &str) -> bool {
    let mut rest = template;
    loop {
        let trimmed = rest.trim_start();
        if let Some(after) = trimmed.strip_prefix("/*") {
            match after.find("*/") {
                Some(end) => rest = &after[end + 2..],
                None => return false,
            }
        } else if let Some(after) = trimmed.strip_prefix("//") {
            match after.find('\n') {
                Some(end) => rest = &after[end + 1..],
                None => return true,
            }
        } else {
            return trimmed.is_empty();
        }
    }
}

/// `asm!(…)`: the one shape this build lowers, and the form it met for everything
/// else.
///
/// The accepted shape is a template that is only a comment over a single
/// `inout(reg)` or `inout(vreg)` place. That block is an optimisation barrier:
/// it assembles to no instruction, so the barrier's operand keeps its value and
/// the program's output is rustc's. It lowers to `()`, which is what rustc types
/// `asm!` as, and the operand is read as a place so a program cannot write
/// something that is not one.
///
/// Everything else — a template with an instruction in it, `in`/`out`/`lateout`/
/// `inlateout`, `const`, `sym`, `options(…)`, `clobber_abi(…)`, a register class
/// other than `reg`/`vreg`, a second operand — is refused **naming that form**,
/// because the next crate's wall should say which part of `asm!` is missing
/// rather than that the macro is.
fn builtin_asm_macro(tokens: &proc_macro2::TokenStream, span: Span, diags: &mut Diags) -> Option<ExprKind> {
    let refuse = |diags: &mut Diags, message: String| {
        diags.error(busty_diag::Code::UNSUPPORTED, span, message);
    };
    let mut parts: Vec<proc_macro2::TokenStream> = Vec::new();
    let mut current = proc_macro2::TokenStream::new();
    for tree in tokens.clone() {
        if matches!(&tree, proc_macro2::TokenTree::Punct(punct) if punct.as_char() == ',') {
            parts.push(std::mem::take(&mut current));
        } else {
            current.extend(std::iter::once(tree));
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }
    let Some(template) = parts.first() else {
        refuse(diags, "`asm!` with no template: this build lowers only `asm!(\"<comment>\", inout(reg|vreg) <place>)`".to_owned());
        return None;
    };
    let text = match syn::parse2::<syn::Lit>(template.clone()) {
        Ok(syn::Lit::Str(text)) => text.value(),
        _ => {
            refuse(
                diags,
                format!("an `asm!` whose template is `{template}`: this build lowers only a template that is one string literal holding a comment"),
            );
            return None;
        }
    };
    if !asm_template_is_a_comment(&text) {
        refuse(
            diags,
            format!(
                "an `asm!` whose template carries machine code (`{text}`): this backend emits no instruction, so only a template that is a comment — the optimisation barrier `zmij` writes — is lowered"
            ),
        );
        return None;
    }
    // A trailing `options(…)` or `clobber_abi(…)` is named as itself rather than
    // counted as a second operand: it is the form that is missing, not the count.
    for part in parts.iter().skip(1) {
        let first = part.clone().into_iter().next();
        if let Some(proc_macro2::TokenTree::Ident(ident)) = first {
            let ident = ident.to_string();
            if ident == "options" || ident == "clobber_abi" {
                refuse(
                    diags,
                    format!("an `asm!` with `{ident}(…)`: a comment-only template needs no options and clobbers nothing, so this build accepts no `{ident}`"),
                );
                return None;
            }
        }
    }
    match parts.len() {
        1 => {
            // An operand-free block whose template still names one is rustc's
            // `argument never used` read the other way round: the placeholder is
            // the missing operand, and this build refuses it by that name.
            if text.contains('{') {
                refuse(
                    diags,
                    format!("an `asm!` with no operand and a template that names one (`{text}`): rustc refuses the placeholder as an argument that is never used"),
                );
                return None;
            }
            return Some(ExprKind::Unit);
        }
        2 => {}
        count => {
            refuse(
                diags,
                format!(
                    "an `asm!` with {} operands: this build lowers one `inout(reg)` or `inout(vreg)` operand, whose block changes nothing",
                    count - 1
                ),
            );
            return None;
        }
    }
    // The mirror of the case above: an operand no placeholder references is
    // rustc's `argument never used`, so it is refused rather than lowered as a
    // barrier that quietly ignores what it was given.
    if !text.contains('{') {
        refuse(
            diags,
            format!("an `asm!` whose template names no operand (`{text}`): rustc refuses an operand the template never uses"),
        );
        return None;
    }
    let operand = &parts[1];
    let mut written = operand.clone().into_iter();
    let Some(proc_macro2::TokenTree::Ident(kind)) = written.next() else {
        refuse(diags, format!("an `asm!` operand written `{operand}`: this build reads `inout(reg) <place>` and nothing else"));
        return None;
    };
    let kind = kind.to_string();
    let place = match kind.as_str() {
        "inout" => {
            let Some(proc_macro2::TokenTree::Group(class)) = written.next() else {
                refuse(diags, format!("an `asm!` `inout` with no register class: this build reads `inout(reg)` and `inout(vreg)`"));
                return None;
            };
            let class = class.stream().to_string().replace(' ', "");
            if class != "reg" && class != "vreg" {
                refuse(
                    diags,
                    format!("an `asm!` operand in the register class `{class}`: this build reads `inout(reg)` for a scalar and `inout(vreg)` for a vector, and no other class"),
                );
                return None;
            }
            let rest: proc_macro2::TokenStream = written.collect();
            if rest.is_empty() {
                refuse(diags, format!("an `asm!` `inout({class})` with no place written after it"));
                return None;
            }
            rest
        }
        "in" | "out" | "lateout" | "inlateout" => {
            refuse(
                diags,
                format!("an `asm!` with an `{kind}(…)` operand: this build lowers `inout`, because a comment-only template neither reads nor writes its operand observably"),
            );
            return None;
        }
        "const" | "sym" => {
            refuse(
                diags,
                format!("an `asm!` with a `{kind}` operand: a comment-only template names no symbol and computes with no constant, so this build reads a place"),
            );
            return None;
        }
        "options" | "clobber_abi" => {
            refuse(
                diags,
                format!("an `asm!` with `{kind}(…)`: a comment-only template needs no options and clobbers nothing, so this build accepts no `{kind}`"),
            );
            return None;
        }
        other => {
            refuse(diags, format!("an `asm!` with `{other}(…)`: this build reads `inout(reg) <place>` and `inout(vreg) <place>`"));
            return None;
        }
    };
    match syn::parse2::<syn::Expr>(place.clone()) {
        Ok(expr)
            if matches!(
                expr,
                syn::Expr::Path(_) | syn::Expr::Field(_) | syn::Expr::Index(_) | syn::Expr::Unary(syn::ExprUnary { op: syn::UnOp::Deref(_), .. })
            ) =>
        {
            Some(ExprKind::Unit)
        }
        Ok(expr) => {
            refuse(diags, format!("an `asm!` whose operand `{}` is not a place: an `inout` operand names storage the block would write back", quote::ToTokens::to_token_stream(&expr)));
            None
        }
        Err(err) => {
            refuse(diags, format!("an `asm!` whose operand `{place}` could not be read as a place, because {err}"));
            None
        }
    }
}

fn builtin_prelude_macro(
    name: &str,
    tokens: &proc_macro2::TokenStream,
    span: Span,
    from_expansion: bool,
    debug_assertions: bool,
    diags: &mut Diags,
) -> Option<ExprKind> {
    use syn::parse::Parser;
    let refuse = |diags: &mut Diags, message: String| {
        diags.error(busty_diag::Code::UNSUPPORTED, span, message);
    };
    let parse_arguments = || {
        syn::punctuated::Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated.parse2(tokens.clone())
    };
    let tree = |expr: &syn::Expr| expr_tree(expr, &SpanMap::plain(span), span.file);
    match name {
        // A message macro: `panic!("…")` and the three the language defines to
        // stand for "this branch is not reached".
        "panic" | "unreachable" | "todo" | "unimplemented" => {
            let default = match name {
                "panic" => "explicit panic",
                "unreachable" => "internal error: entered unreachable code",
                "todo" => "not yet implemented",
                _ => "not implemented",
            };
            match parse_arguments() {
                Ok(list) if list.is_empty() => Some(ExprKind::Panic { message: default.to_owned() }),
                Ok(list) => match (list.len(), list.first()) {
                    // A `panic!` whose literal carries a brace is a format string
                    // with arguments or captured names, which the formatter below
                    // expands; the other diverging macros only carry static panic
                    // text here.
                    (1, Some(syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(text), .. })))
                        if brace_in_static_message(&text.value()) && name != "panic" =>
                    {
                        refuse(
                            diags,
                            format!("`{name}!` with a message that carries a brace: rustc reads the message as a format string, and this build's static message has no escapes"),
                        );
                        None
                    }
                    (1, Some(syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(text), .. })))
                        if brace_in_static_message(&text.value()) =>
                    {
                        None
                    }
                    (1, Some(syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(text), .. }))) => {
                        Some(ExprKind::Panic { message: text.value() })
                    }
                    // `panic!("bad {}", code)`: a formatted message is the
                    // formatter's job, and the caller lowers it through the panic
                    // sink. Nothing is refused here.
                    (_, Some(syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(_), .. }))) if name == "panic" => None,
                    _ => {
                        refuse(
                            diags,
                            format!("a `{name}!` whose argument is not a single string literal: this build's panics carry a static message, not a formatted one"),
                        );
                        None
                    }
                },
                Err(err) => {
                    refuse(diags, format!("a `{name}!` whose arguments could not be read, because {err}"));
                    None
                }
            }
        }
        // `matches!(value, pattern)`: a `match` with two arms, which is what the
        // standard definition expands to.
        "matches" => {
            let parse = |input: syn::parse::ParseStream| -> syn::Result<(syn::Expr, syn::Pat, Option<syn::Expr>)> {
                let scrutinee = input.parse::<syn::Expr>()?;
                input.parse::<syn::Token![,]>()?;
                let pattern = syn::Pat::parse_multi(input)?;
                let guard = if input.peek(syn::Token![if]) {
                    input.parse::<syn::Token![if]>()?;
                    Some(input.parse::<syn::Expr>()?)
                } else {
                    None
                };
                let _: Option<syn::Token![,]> = input.parse()?;
                Ok((scrutinee, pattern, guard))
            };
            let parsed = parse.parse2(tokens.clone());
            let (scrutinee, pattern, guard) = match parsed {
                Ok(pair) => pair,
                Err(err) => {
                    refuse(
                        diags,
                        format!("`matches!` needs an expression and a pattern, and these arguments are neither, because {err}"),
                    );
                    return None;
                }
            };
            // Written out as source and parsed once: a pattern is not an expression
            // tree, and the two arms are exactly an `if`'s worth of `match` this
            // build already lowers to a switch.
            let text = match guard {
                Some(guard) => format!(
                    "match {} {{ {} if {} => true, _ => false }}",
                    quote::quote!(#scrutinee),
                    quote::quote!(#pattern),
                    quote::quote!(#guard)
                ),
                None => format!(
                    "match {} {{ {} => true, _ => false }}",
                    quote::quote!(#scrutinee),
                    quote::quote!(#pattern)
                ),
            };
            match syn::parse_str::<syn::Expr>(&text) {
                Ok(expr) => Some(tree(&expr).kind),
                Err(err) => {
                    refuse(diags, format!("`matches!` could not be read back as a `match`, because {err}"));
                    None
                }
            }
        }
        // `vec![a, b, c]` / `vec![x; n]`: read the tokens as a punctuated list
        // of expressions (or one expression, a semicolon and a count), and
        // answer the literal shape the checker builds a vector from.
        "vec" => {
            let text = tokens.to_string();
            let parse_list = |input: syn::parse::ParseStream| -> syn::Result<(Vec<syn::Expr>, Option<syn::Expr>)> {
                let mut items: Vec<syn::Expr> = Vec::new();
                if input.is_empty() {
                    return Ok((items, None));
                }
                let first: syn::Expr = input.parse()?;
                if input.peek(syn::Token![;]) {
                    input.parse::<syn::Token![;]>()?;
                    let count: syn::Expr = input.parse()?;
                    if input.peek(syn::Token![,]) {
                        input.parse::<syn::Token![,]>()?;
                    }
                    return Ok((vec![first], Some(count)));
                }
                items.push(first);
                while input.peek(syn::Token![,]) {
                    input.parse::<syn::Token![,]>()?;
                    if input.is_empty() {
                        break;
                    }
                    items.push(input.parse()?);
                }
                Ok((items, None))
            };
            use syn::parse::Parser;
            match parse_list.parse2(tokens.clone()) {
                Ok((items, repeat)) => Some(ExprKind::VecLit {
                    elements: items.iter().map(|item| tree(item)).collect(),
                    repeat: repeat.as_ref().map(|count| Box::new(tree(count))),
                }),
                Err(err) => {
                    refuse(diags, format!("`vec!({text})` could not be read as a list of expressions, because {err}"));
                    None
                }
            }
        }
        // The assert family: a condition whose failure panics.
        _ => {
            let list = match parse_arguments() {
                Ok(list) => list,
                Err(err) => {
                    refuse(diags, format!("a `{name}!` whose arguments could not be read, because {err}"));
                    return None;
                }
            };
            let mut written = list.iter();
            let Some(first) = written.next() else {
                refuse(diags, format!("`{name}!` needs at least a condition"));
                return None;
            };
            let compares = !matches!(name, "assert" | "debug_assert");
            let second = if compares { written.next() } else { None };
            if compares && second.is_none() {
                refuse(diags, format!("`{name}!` needs two operands"));
                return None;
            }
            // The optional message is a *format string*, as it is in rustc: a
            // message with no placeholder carries its text and one that names
            // placeholders carries their values, which the panic sink formats the
            // way `panic!("…{}…", x)` does. `debug_assert!(V::BYTES <= 32, "vector
            // is {} bytes", n)` is the shape this exists for.
            let arguments: Vec<&syn::Expr> = written.collect();
            let (message_pieces, message_specs) = match arguments.as_slice() {
                [] => (Vec::new(), Vec::new()),
                [syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(text), .. })]
                    if !brace_in_static_message(&text.value()) =>
                {
                    (vec![FmtPiece::Lit(text.value())], Vec::new())
                }
                [syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(text), .. }), values @ ..] => {
                    let format = text.value();
                    let values: Vec<ExprTree> = values.iter().map(|value| tree(value)).collect();
                    let Some((pieces, specs)) = format_pieces(&format, &values, name, from_expansion, span, diags) else {
                        return None;
                    };
                    (pieces, specs)
                }
                _ => {
                    refuse(
                        diags,
                        format!("a `{name}!` with a message that is not a single string literal: formatting is done by `println!`, not by a panic in this build"),
                    );
                    return None;
                }
            };
            // `assert!`'s own line is `assertion failed`, and a message replaces it:
            // rustc expands `assert!(cond, "msg")` to `panic!("msg")`, whose argument
            // is the whole of the text.
            let Some(second) = second else {
                let condition = ExprTree { span, kind: ExprKind::Unary(UnOp::Not, Box::new(tree(first))) };
                let failed = if message_pieces.is_empty() {
                    ExprTree { span, kind: ExprKind::Panic { message: "assertion failed".to_owned() } }
                } else {
                    ExprTree {
                        span,
                        kind: ExprKind::Fmt(Box::new(FmtExpr {
                            target: FmtTarget::Panic,
                            pieces: message_pieces,
                            specs: message_specs,
                        })),
                    }
                };
                let assert = assert_if(span, condition, failed);
                return Some(debug_assert_off(span, assert, name, debug_assertions));
            };
            let op = match name {
                "assert_eq" | "debug_assert_eq" => BinOp::Ne,
                _ => BinOp::Eq,
            };
            let head = match op {
                BinOp::Ne => "assertion `left == right` failed",
                _ => "assertion `left != right` failed",
            };
            // rustc's `assert_eq!` compares *references* to its two operands and
            // prints both through those, so each operand is evaluated once, neither
            // is moved, and the values written are the ones the comparison saw.
            // These two bindings are that expansion, and the two value lines are
            // rustc's own — `  left: ` with two spaces and ` right: ` with one —
            // with a message the caller wrote appended to the first line.
            //
            // Two operands are compared and printed where they are written instead,
            // because binding them changes what the program says. One whose type is
            // still an unsolved literal: `&4` fixes the literal at the `&`, and the
            // comparison against a typed operand then refuses `assert_eq!(v.len(),
            // 2)`, which rustc accepts. And a borrow — `assert_eq!(&v[..], &w[..])`
            // is compared as the program wrote it, where `&&v[..]` would be a borrow
            // of a temporary. Both cost a second look at something with no side
            // effect and no move in it, and nothing else.
            let mut stmts: Vec<StmtTree> = Vec::new();
            let mut operand = |value: ExprTree, binding: &str, stmts: &mut Vec<StmtTree>| {
                let inline = type_is_a_literal(&value) || matches!(value.kind, ExprKind::Ref { .. });
                let construction = matches!(value.kind, ExprKind::Call(_)) && type_is_a_literal(&value);
                if inline && !construction {
                    (value.clone(), value)
                } else if construction {
                    // A constructor such as `Ok(())` may leave its generic argument
                    // open; binding it by value lets the comparison settle that
                    // argument for the printed copy too, where two substitutions
                    // would leave one of them untyped.
                    stmts.push(bind_value(binding, value, span));
                    let read = local_path(binding, span);
                    (read.clone(), read)
                } else {
                    stmts.push(bind_reference(binding, value, span));
                    let read = local_path(binding, span);
                    (deref_of(read.clone()), read)
                }
            };
            let (left_compared, left_written) = operand(tree(first), ASSERT_LEFT, &mut stmts);
            let (right_compared, right_written) = operand(tree(second), ASSERT_RIGHT, &mut stmts);
            let mut pieces = vec![FmtPiece::Lit(head.to_owned())];
            let mut specs = Vec::new();
            if !message_pieces.is_empty() {
                pieces.push(FmtPiece::Lit(": ".to_owned()));
                pieces.extend(message_pieces);
                specs.extend(message_specs);
            }
            for (label, written) in [(ASSERT_LEFT_LABEL, left_written), (ASSERT_RIGHT_LABEL, right_written)] {
                pieces.push(FmtPiece::Lit(label.to_owned()));
                pieces.push(FmtPiece::Arg { expr: written, debug: true });
                specs.push(FmtSpec { kind: FmtKind::Debug, debug: true, ..FmtSpec::default() });
            }
            let failed = ExprTree {
                span,
                kind: ExprKind::Fmt(Box::new(FmtExpr { target: FmtTarget::Panic, pieces, specs })),
            };
            let condition = ExprTree {
                span,
                kind: ExprKind::Binary(op, Box::new(left_compared), Box::new(right_compared)),
            };
            let assert = ExprTree {
                span,
                kind: ExprKind::Block(Box::new(BodyTree::new(BodyInner {
                    stmts,
                    tail: Some(Box::new(assert_if(span, condition, failed))),
                }))),
            };
            // `debug_assert!` and its two siblings are compiled out under
            // `-C debug-assertions=off`, as rustc's are: the check stays written
            // out (so its condition and its message are still checked, which rustc
            // does too) under a condition this build knows is false.
            return Some(debug_assert_off(span, assert, name, debug_assertions));
        }
    }
}

/// The name a macro node is reported by when expansion refuses it.
#[cfg(feature = "syn-frontend")]
fn kind_name(kind: &ExprKind) -> String {
    match kind {
        ExprKind::Macro(payload) => format!("the invocation of `{}!`", payload.path.join("::")),
        ExprKind::Unsupported(what) => what.clone(),
        ExprKind::NotAValue => "an assignment to a non-place".to_owned(),
        ExprKind::Discard(_) => "a discard assignment".to_owned(),
        _ => "this expression".to_owned(),
    }
}

/// What an `assert_eq!` calls the two operands it bound: rustc's expansion names
/// them `left_val` and `right_val` in its own syntax context, and this build has
/// no contexts, so the names are ones a program does not write.
#[cfg(feature = "syn-frontend")]
const ASSERT_LEFT: &str = "__busty_assert_left";
#[cfg(feature = "syn-frontend")]
const ASSERT_RIGHT: &str = "__busty_assert_right";

/// The text before each operand's value: rustc's own two lines, `  left: ` with two
/// spaces and ` right: ` with one, so the columns line up under the `l` and `r` of
/// `left == right`.
#[cfg(feature = "syn-frontend")]
const ASSERT_LEFT_LABEL: &str = "\n  left: ";
#[cfg(feature = "syn-frontend")]
const ASSERT_RIGHT_LABEL: &str = "\n right: ";

/// A name the expansion itself bound, read back as the place it is.
#[cfg(feature = "syn-frontend")]
fn local_path(name: &str, span: Span) -> ExprTree {
    ExprTree { span, kind: ExprKind::Path(Box::new(PathExpr { segments: vec![name.to_owned()], type_args: Vec::new(), span, qualifier_type_args: Vec::new() })) }
}

/// `*place`: the value a name the expansion bound to a reference points at. The
/// comparison reads the operands through it, the way rustc's `*left_val ==
/// *right_val` does, so a program's own `PartialEq` is the one that decides.
#[cfg(feature = "syn-frontend")]
fn deref_of(place: ExprTree) -> ExprTree {
    ExprTree { span: place.span, kind: ExprKind::Unary(UnOp::Deref, Box::new(place)) }
}

/// Whether an expression's own type is still an unsolved integer or float literal —
/// `4`, `-2`, `2 + 2`, `if c { 1 } else { 2 }` — which only the comparison it takes
/// part in settles.
///
/// This build fixes such a literal where it is written: a reference to it is
/// `&i32`, so `assert_eq!(v.len(), 2)` compared through two bindings would refuse
/// the `usize` against an `i32`, a program rustc accepts. An operand like this is
/// therefore compared where it is written, which is where rustc's own expansion
/// sees it too.
#[cfg(feature = "syn-frontend")]
fn type_is_a_literal(expr: &ExprTree) -> bool {
    match &expr.kind {
        ExprKind::Int { suffix: None, .. } | ExprKind::Float { suffix: None, .. } => true,
        ExprKind::Unary(UnOp::Neg, inner) => type_is_a_literal(inner),
        ExprKind::Binary(op, left, right) => {
            matches!(
                op,
                BinOp::Add
                    | BinOp::Sub
                    | BinOp::Mul
                    | BinOp::Div
                    | BinOp::Rem
                    | BinOp::BitAnd
                    | BinOp::BitOr
                    | BinOp::BitXor
                    | BinOp::Shl
                    | BinOp::Shr
            ) && type_is_a_literal(left)
                && type_is_a_literal(right)
        }
        ExprKind::If(payload) => {
            payload.then.tail.as_deref().is_some_and(type_is_a_literal)
                && payload.otherwise.as_deref().is_some_and(type_is_a_literal)
        }
        ExprKind::Block(body) => body.tail.as_deref().is_some_and(type_is_a_literal),
        // A unit value and a variant constructor over pure values — `Ok(())` in
        // the `debug_assert_eq!` an assert writes — can be compared and printed
        // where they are written without evaluating anything twice.
        ExprKind::Unit => true,
        ExprKind::Tuple(elements) => elements.is_empty(),
        ExprKind::Call(call) => {
            call.callee.len() == 1
                && call.callee[0].chars().next().is_some_and(|c| c.is_uppercase())
                && call.args.iter().all(type_is_a_literal)
        }
        _ => false,
    }
}

/// `let <name> = <value>;`, a pure constructor operand bound once so both the
/// comparison and the printed copy share its inferred type.
#[cfg(feature = "syn-frontend")]
fn bind_value(name: &str, value: ExprTree, span: Span) -> StmtTree {
    StmtTree {
        span,
        form: StmtForm::Let(Box::new(LetStmt { is_const: false, name: name.to_owned(), name_span: span, mutable: false, ty: None, init: Some(value) })),
    }
}

/// `let <name> = &<value>;`, the binding rustc's `assert_eq!` makes of an operand.
#[cfg(feature = "syn-frontend")]
fn bind_reference(name: &str, value: ExprTree, span: Span) -> StmtTree {
    let reference = ExprTree { span, kind: ExprKind::Ref { mutable: false, inner: Box::new(value) } };
    StmtTree {
        span,
        form: StmtForm::Let(Box::new(LetStmt { is_const: false, name: name.to_owned(), name_span: span, mutable: false, ty: None, init: Some(reference) })),
    }
}

/// `if !condition { failed }`, the shape every assert's failure takes.
#[cfg(feature = "syn-frontend")]
fn assert_if(span: Span, condition: ExprTree, failed: ExprTree) -> ExprTree {
    ExprTree {
        span,
        kind: ExprKind::If(Box::new(IfExpr {
            cond: Box::new(condition),
            then: BodyTree::new(BodyInner {
                stmts: vec![StmtTree { span, form: StmtForm::Expr(failed) }],
                tail: None,
            }),
            otherwise: None,
        })),
    }
}

/// `debug_assert*` under `-C debug-assertions=off`: the check stays written out —
/// so its condition and its message are still checked, which rustc does too — under
/// a condition this build knows is false.
#[cfg(feature = "syn-frontend")]
fn debug_assert_off(span: Span, assert: ExprTree, name: &str, debug_assertions: bool) -> ExprKind {
    if !name.starts_with("debug_assert") || debug_assertions {
        return assert.kind;
    }
    ExprKind::If(Box::new(IfExpr {
        cond: Box::new(ExprTree { span, kind: ExprKind::Bool(false) }),
        then: BodyTree::new(BodyInner {
            stmts: vec![StmtTree { span, form: StmtForm::Expr(assert) }],
            tail: None,
        }),
        otherwise: None,
    }))
}

#[cfg(all(test, feature = "syn-frontend"))]
mod tests {
    use super::*;

    /// A body's opening inner attributes are taken off the text and reported with
    /// the span they were written at: rustc permits them there and `syn::Block`
    /// cannot carry one, so the strip is the only way the wrapper a doc fence gets
    /// parses at all. Length and newlines are kept, so every later span is still the
    /// source's own, and a `#!` that is not at the start of the block is left for the
    /// parser to refuse.
    #[test]
    fn block_inner_attributes_are_stripped_with_their_own_span() {
        let src = "{\n    #![allow(unused_variables)]\n    #![doc = \"note\"]\n    let x = 1;\n}\n";
        let (stripped, attrs) = strip_block_inner_attrs(src, FileId(0), 100);
        assert_eq!(stripped.len(), src.len(), "the text keeps its length");
        assert_eq!(stripped.lines().count(), src.lines().count(), "and its newlines");
        assert_eq!(stripped.lines().nth(3), Some("    let x = 1;"), "the code after them is untouched: {stripped:?}");
        assert_eq!(attrs.len(), 2);
        assert_eq!(attrs[0].path, "allow");
        assert_eq!(attrs[1].path, "doc");
        assert_eq!(attrs[0].span.lo, 100 + src.find('#').expect("the first attribute") as u32, "the span is the attribute's own");
        assert_eq!(attrs[1].span.lo, 100 + src.rfind("#![doc").expect("the second attribute") as u32);

        // Not at the start of the block: rustc refuses it ("an inner attribute is not
        // permitted in this context"), so nothing is stripped and the parse fails.
        let late = "{\n    let x = 1;\n    #![allow(unused)]\n}\n";
        let (kept, none) = strip_block_inner_attrs(late, FileId(0), 0);
        assert!(none.is_empty(), "a misplaced attribute is the parser's to refuse");
        assert_eq!(kept, late);
        assert!(syn::parse_str::<syn::Block>(late).is_err(), "and it is still refused");
    }

    #[test]
    fn a_large_packed_table_round_trips() {
        let mut src = String::from("struct Wrap([u8; 8064]);\nstatic T: Wrap = Wrap([\n");
        for row in 0..504 {
            for col in 0..16 {
                let v = (row * 16 + col) * 37 % 256;
                src.push_str(&format!("0x{v:02X}, "));
            }
            src.push('\n');
        }
        src.push_str("]);\nfn main() {}\n");
        let packed = pack_big_const_arrays(&src);
        assert_eq!(packed.len(), src.len());
        let mut diags = Diags::default();
        let parsed = SynFrontend::default()
            .parse_file(FileId(0), &src, &mut diags)
            .expect("the packed source parses");
        let value = parsed
            .items
            .iter()
            .filter_map(|item| match &item.data {
                ItemData::Const(tree) => tree.value.as_ref(),
                _ => None,
            })
            .next()
            .expect("the table item");
        let ExprKind::Call(call) = &value.kind else { panic!("the wrapping call") };
        let ExprKind::Array { elements } = &call.args[0].kind else { panic!("the packed array") };
        assert_eq!(elements.len(), 8064);
        for (at, element) in elements.iter().enumerate() {
            let ExprKind::Int { value, .. } = &element.kind else { panic!("an integer element") };
            assert_eq!(value.get(), (at * 37 % 256) as i128, "element {at}");
        }
    }

    #[test]
    fn packed_arrays_round_trip_through_the_parser() {
        let mut src = String::from("struct Wrap([u8; 200]);\nstatic T: Wrap = Wrap([\n");
        for row in 0..20 {
            for col in 0..10 {
                src.push_str(&format!("0x{:02X}, ", row * 10 + col));
            }
            src.push('\n');
        }
        src.push_str("]);\nstatic P: [(u64, u64); 80] = [\n");
        for i in 0..80 {
            src.push_str(&format!("({i}, {}),", 1000 + i));
            if i % 4 == 3 {
                src.push('\n');
            }
        }
        src.push_str("\n];\nfn main() {}\n");
        let packed = pack_big_const_arrays(&src);
        assert_eq!(packed.len(), src.len(), "packing keeps the source's length");
        assert_eq!(
            packed.bytes().enumerate().filter(|(_, b)| *b == b'\n').map(|(at, _)| at).collect::<Vec<_>>(),
            src.bytes().enumerate().filter(|(_, b)| *b == b'\n').map(|(at, _)| at).collect::<Vec<_>>(),
            "packing keeps every newline where it was:\n{packed}"
        );
        let mut diags = Diags::default();
        let parsed = SynFrontend::default()
            .parse_file(FileId(0), &src, &mut diags)
            .expect("the packed source parses");
        let values: Vec<&ExprTree> = parsed
            .items
            .iter()
            .filter_map(|item| match &item.data {
                ItemData::Const(tree) => tree.value.as_deref(),
                _ => None,
            })
            .collect();
        assert_eq!(values.len(), 2, "both tables lowered");
        // The first table's elements are the bytes as written.
        let value = values[0];
        let ExprKind::Call(call) = &value.kind else { panic!("the wrapping call") };
        let ExprKind::Array { elements } = &call.args[0].kind else { panic!("the packed array") };
        assert_eq!(elements.len(), 200);
        for (at, element) in elements.iter().enumerate() {
            let ExprKind::Int { value, .. } = &element.kind else { panic!("an integer element") };
            assert_eq!(value.get(), at as i128, "element {at}");
        }
        // The pair table's elements are tuples of two integers.
        let value = values[1];
        let ExprKind::Array { elements } = &value.kind else { panic!("the packed pairs") };
        assert_eq!(elements.len(), 80);
        let ExprKind::Tuple(pair) = &elements[79].kind else { panic!("a pair") };
        let ExprKind::Int { value: lo, .. } = &pair[0].kind else { panic!("a pair head") };
        let ExprKind::Int { value: hi, .. } = &pair[1].kind else { panic!("a pair tail") };
        assert_eq!((lo.get(), hi.get()), (79, 1079));
    }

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

    /// The flat representation is only worth its bytes if it is lossless for every
    /// shape it accepts: build the same body both ways and compare the trees the
    /// rest of the compiler reads.
    #[test]
    fn the_flat_body_round_trips_the_boxed_one() {
        let src = "fn run(x: u64) -> u64 {\n    let mut a = x.wrapping_add(1u64);\n    a = a.wrapping_mul(6364136223846793005u64) ^ 7u64;\n    a\n}\n";
        let ast = syn::parse_file(src).expect("parses");
        let lines = LineIndex::new(src);
        let syn::Item::Fn(function) = &ast.items[0] else { panic!("not a function") };
        let mut builder = arena::Builder::new(FileId(0));
        let id = arena_block(&mut builder, &function.block, &lines, FileId(0)).expect("in the subset");
        let tree = builder.finish();
        assert_eq!(tree.body(id).len, 2, "two statements: the `let` and the assignment");
        assert!(tree.body(id).tail.is_some(), "the tail expression is kept");
        let flat = tree.to_body(id);
        let boxed = block_tree(&function.block, &lines, FileId(0));
        assert_eq!(format!("{flat:?}"), format!("{boxed:?}"), "the round trip is the same tree");
        // And the point of the exercise: the flat body is far smaller than the boxed
        // one before its heap payloads, on the same nodes.
        let nodes = tree.node_count() as f64;
        assert!(tree.bytes_per_node() < 40.0, "a flat node is {} B", tree.bytes_per_node());
        assert!(nodes > 0.0);
    }

    /// A shape outside the subset is refused by name and with its span, never
    /// silently dropped: the census counts the refusals as coverage.
    #[test]
    fn a_shape_outside_the_subset_is_refused_by_name() {
        let src = "fn f() { if 1u64 > 2u64 { } }\n";
        let ast = syn::parse_file(src).expect("parses");
        let lines = LineIndex::new(src);
        let syn::Item::Fn(function) = &ast.items[0] else { panic!("not a function") };
        let mut builder = arena::Builder::new(FileId(0));
        let refusal = arena_block(&mut builder, &function.block, &lines, FileId(0)).unwrap_err();
        assert!(refusal.why.contains("an if"), "the refusal names the shape: {}", refusal.why);
        assert!(!refusal.span.is_dummy(), "and points at it");
    }

    fn parsed(src: &str) -> ParsedFile {
        // Test helper only: production `parse_file` strips bodies and the
        // driver re-reads them at the item pass. A test reads `f.body`
        // directly, so this helper re-reads each stripped body from the
        // snippet it was given — the same rebase the driver applies — and
        // hands back the eager tree the assertions were written against.
        fn materialise(items: &mut [ItemTree], src: &str) {
            for item in items.iter_mut() {
                match &mut item.data {
                    ItemData::Fn(f) => {
                        if let Some(span) = f.body_span.take() {
                            let slice = &src[span.lo as usize..span.hi as usize];
                            let mut diags = Diags::new();
                            let mut body = parse_body(span.file, slice, span.lo, &mut diags).expect("the body re-reads");
                            rebase_body(&mut body, span.lo);
                            f.body = body;
                        }
                    }
                    ItemData::Impl(tree) => {
                        for method in &mut tree.methods {
                            if let Some(span) = method.body_span.take() {
                                let slice = &src[span.lo as usize..span.hi as usize];
                                let mut diags = Diags::new();
                                let mut body = parse_body(span.file, slice, span.lo, &mut diags).expect("the body re-reads");
                                rebase_body(&mut body, span.lo);
                                method.body = body;
                            }
                        }
                    }
                    ItemData::Mod(tree) => {
                        if let Some(nested) = &mut tree.items {
                            materialise(nested, src);
                        }
                    }
                    _ => {}
                }
            }
        }
        let mut diags = Diags::new();
        let mut parsed = SynFrontend::default().parse_file(FileId(0), src, &mut diags).expect("parses");
        materialise(&mut parsed.items, src);
        parsed
    }

    fn fn_of<'a>(parsed: &'a ParsedFile) -> &'a FnTree {
        let ItemData::Fn(f) = &parsed.items[0].data else { panic!("not a function") };
        f
    }

    fn expand(src: &str) -> (Option<BodyTree>, Diags) {
        let mut diags = Diags::new();
        let mut parsed = parsed(src);
        let mut engine = BuiltinExpansion::default();
        engine.expand_file(&mut parsed.items, &mut diags);
        let ItemData::Fn(f) = &parsed.items[0].data else { panic!("not a function") };
        let body = engine.expand_body(&f.body, &mut diags);
        (body, diags)
    }

    /// Expand a whole file: its item-level calls, then every body that exists
    /// afterwards — the order the driver runs this phase in.
    fn expand_all(src: &str) -> (Vec<ItemTree>, Diags) {
        let src_for_expand = src.to_owned();
        let mut diags = Diags::new();
        let mut parsed = parsed(src);
        let mut engine = BuiltinExpansion::default();
        engine.expand_file(&mut parsed.items, &mut diags);
        let mut out = Vec::new();
        for item in parsed.items.iter() {
            match &item.data {
                ItemData::Fn(f) => {
                    // The driver points the engine at the item before expanding its
                    // body; a helper that skipped that would read every definition as
                    // in scope.
                    engine.set_scope(item.scope.clone());
                    // A stripped body is re-read first, the way the item pass
                    // re-reads it: this helper mirrors the driver, so the trees
                    // it returns are the expanded ones tests read.
                    let source_body = match f.body_span.as_deref().copied() {
                        Some(span) => {
                            let slice = &src_for_expand[span.lo as usize..span.hi as usize];
                            let mut body = parse_body(span.file, slice, span.lo, &mut diags).expect("the body re-reads");
                            rebase_body(&mut body, span.lo);
                            body
                        }
                        None => f.body.clone(),
                    };
                    if let Some(body) = engine.expand_body(&source_body, &mut diags) {
                        out.push(ItemTree {
            attrs: Default::default(),
                            span: item.span,
                            kind: item.kind,
                            tokens: item.tokens.clone(),
                            data: ItemData::Fn(FnTree { body, ..f.clone() }),
                            origin: item.origin.clone(),
                            scope: item.scope.clone(),
                            dir: item.dir.clone(),
                        });
                    }
                }
                _ => out.push(item.clone()),
            }
        }
        (out, diags)
    }

    /// Expand on a thread with the driver's worker stack: a chain of expansions
    /// this build permits is 128 deep, and a test thread's two megabyte stack is
    /// not the stack a compilation runs on (`bustc` gives its worker 64 MiB).
    fn expand_on_a_worker_stack(src: &'static str) -> Vec<(Option<busty_diag::Code>, String)> {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(move || {
                let (_, diags) = expand_all(src);
                diags.items().iter().map(|d| (d.code, d.message.clone())).collect::<Vec<_>>()
            })
            .expect("a worker thread")
            .join()
            .expect("the expansion finishes")
    }

    fn body_of(items: &[ItemTree], name: &str) -> BodyTree {
        // `expand_all` (via `parsed`) materialises stripped bodies before
        // expanding them, so the trees here are eager; a body that is still
        // deferred is a test bug, said so rather than silently empty.
        for item in items {
            if let ItemData::Fn(f) = &item.data {
                if f.name == name {
                    if f.body_span.is_some() {
                        panic!("function `{name}` was stripped: re-read it with reread_body(items, name, src)");
                    }
                    return f.body.clone();
                }
            }
        }
        panic!("no function `{name}` in the expanded file");
    }

    fn reread_body(items: &[ItemTree], name: &str, src: &str) -> BodyTree {
        for item in items {
            if let ItemData::Fn(f) = &item.data {
                if f.name == name {
                    let span = *f.body_span.as_deref().expect("a stripped body");
                    let slice = &src[span.lo as usize..span.hi as usize];
                    let mut diags = Diags::new();
                    let mut body = parse_body(span.file, slice, span.lo, &mut diags).expect("the body re-reads");
                    rebase_body(&mut body, span.lo);
                    return body;
                }
            }
        }
        panic!("no function `{name}` in the expanded file");
    }

    fn init_int(body: &BodyTree, index: usize) -> i128 {
        let StmtForm::Let(payload) = &body.stmts[index].form else {
            panic!("statement {index} is not a `let`: {:?}", body.stmts[index]);
        };
        let LetStmt { init: Some(expr), .. } = &**payload else { panic!("a `let` with no initializer") };
        let ExprKind::Int { value, .. } = expr.kind else { panic!("the initializer is not an integer: {:?}", expr) };
        value.get()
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
        assert!(SynFrontend::default().parse_file(FileId(0), "fn main( {", &mut diags).is_none());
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
        assert_eq!(struct_ty, TySrc::Array { elem: Box::new(TySrc::Int(IntTy::U8)), len: ArrayLen::Lit(4) });
        // A length written as a bare name is carried *as a name*, because which of
        // two things it is is a fact about the scope: a const parameter of the item
        // (`[u64; N]`) or a module-level constant registration folds (`[u8; LEN]`).
        let two = parsed("fn f() -> [u8; LEN] { }\n");
        let g = fn_of(&two);
        match &g.ret {
            TySrc::Array { len: ArrayLen::Param(name), .. } => assert_eq!(name, "LEN", "{:?}", g.ret),
            other => panic!("a carried length, got {other:?}"),
        }
        // A length that is a call is carried like any other shape the front end
        // cannot decide: registration is the phase that knows whether the callee is
        // a `const fn` it can evaluate, and it refuses one it cannot by name. The
        // parser refusing it here instead was the front end deciding a question it
        // does not have the constant store to answer.
        let three = parsed("fn f() -> [u8; count()] { }\n");
        let h = fn_of(&three);
        match &h.ret {
            TySrc::Array { len: ArrayLen::Expr(expr), .. } => assert_eq!(len_expr_spelling(expr), "count()", "{:?}", h.ret),
            other => panic!("a carried length, got {other:?}"),
        }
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
                args: vec![TySrc::Ref { mutable: false, of: Box::new(TySrc::Str) }],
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
            StmtForm::Let(payload) => {
                assert_eq!(payload.name, "x");
                assert!(payload.mutable);
                assert_eq!(payload.ty, Some(TySrc::Int(IntTy::I32)));
                assert!(matches!(
                    &payload.init,
                    Some(ExprTree { kind: ExprKind::Int { value, .. }, .. }) if value.get() == 1
                ));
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
            ExprKind::Fmt(payload) => {
                assert!(matches!(payload.target, FmtTarget::Stdout));
                let pieces = &payload.pieces;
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
            ExprKind::Fmt(payload) => {
                assert!(matches!(payload.target, FmtTarget::Stdout));
                let pieces = &payload.pieces;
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
    fn an_inline_format_argument_expands_to_a_path_of_its_own() {
        let (body, diags) = expand("fn f(x: i32, y: i32) { println!(\"{x} {} {y:?}\", y); }");
        assert!(!diags.has_errors(), "{:?}", diags.items());
        let body = body.expect("expands");
        let StmtForm::Expr(expr) = &body.stmts[0].form else { panic!("an expression statement") };
        match &expr.kind {
            ExprKind::Fmt(payload) => {
                let pieces = &payload.pieces;
                let args: Vec<(&ExprTree, bool)> = pieces
                    .iter()
                    .filter_map(|piece| match piece {
                        FmtPiece::Arg { expr, debug } => Some((expr, *debug)),
                        FmtPiece::Lit(_) => None,
                    })
                    .collect();
                assert_eq!(args.len(), 3, "one argument per placeholder, inline ones included");
                // The inline names are paths of their own: the name is resolved by
                // the checker, in whatever scope the macro call sits in.
                assert!(matches!(&args[0].0.kind, ExprKind::Path(p) if p.segments == ["x".to_owned()]));
                assert!(matches!(&args[1].0.kind, ExprKind::Path(p) if p.segments == ["y".to_owned()]));
                assert!(!args[0].1, "the inline `x` is Display");
                assert!(!args[1].1, "the positional placeholder is Display");
                assert!(args[2].1, "the inline `y` with the debug spec is Debug");
                assert_eq!(payload.specs.len(), 3, "one spec per placeholder, in placeholder order");
            }
            other => panic!("expected a print, got {other:?}"),
        }
    }

    /// Each spec form read into the twelve `int32_t`s the runtime's `busty_spec`
    /// reads, in its order: `width, precision, fill, align, sign, alt, zero,
    /// radix, upper, exp, debug, bits`. `bits` is the value's own width, so each
    /// row names the one its caller would pass. The mapping is the one the kernel
    /// was verified against in `handoffs/TBE-318/review/gen.py`.
    #[test]
    fn a_spec_is_read_into_the_record_the_runtime_lays() {
        let rows: &[(&str, u8, [i32; 12])] = &[
            // Empty is Display naming nothing; `?` is the one Debug spec.
            ("", 0, [-1, -1, 32, 0, 0, 0, 0, 10, 0, 0, 0, 0]),
            ("?", 0, [-1, -1, 32, 0, 0, 0, 0, 10, 0, 0, 1, 0]),
            // A width, an alignment, and a fill beside one (`*` is 42).
            (">8", 0, [8, -1, 32, 2, 0, 0, 0, 10, 0, 0, 0, 0]),
            ("*<9", 0, [9, -1, 42, 1, 0, 0, 0, 10, 0, 0, 0, 0]),
            // A fill of `0` pad byte is 48 and is not the `0` flag.
            ("0^7", 0, [7, -1, 48, 3, 0, 0, 0, 10, 0, 0, 0, 0]),
            // The sign flags, and `-`, which writes nothing extra.
            ("+", 0, [-1, -1, 32, 0, 1, 0, 0, 10, 0, 0, 0, 0]),
            ("-", 0, [-1, -1, 32, 0, 0, 0, 0, 10, 0, 0, 0, 0]),
            // Trailing spaces are trimmed, so a spec of nothing but spaces is the
            // empty spec, as `rustc` reads it.
            (" ", 0, [-1, -1, 32, 0, 0, 0, 0, 10, 0, 0, 0, 0]),
            ("  ", 0, [-1, -1, 32, 0, 0, 0, 0, 10, 0, 0, 0, 0]),
            ("5  ", 0, [5, -1, 32, 0, 0, 0, 0, 10, 0, 0, 0, 0]),
            ("? ", 0, [-1, -1, 32, 0, 0, 0, 0, 10, 0, 0, 1, 0]),
            ("x ", 0, [-1, -1, 32, 0, 0, 0, 0, 16, 0, 0, 0, 0]),
            ("#x ", 0, [-1, -1, 32, 0, 0, 1, 0, 16, 0, 0, 0, 0]),
            // A space fill is still a fill: `{: >5}` pads with the space to the
            // right of a width.
            (" >5", 0, [5, -1, 32, 2, 0, 0, 0, 10, 0, 0, 0, 0]),
            // The radix letters, the sharp flag and the case flag.
            ("#x", 0, [-1, -1, 32, 0, 0, 1, 0, 16, 0, 0, 0, 0]),
            ("X", 0, [-1, -1, 32, 0, 0, 0, 0, 16, 1, 0, 0, 0]),
            ("#010b", 32, [10, -1, 32, 0, 0, 1, 1, 2, 0, 0, 0, 32]),
            ("+05", 32, [5, -1, 32, 0, 1, 0, 1, 10, 0, 0, 0, 32]),
            // The `0` flag with no width at all is still the flag.
            ("0", 0, [-1, -1, 32, 0, 0, 0, 1, 10, 0, 0, 0, 0]),
            // A precision, `.0` being zero digits of it, and `.` alone naming no
            // precision at all, which is how `rustc` reads that form.
            ("08.3", 0, [8, 3, 32, 0, 0, 0, 1, 10, 0, 0, 0, 0]),
            (".0", 0, [-1, 0, 32, 0, 0, 0, 0, 10, 0, 0, 0, 0]),
            (".", 0, [-1, -1, 32, 0, 0, 0, 0, 10, 0, 0, 0, 0]),
            // The exponent forms, and the debug flag a radix may carry.
            ("e", 0, [-1, -1, 32, 0, 0, 0, 0, 10, 0, 1, 0, 0]),
            ("E", 0, [-1, -1, 32, 0, 0, 0, 0, 10, 1, 1, 0, 0]),
            ("x?", 8, [-1, -1, 32, 0, 0, 0, 0, 16, 0, 0, 1, 8]),
            ("#010x", 8, [10, -1, 32, 0, 0, 1, 1, 16, 0, 0, 0, 8]),
        ];
        for (spec, bits, record) in rows {
            let parsed = match parse_format_spec(spec) {
                Ok(parsed) => parsed,
                Err(reason) => panic!("`{spec}` is a spec, and it was refused because {reason}"),
            };
            assert_eq!(&parsed.record(*bits), record, "the record for `{{{spec}}}`");
        }
    }

    /// A spec that is not a spec is a diagnostic naming what is wrong with it, and
    /// never a panic: the front end reads a user's format string.
    #[test]
    fn a_malformed_spec_is_a_diagnostic_and_never_a_panic() {
        let cases: &[(&str, &str)] = &[
            ("{:d}", "`d` is not a format type"),
            ("{:ç}", "`ç` is not a format type"),
            ("{:x5}", "`x5` is not a format type"),
            ("{:p}", "the pointer type `p` is not implemented"),
            ("{:70000}", "does not fit the 65535"),
            ("{:1$}", "takes its count from an argument"),
            ("{:.2.3}", "the precision is named twice"),
            ("{:>>>5}", "`>` is a second alignment"),
            ("{:5+}", "`+` is a flag after the width"),
            ("{:é>5}", "the fill character `é` is not one byte"),
            ("{:{}>5}", "a fill character cannot be a brace"),
            // `rustc` has no space sign: a space is a fill, and only beside an
            // alignment. Measured on 1.99, all three refuse there too.
            ("{: 5}", "a space is a fill character"),
            ("{: +}", "a space is a fill character"),
            ("{:  x}", "a space is a fill character"),
        ];
        for (spec, reason) in cases {
            let src = format!("fn f() {{ println!(\"{spec}\", 1); }}");
            let (body, diags) = expand(&src);
            assert!(body.is_none(), "`{spec}` is malformed, so it must not expand");
            let messages: Vec<&str> = diags.items().iter().map(|item| item.message.as_str()).collect();
            assert!(
                messages.iter().any(|message| message.contains(reason)),
                "the refusal for `{spec}` says `{reason}`, and it says {messages:?}"
            );
            assert!(diags.has_errors(), "`{spec}` is an error rather than a note");
        }
    }

    /// The shapes that were accepted before specs were parsed: `{}`, `{:?}`,
    /// `{name}`, `{name:?}`, and the empty `{:}` that names nothing.
    #[test]
    fn the_plain_specs_keep_working_and_carry_their_record() {
        let (body, diags) = expand("fn f(x: i32) { println!(\"{} {:?} {x} {x:?} {:}\", x, x, x); }");
        assert!(!diags.has_errors(), "{:?}", diags.items());
        let body = body.expect("expands");
        let StmtForm::Expr(expr) = &body.stmts[0].form else { panic!("an expression statement") };
        let ExprKind::Fmt(payload) = &expr.kind else { panic!("a print") };
        let args = payload.pieces.iter().filter(|piece| matches!(piece, FmtPiece::Arg { .. })).count();
        assert_eq!(args, 5, "each placeholder takes its own argument");
        assert_eq!(payload.specs.len(), 5, "and carries its own spec");
        let debug: Vec<bool> = payload.specs.iter().map(|spec| spec.debug).collect();
        assert_eq!(debug, [false, true, false, true, false]);
        let debug_only = FmtSpec { kind: FmtKind::Debug, debug: true, ..FmtSpec::default() };
        assert!(
            payload.specs.iter().all(|spec| *spec == FmtSpec::default() || *spec == debug_only),
            "a plain spec names nothing: {:?}",
            payload.specs
        );
    }

    /// A spec of nothing but spaces names nothing at all: `rustc` trims it, so
    /// `{: }` and `{:  }` print the value exactly as `{}` does.
    #[test]
    fn a_spec_of_spaces_is_the_plain_spec() {
        let (body, diags) = expand("fn f(x: i32) { println!(\"{: } {:  }\", x, x); }");
        assert!(!diags.has_errors(), "{:?}", diags.items());
        let body = body.expect("expands");
        let StmtForm::Expr(expr) = &body.stmts[0].form else { panic!("an expression statement") };
        let ExprKind::Fmt(payload) = &expr.kind else { panic!("a print") };
        assert_eq!(payload.specs.len(), 2);
        assert!(
            payload.specs.iter().all(|spec| *spec == FmtSpec::default()),
            "a trimmed spec names nothing: {:?}",
            payload.specs
        );
    }

    #[test]
    fn a_slice_pattern_carries_its_elements_and_where_its_rest_stands() {
        let parsed = parsed("fn f(s: &[i64]) { match s { [a, b, ..] => {}, [] => {} } }");
        let f = fn_of(&parsed);
        let expr = f.body.tail.as_ref().expect("the match is the body's value");
        let ExprKind::Match(payload) = &expr.kind else { panic!("a match") };
        let MatchExpr { arms, .. } = &**payload;
        assert!(matches!(&arms[0].pattern, PatTree::Slice { elems, rest: Some(2), .. } if elems.len() == 2));
        assert!(
            matches!(&arms[1].pattern, PatTree::Slice { elems, rest: None, .. } if elems.is_empty()),
            "an empty pattern has no rest"
        );
    }

    #[test]
    fn a_let_else_is_carried_as_a_pattern_binding() {
        let parsed = parsed("fn f() { let o = 1; let Some(x) = o else { return; }; }");
        let f = fn_of(&parsed);
        match &f.body.stmts[1].form {
            StmtForm::LetPat(payload) => {
                let (pattern, otherwise) = (&payload.pattern, &payload.otherwise);
                let Some(otherwise) = otherwise else { panic!("an `else` clause") };
                assert!(
                    matches!(pattern, PatTree::Variant { path, parens: true, .. } if path == &["Some".to_owned()]),
                    "{pattern:?}"
                );
                assert!(matches!(otherwise.kind, ExprKind::Block(_)), "the `else` clause is a block");
            }
            other => panic!("expected a pattern binding with an `else`, got {other:?}"),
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
        let parsed = SynFrontend::default().parse_file(FileId(0), src, &mut diags).expect("parses");
        let ItemData::Struct(s) = &parsed.items[0].data else { panic!("not a struct") };
        assert_eq!(s.name, "Greeter");
        assert_eq!(s.style, FieldsStyle::Unit);
        assert!(s.attrs.is_empty());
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
            let parsed = SynFrontend::default().parse_file(FileId(0), src, &mut diags).expect("parses");
            let ItemData::Struct(s) = &parsed.items[0].data else { panic!("not a struct") };
            assert_eq!(s.style, style, "{src}");
            assert_eq!(s.fields.len(), count, "{src}");
        }
    }

    #[test]
    fn a_crate_header_is_carried_by_name_without_its_doc_comment() {
        let src = "//! docs\n#![doc(html_root_url = \"https://docs.rs/x\")]\n#![no_std]\n#![allow(unused)]\n\nstruct A;";
        let mut diags = Diags::new();
        let parsed = SynFrontend::default().parse_file(FileId(0), src, &mut diags).expect("parses");
        assert_eq!(parsed.attrs, ["no_std", "allow"], "a `doc` attribute decides nothing and is not carried");
        let plain = "struct A;";
        let mut diags = Diags::new();
        let parsed = SynFrontend::default().parse_file(FileId(0), plain, &mut diags).expect("parses");
        assert!(parsed.attrs.is_empty());
    }

    /// An attribute on an item is carried by name, and a `#[cfg]` that does not
    /// hold means the item is not there at all. The pair is one decision: what
    /// this build reads, and what it does not see because the crate is not built
    /// that way.
    #[test]
    fn an_item_attribute_is_carried_by_name_and_a_false_cfg_drops_the_item() {
        let src = "#[inline]\n#[rustfmt::skip]\npub fn f() -> u8 { 1 }";
        let mut diags = Diags::new();
        let parsed = SynFrontend::default().parse_file(FileId(0), src, &mut diags).expect("parses");
        let ItemData::Fn(f) = &parsed.items[0].data else { panic!("not a function") };
        assert_eq!(f.attrs.list.iter().map(|a| a.path.as_str()).collect::<Vec<_>>(), ["inline", "rustfmt::skip"]);

        let mut diags = Diags::new();
        let dropped = SynFrontend::default().parse_file(FileId(0), "#[cfg(any())]\nstruct A;", &mut diags).expect("parses");
        assert!(dropped.items.is_empty(), "an item whose `cfg` does not hold does not exist");

        let kept = SynFrontend::default()
            .parse_file(FileId(0), "#[cfg(all(unix, target_pointer_width = \"64\"))]\nstruct A;", &mut diags)
            .expect("parses");
        assert_eq!(kept.items.len(), 1, "a predicate the target holds keeps the item");
    }

    /// `#[diagnostic::on_unimplemented(...)]` is read out of its token text: the
    /// options it wrote, each string decoded, and the `{…}` names it interpolates
    /// checked against the parameters the declaration can give them. A reader that
    /// returned the text unread would accept `bogus = "x"` as a message it had
    /// understood; one that refused every payload would stop serde_core, whose
    /// traits each carry one.
    #[test]
    fn the_on_unimplemented_payload_is_read_and_its_placeholders_are_checked() {
        let src = concat!(
            "#[diagnostic::on_unimplemented(\n",
            "    message = \"the trait bound `{Self}: Greet` is not satisfied\",\n",
            "    label = \"a `{{literal}}` brace\",\n",
            "    note = \"a `{K}` is carried\",\n",
            "    note = r#\"raw `{Self}`\"#,\n",
            ")]\n",
            "pub trait Greet<K> { }\n",
        );
        let mut diags = Diags::new();
        let parsed = SynFrontend::default().parse_file(FileId(0), src, &mut diags).expect("parses");
        let ItemData::Trait(t) = &parsed.items[0].data else { panic!("not a trait") };
        let attr = t.attrs.get("diagnostic::on_unimplemented").expect("the attribute is carried");
        let payload = attr.on_unimplemented().expect("the payload is the grammar the attribute has");
        assert_eq!(payload.message.as_deref(), Some("the trait bound `{Self}: Greet` is not satisfied"));
        // `{{` is the format grammar's literal brace and stays as written; decoding it
        // here would make the scanner below read one brace where the attribute wrote two.
        assert_eq!(payload.label.as_deref(), Some("a `{{literal}}` brace"), "an escaped brace is kept");
        assert_eq!(payload.notes, vec!["a `{K}` is carried".to_owned(), "raw `{Self}`".to_owned()]);
        let params = vec!["K".to_owned()];
        assert!(payload.placeholders_are_known(&params), "`Self` and `K` are the names it may use");
        assert!(!payload.placeholders_are_known(&[]), "`{{K}}` is not a parameter of a declaration that has none");

        for text in [
            "bogus = \"x\"",
            "message = 3",
            "message = \"a\", message = \"b\"",
            "message",
            "",
        ] {
            let src = format!("#[diagnostic::on_unimplemented({text})]\npub trait T {{ }}\n");
            let mut diags = Diags::new();
            let parsed = SynFrontend::default().parse_file(FileId(0), &src, &mut diags).expect("parses");
            let ItemData::Trait(t) = &parsed.items[0].data else { panic!("not a trait") };
            let attr = t.attrs.get("diagnostic::on_unimplemented").expect("the attribute is carried");
            assert!(attr.on_unimplemented().is_none(), "{src} is not the grammar this attribute has");
        }
    }

    /// The payload is the text a failed bound prints, so it has to be filled: every
    /// `{name}` stands for something at one instantiation, and a string left with a
    /// brace in it is a message printed wrongly. `{{`/`}}` are the one literal brace
    /// the grammar allows and survive as one; a placeholder the caller cannot name
    /// answers `None` rather than a half-filled message.
    #[test]
    fn an_applied_payload_fills_every_placeholder_and_refuses_the_ones_it_cannot() {
        let payload = OnUnimplemented {
            message: Some("`{Self}` cannot carry a `{K}`".to_owned()),
            label: Some("`{Self}` is not a carrier for `{K}`".to_owned()),
            notes: vec!["a `{{literal}}` and `{Self}`".to_owned()],
        };
        let named = |name: &str| match name {
            "Self" => Some("Slot".to_owned()),
            "K" => Some("u8".to_owned()),
            _ => None,
        };
        let applied = payload.applied(named).expect("every placeholder can be named");
        assert_eq!(applied.message.as_deref(), Some("`Slot` cannot carry a `u8`"));
        assert_eq!(applied.label.as_deref(), Some("`Slot` is not a carrier for `u8`"));
        assert_eq!(applied.notes, vec!["a `{literal}` and `Slot`".to_owned()], "an escaped brace is one brace");

        // A placeholder this instantiation cannot spell is `None`, never `{}` or the
        // name itself: `{K}` survives in a message that printed nothing for it.
        let open = |name: &str| (name == "Self").then(|| "Slot".to_owned());
        assert!(payload.applied(open).is_none(), "`{{K}}` cannot be left unfilled");
        let only_self = OnUnimplemented { message: Some("`{Self}` is not a carrier".to_owned()), ..OnUnimplemented::default() };
        assert_eq!(only_self.applied(open).and_then(|text| text.message).as_deref(), Some("`Slot` is not a carrier"));
    }

    /// `#[cfg_attr]` writes attributes on the item when its predicate holds and
    /// nothing when it does not, which is how `itoa` writes `no_panic`.
    #[test]
    fn cfg_attr_contributes_its_attributes_only_when_the_predicate_holds() {
        let src = "#[cfg_attr(feature = \"no-panic\", inline)]\n#[cfg_attr(target_pointer_width = \"64\", cold)]\npub fn f() -> u8 { 1 }";
        let mut diags = Diags::new();
        let parsed = SynFrontend::default().parse_file(FileId(0), src, &mut diags).expect("parses");
        let ItemData::Fn(f) = &parsed.items[0].data else { panic!("not a function") };
        assert_eq!(f.attrs.list.iter().map(|a| a.path.as_str()).collect::<Vec<_>>(), ["cold"]);

        let mut diags = Diags::new();
        let parsed = SynFrontend::new(&["feature=\"no-panic\"".to_owned()])
            .parse_file(FileId(0), src, &mut diags)
            .expect("parses");
        let ItemData::Fn(f) = &parsed.items[0].data else { panic!("not a function") };
        assert_eq!(f.attrs.list.iter().map(|a| a.path.as_str()).collect::<Vec<_>>(), ["inline", "cold"]);
    }

    #[test]
    fn a_cfg_gated_field_in_a_constant_struct_literal_is_kept_when_its_cfg_holds() {
        let src = "struct S { #[cfg(feature = \"full\")] a: u8 }\nconst N: S = S { #[cfg(feature = \"full\")] a: 1 };";
        let mut diags = Diags::new();
        let parsed = SynFrontend::new(&["feature=\"full\"".to_owned()])
            .parse_file(FileId(0), src, &mut diags)
            .expect("parses");
        let ItemData::Const(tree) = &parsed.items[1].data else { panic!("the constant") };
        let value = tree.value.as_ref().expect("an initialiser");
        let ExprKind::StructLit(literal) = &value.kind else { panic!("a struct literal") };
        assert_eq!(literal.fields.len(), 1, "a #[cfg] field that holds is written");
    }

    #[test]
    fn macro_output_parses_into_items_positioned_at_the_invocation() {
        let src = "struct Greeter;";
        let mut diags = Diags::new();
        let parsed = SynFrontend::default().parse_file(FileId(0), src, &mut diags).expect("parses");
        let at = parsed.items[0].span;
        let items = parse_items("fn main() { println!(\"hi\"); }", at, &CfgSet::host()).expect("the tokens parse");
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
            // argument count that does not match, a malformed spec (`{:x5}`, whose
            // type character is not one), an unmatched brace, a writer macro with no
            // writer, and a format argument that is not a string literal. A
            // well-formed spec is the checker's to refuse, not this phase's.
            ("fn main() { println!(\"a {}\"); }", "more format placeholders than the 0 arguments"),
            ("fn main() { println!(\"{:x5}\", 1); }", "format spec"),
            ("fn main() { println!(\"\\x7d\"); }", "unmatched `}`"),
            ("fn main() { println!(\"\\x7b\\x7d\"); }", "more format placeholders than the 0 arguments"),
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
        let err = parse_items("struct", Span::new(FileId(0), 0, 1), &CfgSet::host()).expect_err("a bare keyword is not an item");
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
            ExprKind::Fmt(payload) if matches!(payload.target, FmtTarget::Stdout) => {
                let pieces = &payload.pieces;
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
    fn a_type_alias_parses_into_its_name_parameters_and_rhs() {
        let parsed = parsed("type Pair<T> = (T, T);\ntype Unit = i64;\n");
        let (a, b) = match (&parsed.items[0].data, &parsed.items[1].data) {
            (ItemData::TypeAlias(a), ItemData::TypeAlias(b)) => (a, b),
            other => panic!("two type aliases, got {other:?}"),
        };
        assert_eq!(a.name, "Pair");
        assert_eq!(a.generics.params.iter().map(|p| p.name.clone()).collect::<Vec<_>>(), vec!["T".to_owned()]);
        assert_eq!(a.rhs, TySrc::Tuple(vec![TySrc::Named("T".to_owned()), TySrc::Named("T".to_owned())]));
        assert_eq!(b.name, "Unit");
        assert!(b.generics.params.is_empty());
        assert_eq!(b.rhs, TySrc::Int(IntTy::I64));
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
            // `*p` parses now: the checker lowers a dereference as a place read,
            // so the tree carries the operator rather than a named refusal.
            ("fn main() { let x = *p; }", "Unary(Deref"),
            // `&raw const p` / `&raw mut p` parse now, as the tree
            // `ptr::addr_of!` already built: rustc's raw borrow is the address
            // of a place without a reference in between, so the tree carries
            // the operator rather than a named refusal.
            ("fn main() { let p = 1; let y = &raw const p; }", "AddrOfRaw"),
            // `for (k, v) in …` and `for (a, b, c) in …` both parse now: a `for`
            // head is a pattern and the checker is what holds it to the item.
            ("fn main() { let x = -1i8; }", ""),
            ("fn main() { let f = async { 1 }; }", "an `async` block"),
            ("fn main() { let x = 1; let y = x.await; }", "an `.await`"),
        ] {
            let parsed = parsed(src);
            let f = fn_of(&parsed);
            let text = format!("{:?}", f.body);
            assert!(text.contains(named) || named.is_empty(), "{src}: {text}");
        }
    }
    #[test]
    fn a_for_head_is_the_pattern_it_is_written_as() {
        // `for (k, v) in &map`, `for &b in bytes`: the head is a pattern, carried
        // as one, so the checker destructures it with the binder `match` uses
        // instead of the loop taking names apart itself.
        let pair = parsed("fn main() { for (k, v) in &m {} }");
        let text = format!("{:?}", fn_of(&pair).body);
        assert!(text.contains("Tuple"), "{text}");
        assert!(text.contains("\"k\""), "{text}");
        assert!(text.contains("\"v\""), "{text}");

        let by_reference = parsed("fn main() { for &b in bytes {} }");
        let text = format!("{:?}", fn_of(&by_reference).body);
        assert!(text.contains("Reference"), "{text}");
        assert!(text.contains("\"b\""), "{text}");
    }

    #[test]
    fn a_definition_with_no_invocation_is_a_row_and_nothing_else() {
        let (items, diags) = expand_all("macro_rules! unused { () => { } }\nfn main() { }\n");
        assert!(!diags.has_errors(), "{:?}", diags.items());
        assert_eq!(items.len(), 2, "the definition and the function, and nothing the definition produced");
        assert_eq!(items[0].kind, ItemKind::MacroDef);
    }

    #[test]
    fn an_item_level_call_expands_to_the_items_its_arm_writes() {
        let (items, diags) = expand_all(
            "macro_rules! one { ($name:ident, $value:expr) => { fn $name() -> i64 { $value } } }\none!(answer, 42);\nfn main() { }\n",
        );
        assert!(!diags.has_errors(), "{:?}", diags.items());
        let made = items.iter().find(|item| item.origin.is_some()).expect("the produced item carries where it came from");
        let ItemData::Fn(f) = &made.data else { panic!("an item-level macro produced {:?}", made.kind) };
        assert_eq!(f.name, "answer");
        assert!(made.origin.as_deref().unwrap().contains("one!"), "{:?}", made.origin);
    }

    #[test]
    fn a_call_in_a_body_expands_before_the_body_is_read_again() {
        let (items, diags) = expand_all("macro_rules! seven { () => { 7 } }\nfn main() { let x = seven!(); }\n");
        assert!(!diags.has_errors(), "{:?}", diags.items());
        assert_eq!(init_int(&body_of(&items, "main"), 0), 7);
    }

    /// The prelude macros are built from the invocation's own tokens, so an
    /// invocation written inside one of their arguments used to survive the walk
    /// and reach the checker, which reads a surviving invocation as a bug in this
    /// compiler (`BUSTY001`). Every shape below is one the fragment walk covers,
    /// and a `Macro` node left anywhere in the expanded body is the defect back.
    /// `matches!`'s scrutinee and `vec!`'s elements are the two a walk over the
    /// parsed argument list cannot reach.
    #[test]
    fn a_std_macro_inside_a_prelude_macro_is_expanded_before_the_checker_sees_it() {
        let (items, diags) = expand_all(
            "macro_rules! seven { () => { 7 } }\n\
             fn main() {\n\
             \x20   assert_eq!(format!(\"{}\", 1 + 1).len(), 1);\n\
             \x20   assert!(matches!(1, 1));\n\
             \x20   assert!(matches!(seven!(), 7));\n\
             \x20   let v = vec![concat!(\"a\", \"b\")];\n\
             \x20   let w = vec![seven!(), 2];\n\
             }\n",
        );
        assert!(!diags.has_errors(), "{:?}", diags.items());
        let body = body_of(&items, "main");
        let written = format!("{body:?}");
        assert!(!written.contains("Macro("), "an invocation survived the walk: {written}");
        assert!(written.contains("Fmt("), "the nested `format!` was not expanded: {written}");
    }

    /// A prelude macro that expands to itself is refused at the depth bound with a
    /// diagnostic naming it, never walked without end. The bound is reachable
    /// without `macro_rules!` because the fragment walk itself is bounded.
    #[test]
    fn a_prelude_macro_that_expands_to_itself_stops_at_the_bound() {
        let depth = macro_rules::RECURSION_LIMIT + 72;
        let src = format!(
            "fn main() {{\n    {}\n}}\n",
            format!("{}true{}", "assert!(".repeat(depth), ")".repeat(depth))
        );
        let diags = expand_on_a_worker_stack(Box::leak(src.into_boxed_str()));
        let message = diags.iter().map(|(_, m)| m.clone()).collect::<Vec<_>>().join("\n");
        assert!(message.contains("the macro `assert!` reached this build's expansion depth"), "{message}");
        assert_eq!(diags[0].0, Some(busty_diag::Code::MACRO_FAILED));
    }

    #[test]
    fn a_statement_expansion_may_be_several_statements() {
        let (items, diags) =
            expand_all("macro_rules! two { () => { let a = 1; let b = 2; } }\nfn main() { two!(); }\n");
        assert!(!diags.has_errors(), "{:?}", diags.items());
        let body = body_of(&items, "main");
        assert_eq!(body.stmts.len(), 2, "{:?}", body.stmts);
        assert_eq!(init_int(&body, 0), 1);
        assert_eq!(init_int(&body, 1), 2);
    }

    /// A `use dep::name;` binds a dependency's `#[macro_export]` macro for the
    /// whole module, and `use dep::name as other;` binds it under the name the
    /// import writes — the arms stay the dependency's.
    #[test]
    fn an_import_binds_a_dependency_macro_under_the_name_the_import_writes() {
        let source = "use dep::shout as yell;\nyell!(seven);\nfn main() {}\n";
        let defs = vec![("shout".to_owned(), "($e:ident) => { pub fn $e() -> i64 { 1 } }".to_owned())];
        let mut diags = Diags::new();
        let mut parsed = parsed(source);
        let mut engine = BuiltinExpansion::default();
        engine.import_macros("dep", &defs);
        engine.expand_file(&mut parsed.items, &mut diags);
        assert!(!diags.has_errors(), "{:?}", diags.items().iter().map(|d| d.message.clone()).collect::<Vec<_>>());
        let wrote_seven = parsed.items.iter().any(|item| {
            matches!(&item.data, ItemData::Fn(f) if f.name == "seven")
        });
        assert!(wrote_seven, "the expansion wrote the function: {:?}", parsed.items.len());
    }

    /// Expand a whole file with a dependency's macros handed to the engine first,
    /// and every body in it expanded the way the item pass re-reads one — module
    /// bodies included, because that is where an imported macro is called.
    fn expand_with_imports(src: &str, krate: &str, macros: &[(&str, &str)]) -> (Vec<ItemTree>, Diags) {
        fn walk(engine: &mut BuiltinExpansion, src: &str, items: &mut [ItemTree], diags: &mut Diags) {
            for item in items.iter_mut() {
                let scope = item.scope.clone();
                match &mut item.data {
                    ItemData::Fn(f) => {
                        engine.set_scope(scope);
                        let source_body = match f.body_span.as_deref().copied() {
                            Some(span) => {
                                let slice = &src[span.lo as usize..span.hi as usize];
                                let mut body = parse_body(span.file, slice, span.lo, diags).expect("the body re-reads");
                                rebase_body(&mut body, span.lo);
                                body
                            }
                            None => f.body.clone(),
                        };
                        if let Some(body) = engine.expand_body(&source_body, diags) {
                            f.body = body;
                        }
                    }
                    ItemData::Mod(tree) => {
                        if let Some(nested) = &mut tree.items {
                            walk(engine, src, nested, diags);
                        }
                    }
                    _ => {}
                }
            }
        }
        let mut diags = Diags::new();
        let mut parsed = parsed(src);
        let mut engine = BuiltinExpansion::default();
        let owned: Vec<(String, String)> =
            macros.iter().map(|(name, body)| ((*name).to_owned(), (*body).to_owned())).collect();
        engine.import_macros(krate, &owned);
        engine.expand_file(&mut parsed.items, &mut diags);
        walk(&mut engine, src, &mut parsed.items, &mut diags);
        (parsed.items, diags)
    }

    /// Two modules importing one macro each bind their own copy: a later `use` in a
    /// sibling module must not shadow the earlier module's binding. A `use` written
    /// inside a block binds for that block, and not past it.
    #[test]
    fn each_module_and_each_block_binds_its_own_import() {
        let defs = [("shout", "($e:expr) => { $e + 1 }")];
        let both_modules = "mod first { use dep::shout; pub fn f() -> i64 { shout!(1) } }\n\
                            mod second { use dep::shout; pub fn f() -> i64 { shout!(2) } }\n\
                            fn in_a_block() -> i64 { use dep::shout; shout!(3) }\n";
        let (_, diags) = expand_with_imports(both_modules, "dep", &defs);
        let written: Vec<String> = diags.items().iter().map(|d| d.message.clone()).collect();
        assert!(written.is_empty(), "{written:?}");

        // The block's binding is gone once the block is: a call after it is the
        // same "cannot find" it would be without the import.
        let leaky = "fn in_a_block() -> i64 { use dep::shout; shout!(3) }\n\
                     fn outside() -> i64 { shout!(9) }\n";
        let (_, diags) = expand_with_imports(leaky, "dep", &defs);
        let written: Vec<String> = diags.items().iter().map(|d| d.message.clone()).collect();
        assert_eq!(written.len(), 1, "{written:?}");
        assert!(written[0].contains("`shout!` is not defined"), "{written:?}");
    }

    /// An import of a name the dependency exports no macro by is not this file's
    /// mistake: a call of it names the import rather than blaming a definition the
    /// file never wrote.
    #[test]
    fn a_call_of_a_macro_the_dependency_does_not_export_names_the_import() {
        let source = "use dep::hush;\nhush!(1);\nfn main() {}\n";
        let defs = vec![("shout".to_owned(), "() => { 7 }".to_owned())];
        let mut diags = Diags::new();
        let mut parsed = parsed(source);
        let mut engine = BuiltinExpansion::default();
        engine.import_macros("dep", &defs);
        engine.expand_file(&mut parsed.items, &mut diags);
        let written: Vec<String> = diags.items().iter().map(|d| d.message.clone()).collect();
        assert!(
            written.iter().any(|m| m.contains("is imported from crate `dep`, and `dep` exports no macro by that name")),
            "{written:?}"
        );
    }

    /// `#[macro_export]` puts a name in the crate root's macro namespace, which is
    /// not textual scope: a call above the definition reaches it, and the image a
    /// dependent reads carries the arms whatever order the file wrote them in.
    #[test]
    fn an_exported_macro_is_in_scope_above_its_definition_and_carried_whole() {
        let source = "loud!(made);\n#[macro_export]\nmacro_rules! loud {\n    ($e:ident) => { pub fn $e() -> i64 { 7 } }\n}\nfn main() {}\n";
        let mut diags = Diags::new();
        let mut parsed = parsed(source);
        let mut engine = BuiltinExpansion::default();
        engine.expand_file(&mut parsed.items, &mut diags);
        assert!(!diags.has_errors(), "{:?}", diags.items().iter().map(|d| d.message.clone()).collect::<Vec<_>>());
        assert!(parsed.items.iter().any(|item| matches!(&item.data, ItemData::Fn(f) if f.name == "made")));
        let carried = engine.exported_macros();
        assert_eq!(carried.len(), 1, "{carried:?}");
        assert_eq!(carried[0].0, "loud");
        assert!(carried[0].1.contains("$ e : ident"), "the arms are the written ones: {}", carried[0].1);
    }

    #[test]
    fn a_call_above_its_definition_names_nothing_and_says_so() {
        let (_, diags) = expand_all("fn main() { seven!(); }\nmacro_rules! seven { () => { 7 } }\n");
        let written: Vec<String> = diags.items().iter().map(|d| d.message.clone()).collect();
        assert!(
            written.iter().any(|m| m.contains("used before its `macro_rules!` definition")),
            "{written:?}"
        );
        assert_eq!(diags.items()[0].code, Some(busty_diag::Code::UNSUPPORTED));
    }

    /// `token_bytes` and `drop_tokens` are two halves of one contract, and the
    /// contract is about the **item** tree: every field of it that holds a token
    /// stream is counted by one and released by the other. A body is outside it —
    /// a macro invocation written in one keeps its tokens, stamped at the call site,
    /// for the phases that read them back — so this asserts that an item-level
    /// holder is counted and then released, not that the finished tree holds no
    /// token stream at all. A field taught to only one of the two leaks the parse's
    /// copy of the source for the rest of the compile, which is what
    /// `ImplTree::macro_items` did until the piece-parse differential caught it.
    #[test]
    fn every_field_that_holds_tokens_is_counted_and_then_released() {
        for (what, src) in [
            ("an item-level invocation", "macro_rules! m { () => { fn f() {} } }\nm!(1, 2, 3);\n"),
            ("a `macro_rules!` definition", "macro_rules! m { () => { 1 } }\n"),
            ("an `impl` block's invocation", "macro_rules! m { () => { fn f(&self) {} } }\nstruct S;\nimpl S { m!(1, 2, 3); }\n"),
            ("a module's invocation", "mod a { macro_rules! m { () => { fn f() {} } } m!(1, 2, 3); }\n"),
        ] {
            let mut parsed = parsed(src);
            let held = token_bytes(&parsed.items);
            assert!(held > 0, "{what}: the parse holds tokens and `token_bytes` counted none of them");
            drop_tokens(&mut parsed.items);
            assert_eq!(token_bytes(&parsed.items), 0, "{what}: `drop_tokens` left a token stream behind, so `token_bytes` and it disagree about a field");
            // The instrument is one reading of the contract and the printed tree is
            // the other: a field taught to neither would keep the parse's copy of the
            // source with the instrument reporting nothing. No body in these rows
            // invokes a macro, so no retained body stream can show up here and a
            // stream that survives is an item field — a released one prints as
            // `TokenStream []`, one line.
            let printed = format!("{:#?}", parsed.items);
            assert!(
                !printed.contains("TokenStream [\n"),
                "{what}: `drop_tokens` left a token stream behind that `token_bytes` does not count either"
            );
        }
    }

    /// An `impl` block's macro item writes items of that block, not a list of its
    /// own: the invocation is gone from the tree afterwards and what it wrote is
    /// where a written method or associated type sits, which is what gives it the
    /// block's namespace and the block's duplicate rule.
    #[test]
    fn a_macro_item_inside_an_impl_writes_that_blocks_items() {
        let src = "macro_rules! parts { () => { type Item = i64; fn get(&self) -> i64 { 1 } } }\n\
                   struct S;\n\
                   impl S { parts!(); }\n";
        let (items, diags) = expand_all(src);
        assert!(!diags.has_errors(), "{:?}", diags.items());
        let Some(ItemData::Impl(tree)) = items.iter().map(|item| &item.data).find(|data| matches!(data, ItemData::Impl(_)))
        else {
            panic!("the impl block")
        };
        assert!(tree.macro_items.is_empty(), "the invocation is replaced by what it wrote");
        assert_eq!(tree.methods.iter().map(|method| method.name.as_str()).collect::<Vec<_>>(), ["get"]);
        assert_eq!(tree.assoc_types.iter().map(|assoc| assoc.name.as_str()).collect::<Vec<_>>(), ["Item"]);
    }

    /// The other order. A `macro_rules!` is in scope only for the code after the
    /// definition that writes it, and an `impl` item's invocation is code like any
    /// other: the block written above the definition expands to nothing and says
    /// so, where a block below it would have written the method.
    #[test]
    fn an_impl_item_written_above_its_definition_is_out_of_scope() {
        let src = "struct S;\nimpl S { parts!(); }\nmacro_rules! parts { () => { fn get(&self) -> i64 { 1 } } }\n";
        let (items, diags) = expand_all(src);
        let written: Vec<String> = diags.items().iter().map(|diag| diag.message.clone()).collect();
        assert!(written.iter().any(|m| m.contains("is not in scope where it is used")), "{written:?}");
        assert_eq!(diags.items()[0].code, Some(busty_diag::Code::UNSUPPORTED));
        let Some(ItemData::Impl(tree)) = items.iter().map(|item| &item.data).find(|data| matches!(data, ItemData::Impl(_)))
        else {
            panic!("the impl block")
        };
        assert!(tree.methods.is_empty(), "an invocation out of scope writes nothing");
    }

    /// A macro name that arrives through a `use` is not a definition written later
    /// in the file, and the refusal has to say so: a crate told "expands only after
    /// the definition" looks for a definition that was never going to be there.
    /// serde_json is the program this sentence met — `use
    /// serde::forward_to_deserialize_any;` at `src/de.rs:17` beside seven
    /// `forward_to_deserialize_any! { … }` calls in the same file — and no
    /// single-file corpus case can carry a dependency, so the expander's own test
    /// is where the sentence is pinned.
    #[test]
    fn a_macro_name_brought_in_by_a_use_is_refused_as_an_import() {
        let src = "use serde::forward_to_deserialize_any;\n\
                   struct S;\n\
                   impl S { forward_to_deserialize_any! { bool i64 } }\n";
        let (items, diags) = expand_all(src);
        let written: Vec<String> = diags.items().iter().map(|diag| diag.message.clone()).collect();
        assert!(
            written
                .iter()
                .any(|m| m.contains("arrives through `use serde::forward_to_deserialize_any;`")),
            "{written:?}"
        );
        assert!(
            written.iter().all(|m| !m.contains("only after the definition")),
            "an imported name is not a definition-order mistake: {written:?}"
        );
        assert_eq!(diags.items()[0].code, Some(busty_diag::Code::UNSUPPORTED));
        let Some(ItemData::Impl(tree)) = items.iter().map(|item| &item.data).find(|data| matches!(data, ItemData::Impl(_)))
        else {
            panic!("the impl block")
        };
        assert!(tree.methods.is_empty(), "an unresolved macro writes nothing");
    }

    #[test]
    fn an_invocation_no_arm_accepts_is_a_coded_diagnostic_naming_the_macro() {
        let (_, diags) = expand_all("macro_rules! m { () => { 1 } }\nfn main() { m!(2); }\n");
        let message = diags.items().iter().map(|d| d.message.clone()).collect::<Vec<_>>().join("\n");
        assert!(message.contains("the macro `m!` has no rule matching"), "{message}");
        assert_eq!(diags.items()[0].code, Some(busty_diag::Code::MACRO_FAILED));
    }

    #[test]
    fn a_macro_that_expands_to_itself_stops_at_the_depth_bound_and_names_itself() {
        // 128 levels of expansion on a worker stack, as the doubling case below is:
        // a test thread's 2 MiB is less than the driver's own, and the bound is
        // about the expansion, not about which stack it ran on.
        let diags = expand_on_a_worker_stack(
            "macro_rules! echo { ($($t:tt)*) => { echo!($($t)*) } }\nfn main() { let x = echo!(); }\n",
        );
        let message = diags.iter().map(|(_, m)| m.clone()).collect::<Vec<_>>().join("\n");
        assert!(message.contains("the macro `echo!` reached this build's expansion depth"), "{message}");
        assert_eq!(diags[0].0, Some(busty_diag::Code::MACRO_FAILED));
    }

    #[test]
    fn a_macro_that_doubles_its_own_arguments_is_bounded_and_reported_once() {
        // The failure this bound exists for: the invocation count rises by one per
        // level while the token stream doubles, so the count bound alone let this
        // exhaust the machine.
        let errors = expand_on_a_worker_stack(
            "macro_rules! grow { ($($t:tt)*) => { grow!($($t)* $($t)*) } }\nfn main() { let x = grow!(1); }\n",
        )
        .into_iter()
        .filter(|(code, _)| code.is_some())
        .collect::<Vec<_>>();
        assert_eq!(errors.len(), 1, "one refusal, not one per level: {errors:?}");
        assert_eq!(errors[0].0, Some(busty_diag::Code::MACRO_FAILED));
        assert!(errors[0].1.contains("tokens"), "{}", errors[0].1);
    }

    #[test]
    fn a_branching_macro_refuses_once_not_once_per_branch() {
        let errors = expand_on_a_worker_stack(
            "macro_rules! grow { ($($t:tt)*) => { f(grow!($($t)*), grow!($($t)*)) } }\nfn main() { let x = grow!(1); }\n",
        )
        .into_iter()
        .filter(|(code, _)| code.is_some())
        .collect::<Vec<_>>();
        assert_eq!(errors.len(), 1, "{errors:?}");
    }

    #[test]
    fn a_definition_shadows_the_builtin_of_the_same_name() {
        let (items, diags) = expand_all("macro_rules! println { ($x:expr) => { 42 } }\nfn main() { let x = println!(1); }\n");
        assert!(!diags.has_errors(), "{:?}", diags.items());
        assert_eq!(init_int(&body_of(&items, "main"), 0), 42);
    }

    #[test]
    fn a_local_the_expansion_writes_is_renamed_so_it_cannot_shadow_the_caller() {
        // rustc keeps the two `x`s apart by hygiene and prints 1. This build
        // renames the transcriber's `x` per expansion, so the caller's `x` is
        // still 1 after the call.
        let (items, diags) = expand_all(
            "macro_rules! own { () => { let x = 100; } }\nfn main() { let x = 1; own!(); println!(\"{}\", x); }\n",
        );
        assert!(!diags.has_errors(), "{:?}", diags.items());
        let body = body_of(&items, "main");
        let StmtForm::Let(payload) = &body.stmts[1].form else {
            panic!("the expansion's `let`: {:?}", body.stmts[1])
        };
        let shadowed = &payload.name;
        assert_ne!(shadowed, "x", "the transcriber's binding is renamed, not the caller's name");
        let StmtForm::Let(payload) = &body.stmts[0].form else { panic!("the caller's `let`") };
        let caller = &payload.name;
        assert_eq!(caller, "x", "the caller's own binding keeps its name");
    }

    #[test]
    fn a_transcriber_local_and_the_call_site_name_no_longer_collide() {
        // The caller's `$e` is `x`; rustc resolves it at the call site (1), and so
        // does this build now that the transcriber's `x` is renamed.
        let (items, diags) = expand_all(
            "macro_rules! with_x { ($e:expr) => {{ let x = 7; $e }} }\nfn main() { let x = 1; println!(\"{}\", with_x!(x)); }\n",
        );
        assert!(!diags.has_errors(), "{:?}", diags.items());
        assert_eq!(body_of(&items, "main").stmts.len(), 2);
    }

    /// `if let` is a `match` by the time anything downstream sees it, and the
    /// `else` is the arm its pattern does not cover: one clause becomes a pattern
    /// arm and an `_` arm, and the then-block is the first arm's body.
    #[test]
    fn an_if_let_is_the_match_it_means() {
        let parsed = parsed("fn main() { if let Some(x) = o { x } else { 0 }; }\n");
        let body = &fn_of(&parsed).body;
        let StmtForm::Expr(expr) = &body.stmts[0].form else { panic!("the statement: {:?}", body.stmts[0]) };
        let ExprKind::Match(payload) = &expr.kind else { panic!("`if let` lowered to {:?}", expr.kind) };
        let MatchExpr { arms, .. } = &**payload;
        assert_eq!(arms.len(), 2, "one pattern arm and the `_` arm");
        assert!(matches!(arms[1].pattern, PatTree::Wild), "the `else` is the wildcard arm: {:?}", arms[1]);
        assert!(matches!(arms[0].body.kind, ExprKind::Block(_)), "the then-block is the arm's body");
    }

    /// A let-chain clause is carried to both clauses' else slots, which is what
    /// makes `if let A = x && cond { … } else { … }` leave on either failure.
    #[test]
    fn a_let_chain_is_one_condition_with_the_else_on_both_clauses() {
        let parsed = parsed("fn main() { if let Some(x) = o && x > 1 { x } else { 0 }; }\n");
        let body = &fn_of(&parsed).body;
        let StmtForm::Expr(expr) = &body.stmts[0].form else { panic!("the statement: {:?}", body.stmts[0]) };
        let ExprKind::Match(payload) = &expr.kind else { panic!("the chain lowered to {:?}", expr.kind) };
        let MatchExpr { arms, .. } = &**payload;
        // The last clause's match sits in the first arm's block, as its tail.
        let ExprKind::Block(then) = &arms[0].body.kind else { panic!("the first arm: {:?}", arms[0]) };
        let tail = then.tail.as_ref().expect("the chained clause is the block's tail");
        assert!(matches!(tail.kind, ExprKind::If(_)), "the second clause is an `if` on the binding: {:?}", tail.kind);
        assert!(matches!(arms[1].pattern, PatTree::Wild));
    }

    /// The `let` of an `if let` written in a `macro_rules!` transcriber binds only
    /// inside the then-block, so it is left as written: renaming it the way a
    /// `let` statement's binding is renamed would rename the pattern and leave the
    /// block's uses of it unrenamed, which no longer resolves.
    #[test]
    fn an_if_let_clause_a_transcriber_writes_keeps_its_binding_name() {
        let (items, diags) = expand_all(
            "macro_rules! see { ($e:expr) => {{ let o: bool = $e; if let Some(x) = o { x } else { 0 } }} }\nfn main() { see!(true); }\n",
        );
        let message = diags.items().iter().map(|d| d.message.clone()).collect::<Vec<_>>().join("\n");
        assert!(!diags.has_errors(), "{message}");
        let StmtForm::Expr(expr) = &body_of(&items, "main").stmts[0].form else { panic!("the call") };
        let ExprKind::Block(expansion) = &expr.kind else { panic!("the expansion: {:?}", expr.kind) };
        let clause = expansion.tail.as_ref().expect("the `if let` is the block's value");
        let ExprKind::Match(payload) = &clause.kind else { panic!("the `if let` lowered to {:?}", clause.kind) };
        let MatchExpr { arms, .. } = &**payload;
        let PatTree::Variant { args, .. } = &arms[0].pattern else { panic!("`Some(x)`: {:?}", arms[0].pattern) };
        let PatTree::Binding { name, .. } = &args[0] else { panic!("the payload binding: {:?}", args[0]) };
        assert_eq!(name, "x", "the clause's binding keeps the name the transcriber wrote");
    }

    #[test]
    fn a_pattern_variant_path_is_not_a_binding() {
        // `Slot::Filled` is a path, and `2` a literal: neither is a local, so the
        // call expands even though the caller writes `2` as well.
        let (_, diags) = expand_all(
            "macro_rules! classify { ($p:pat) => { match 2 { $p => 1, _ => 0 } }; }\nfn main() { println!(\"{}\", classify!(2)); }\n",
        );
        assert!(!diags.has_errors(), "{:?}", diags.items());
    }

    #[test]
    fn a_local_the_expansion_writes_that_the_call_never_names_is_a_plain_expansion() {
        let (items, diags) = expand_all(
            "macro_rules! with_seven { ($e:expr) => {{ let local = 7; local + $e }} }\nfn main() { let x = with_seven!(1); }\n",
        );
        assert!(!diags.has_errors(), "{:?}", diags.items());
        assert_eq!(body_of(&items, "main").stmts.len(), 1);
    }

    /// The struct an expansion test names, read out of the expanded items.
    fn struct_fields<'a>(items: &'a [ItemTree], name: &str) -> &'a [FieldTree] {
        let item = items
            .iter()
            .find(|item| item.kind == ItemKind::Struct && names(item, name))
            .unwrap_or_else(|| panic!("the struct `{name}`: {:?}", items.iter().map(|i| i.kind).collect::<Vec<_>>()));
        let ItemData::Struct(tree) = &item.data else { panic!("a struct's tree") };
        &tree.fields
    }

    fn names(item: &ItemTree, name: &str) -> bool {
        match &item.data {
            ItemData::Struct(tree) => tree.name == name,
            _ => false,
        }
    }

    #[test]
    fn a_type_position_invocation_inside_a_generic_argument_is_expanded() {
        // `syn`'s `named: Punctuated<Field, Token![,]>`: the invocation is the
        // applied type's *argument*, so a walk over the type's head never reaches it.
        let (items, diags) = expand_all(
            "macro_rules! token { [,] => { comma }; }\nstruct comma;\nstruct held { p: Option<token![,]> }\nfn main() { }\n",
        );
        assert!(!diags.has_errors(), "{:?}", diags.items());
        assert_eq!(
            struct_fields(&items, "held")[0].ty,
            TySrc::App { name: "Option".to_owned(), args: vec![TySrc::Named("comma".to_owned())] }
        );
    }

    #[test]
    fn a_type_position_invocation_inside_a_tuple_type_is_expanded() {
        // `syn`'s `discriminant: Option<(Token![=], Expr)>`: two levels down, the
        // tuple's first element, itself inside a generic argument.
        let (items, diags) = expand_all(
            "macro_rules! token { [=] => { eq }; }\nstruct eq;\nstruct held { p: Option<(token![=], u8)> }\nfn main() { }\n",
        );
        assert!(!diags.has_errors(), "{:?}", diags.items());
        assert_eq!(
            struct_fields(&items, "held")[0].ty,
            TySrc::App {
                name: "Option".to_owned(),
                args: vec![TySrc::Tuple(vec![TySrc::Named("eq".to_owned()), TySrc::Int(IntTy::U8)])],
            }
        );
    }

    #[test]
    fn an_invocation_whose_expansion_is_not_a_type_still_refuses_in_type_position() {
        // The widening is over the positions the walk *reads*, never over what it
        // accepts: a macro that writes a statement expands to tokens that are not a
        // type, and the field keeps the spelling that refuses it.
        let (items, diags) = expand_all(
            "macro_rules! statement { [] => { let x = 1; }; }\nstruct held { p: Option<statement![]> }\nfn main() { }\n",
        );
        assert!(!diags.has_errors(), "{:?}", diags.items());
        assert!(
            matches!(
                &struct_fields(&items, "held")[0].ty,
                TySrc::App { args, .. } if matches!(args.as_slice(), [TySrc::Unsupported(_)])
            ),
            "left as written: {:?}",
            struct_fields(&items, "held")[0].ty
        );
    }

    #[test]
    fn an_invocation_no_rule_matches_still_refuses_inside_a_generic_argument() {
        let (_, diags) = expand_all(
            "macro_rules! token { [,] => { u8 }; }\nstruct held { p: Option<token![nosuch]> }\nfn main() { }\n",
        );
        assert!(diags.has_errors(), "an argument no rule matches is not an expansion");
    }

    #[test]
    fn a_module_a_macro_writes_is_expanded_like_a_written_one() {
        let (items, diags) = expand_all(
            "macro_rules! def_fn { ($name:ident, $v:expr) => { fn $name() -> i64 { $v } }; }\nmacro_rules! gen_mod { () => { mod generated { def_fn!(seven, 7); } }; }\ngen_mod!();\nfn main() { }\n",
        );
        assert!(!diags.has_errors(), "{:?}", diags.items());
        let module = items.iter().find(|item| item.kind == ItemKind::Mod).expect("the produced module");
        let ItemData::Mod(tree) = &module.data else { panic!() };
        let nested = tree.items.as_ref().expect("an inline module");
        assert!(
            nested.iter().any(|item| matches!(&item.data, ItemData::Fn(f) if f.name == "seven")),
            "the call inside the produced module expanded: {nested:?}"
        );
    }

    #[test]
    fn a_module_declaration_a_macro_writes_is_read_from_its_file() {
        // `serde`'s `crate_root!` emits `mod de;` after the parse phase ran, so the
        // file has to be read during expansion. `generated.rs` beside the crate root
        // is that file, and its item is the produced module's.
        let dir = scratch_dir("macro-mod");
        std::fs::write(dir.join("generated.rs"), "pub fn from_file() -> i64 { 1 }\n").expect("the module file");
        let root = dir.join("lib.rs");
        std::fs::write(&root, "").expect("the crate root");
        let src = "macro_rules! decl { ($name:ident) => { mod $name; }; }\ndecl!(generated);\n";
        let mut diags = Diags::new();
        let mut file = SynFrontend::default().parse_file(FileId(0), src, &mut diags).expect("the root parses");
        let mut engine = BuiltinExpansion::default();
        engine.set_crate_root(Some(&root));
        engine.expand_file(&mut file.items, &mut diags);
        let message = diags.items().iter().map(|d| d.message.clone()).collect::<Vec<_>>().join("\n");
        assert!(!diags.has_errors(), "{message}");
        let module = file
            .items
            .iter()
            .find(|item| matches!(&item.data, ItemData::Mod(m) if m.name == "generated"))
            .expect("the produced module");
        let ItemData::Mod(tree) = &module.data else { panic!() };
        let nested = tree.items.as_ref().expect("the file's items");
        assert!(
            nested.iter().any(|item| matches!(&item.data, ItemData::Fn(f) if f.name == "from_file")),
            "the file's item is the module's: {nested:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_module_a_macro_writes_with_no_file_is_refused_by_name() {
        let dir = scratch_dir("macro-mod-missing");
        let root = dir.join("lib.rs");
        std::fs::write(&root, "").expect("the crate root");
        let src = "macro_rules! decl { ($name:ident) => { mod $name; }; }\ndecl!(generated);\n";
        let mut diags = Diags::new();
        let mut file = SynFrontend::default().parse_file(FileId(0), src, &mut diags).expect("the root parses");
        let mut engine = BuiltinExpansion::default();
        engine.set_crate_root(Some(&root));
        engine.expand_file(&mut file.items, &mut diags);
        let message = diags.items().iter().map(|d| d.message.clone()).collect::<Vec<_>>().join("\n");
        assert!(message.contains("file not found for module `generated`"), "{message}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_definition_below_the_mod_that_reaches_the_call_is_named_as_such() {
        // `mod child;` before the definition: textual scope is the rest of the
        // file, so `child` — a module of its own file — is outside it. rustc
        // refuses the same program with "cannot find macro `across` in this
        // scope".
        let dir = scratch_dir("macro-mod-before-def");
        let root = dir.join("lib.rs");
        std::fs::write(dir.join("child.rs"), "across!();\n").expect("the child module");
        std::fs::write(&root, "mod child;\nmacro_rules! across { () => { 1 }; }\n").expect("the crate root");
        let mut diags = Diags::new();
        let mut file = SynFrontend::default()
            .parse_file(FileId(0), "mod child;\nmacro_rules! across { () => { 1 }; }\n", &mut diags)
            .expect("the root parses");
        let mut engine = BuiltinExpansion::default();
        engine.set_crate_root(Some(&root));
        engine.expand_file(&mut file.items, &mut diags);
        let message = diags.items().iter().map(|d| d.message.clone()).collect::<Vec<_>>().join("\n");
        assert!(message.contains("is not in scope where it is used"), "{message}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_definition_above_the_mod_reaches_its_file_module() {
        // The same two files with the two lines the other way round: a
        // `macro_rules!` written before `mod child;` is in textual scope inside
        // `child`, whatever file the module's items are written in.
        let dir = scratch_dir("macro-mod-after-def");
        let root = dir.join("lib.rs");
        std::fs::write(dir.join("child.rs"), "across!();\n").expect("the child module");
        std::fs::write(&root, "macro_rules! across { () => { fn f() {} }; }\nmod child;\n").expect("the crate root");
        let mut diags = Diags::new();
        let mut file = SynFrontend::default()
            .parse_file(FileId(0), "macro_rules! across { () => { fn f() {} }; }\nmod child;\n", &mut diags)
            .expect("the root parses");
        let mut engine = BuiltinExpansion::default();
        engine.set_crate_root(Some(&root));
        engine.expand_file(&mut file.items, &mut diags);
        let message = diags.items().iter().map(|d| d.message.clone()).collect::<Vec<_>>().join("\n");
        assert!(message.is_empty(), "{message}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_macro_this_build_cannot_expand_is_still_refused_by_name() {
        // `vec!` is a prelude macro this build expands (`PRELUDE_MACROS`), so
        // the unexpandable-macro refusal is exercised with a name no prelude
        // declares instead.
        let (_, diags) = expand_all("fn main() { println!(\"x\"); no_such_macro![1, 2]; }\n");
        assert!(diags.has_errors());
        assert_eq!(diags.items()[0].code, Some(busty_diag::Code::UNSUPPORTED));
    }

    /// `env!` folds to the variable's value, not to its own argument: the name is
    /// what the macro reads, and returning it was a real defect the cargo-level
    /// check caught (`BUILD_TAG` printed instead of `from-script`).
    #[test]
    fn env_reads_the_variable_it_names() {
        let tokens: proc_macro2::TokenStream = "\"PATH\"".parse().expect("a literal");
        match literal_macro("env", &tokens) {
            LiteralMacro::Value(value) => assert_eq!(Some(value), std::env::var("PATH").ok()),
            other => panic!("env! folded to {other:?}"),
        }
        let tokens: proc_macro2::TokenStream = "\"BUSTY_SURELY_UNSET_VARIABLE\"".parse().expect("a literal");
        assert!(matches!(literal_macro("env", &tokens), LiteralMacro::Missing(name) if name == "BUSTY_SURELY_UNSET_VARIABLE"));
    }

    /// A directory of this build's own for a test that needs a real file on disk,
    /// named after the test so two of them cannot share one. The caller removes it.
    fn scratch_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("busty-include-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        dir
    }

    /// `include!` is a textual splice: the file's items are the crate's items, in
    /// the module and the place the invocation was written.
    #[test]
    fn an_include_splices_the_files_items_where_it_stands() {
        let dir = scratch_dir("splice");
        let generated = dir.join("generated.rs");
        std::fs::write(&generated, "pub fn seven() -> i64 { 7 }\n").expect("the generated file");
        let src = format!("include!(\"{}\");\nfn main() -> i64 {{ seven() }}\n", generated.display());
        let (items, diags) = expand_all(&src);
        let message = diags.items().iter().map(|d| d.message.clone()).collect::<Vec<_>>().join("\n");
        assert!(!diags.has_errors(), "{message}");
        let names: Vec<&str> = items
            .iter()
            .filter_map(|item| match &item.data {
                ItemData::Fn(f) => Some(f.name.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(names, ["seven", "main"], "the file's items are the crate's, in place");
        assert_eq!(
            items[0].origin.as_ref().map(|s| s.as_str()),
            Some(format!("`include!(\"{}\")`", generated.display()).as_str()),
            "an item the file wrote names the include that wrote it"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A `macro_rules!` an included file defines is in scope for the rest of the
    /// including file, which is what a textual splice means: `serde_core` writes
    /// its macro there and calls it from the file that included it.
    #[test]
    fn a_definition_an_included_file_writes_is_in_scope_after_it() {
        let dir = scratch_dir("definition");
        let generated = dir.join("macros.rs");
        std::fs::write(&generated, "macro_rules! twice { ($x:expr) => { $x * 2 }; }\n").expect("the macros file");
        let src = format!("include!(\"{}\");\nfn main() -> i64 {{ twice!(21) }}\n", generated.display());
        let (_, diags) = expand_all(&src);
        let message = diags.items().iter().map(|d| d.message.clone()).collect::<Vec<_>>().join("\n");
        assert!(!diags.has_errors(), "the call after the include finds the definition: {message}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file the path does not name is refused by name rather than compiled with
    /// an empty splice.
    #[test]
    fn an_include_of_a_missing_file_is_refused_by_name() {
        let (_, diags) = expand_all("include!(\"/nonexistent/busty/generated.rs\");\nfn main() { }\n");
        let message = diags.items().iter().map(|d| d.message.clone()).collect::<Vec<_>>().join("\n");
        assert!(message.contains("/nonexistent/busty/generated.rs"), "{message}");
        assert_eq!(diags.items()[0].code, Some(busty_diag::Code::UNSUPPORTED));
    }

    /// The path `serde` and `serde_json` write: a `concat!` of `env!("OUT_DIR")`
    /// and a literal, folded at compile time exactly as the `include!` needs it.
    #[test]
    fn an_include_path_may_be_a_concat_of_env_and_a_literal() {
        let tokens: proc_macro2::TokenStream = "concat!(env!(\"PATH\"), \"/generated.rs\")".parse().expect("tokens");
        match fold_value(&tokens) {
            LiteralMacro::Value(value) => assert_eq!(Some(value), std::env::var("PATH").ok().map(|path| path + "/generated.rs")),
            other => panic!("the include path folded to {other:?}"),
        }
    }

    /// A relative path is looked for beside the package root and its `src/`
    /// directory, canonicalised so one file reached two ways is one file, and two
    /// different files is a choice the source did not make.
    #[test]
    fn a_relative_include_is_found_beside_the_root_and_its_src_directory() {
        let dir = scratch_dir("beside");
        std::fs::create_dir_all(dir.join("src")).expect("src");
        std::fs::write(dir.join("src/sibling.rs"), "pub fn one() -> i64 { 1 }\n").expect("the sibling");
        let found = include_beside(&[dir.clone()], std::path::Path::new("sibling.rs"));
        let canonical = dir.join("src/sibling.rs").canonicalize().expect("canonical");
        assert_eq!(found, [canonical], "one file, found through the root's `src/`");
        std::fs::write(dir.join("sibling.rs"), "pub fn two() -> i64 { 2 }\n").expect("a same-named file at the root");
        assert_eq!(include_beside(&[dir.clone()], std::path::Path::new("sibling.rs")).len(), 2, "two files is not a path");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// rustc's rule, and not the package root's: a relative `include!` names the
    /// file beside the file that writes the invocation, so one name that exists in
    /// two directories is the one in the including file's directory.
    #[test]
    fn a_relative_include_is_relative_to_the_including_file() {
        let dir = scratch_dir("relative");
        std::fs::create_dir_all(dir.join("sub")).expect("sub");
        std::fs::write(dir.join("b.rs"), "pub fn which() -> i64 { 1 }\n").expect("the root's file");
        std::fs::write(dir.join("sub/b.rs"), "pub fn which() -> i64 { 99 }\n").expect("the sibling");
        assert_eq!(
            resolve_include("b.rs", Some(&dir)).expect("beside the including file"),
            dir.join("b.rs")
        );
        assert_eq!(
            resolve_include("b.rs", Some(&dir.join("sub"))).expect("beside the including file"),
            dir.join("sub/b.rs")
        );
        assert_eq!(
            resolve_include("../b.rs", Some(&dir.join("sub"))).expect("a path is used as written"),
            dir.join("sub/../b.rs"),
            "`..` is the path's own, exactly as rustc reads it"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The package-root search is the crate root's alone. A file whose own
    /// directory is known never falls back to it, because rustc does not: the file
    /// is not beside the including file, so the path names nothing.
    #[test]
    fn an_include_beside_a_known_file_has_no_fallback() {
        let dir = scratch_dir("nofallback");
        std::fs::create_dir_all(dir.join("sub")).expect("sub");
        std::fs::write(dir.join("only_root.rs"), "pub fn two() -> i64 { 2 }\n").expect("the root's file");
        match resolve_include("only_root.rs", Some(&dir.join("sub"))) {
            Err(reason) => assert!(reason.contains("only_root.rs"), "{reason}"),
            Ok(found) => panic!("a file beside the package root is not beside the including file: {}", found.display()),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The shape a review found silently wrong: `src/main.rs` includes `sub/a.rs`,
    /// and `a.rs` includes `b.rs` while a `b.rs` also sits beside the crate root
    /// (`src/b.rs`). rustc splices `src/sub/b.rs`; the package-root search spliced
    /// the root's file — the same program text, a different item, both exit 0.
    #[test]
    fn an_include_inside_an_included_file_resolves_beside_that_file() {
        let dir = scratch_dir("nested");
        std::fs::create_dir_all(dir.join("sub")).expect("sub");
        std::fs::write(dir.join("sub/a.rs"), "include!(\"b.rs\");\n").expect("the including file");
        std::fs::write(dir.join("sub/b.rs"), "pub fn which() -> i64 { 99 }\npub fn from_sibling() { }\n")
            .expect("the sibling");
        std::fs::write(dir.join("b.rs"), "pub fn which() -> i64 { 1 }\npub fn from_root() { }\n")
            .expect("a same-named file beside the package root");
        let src = format!("include!(\"{}\");\nfn main() -> i64 {{ which() }}\n", dir.join("sub/a.rs").display());
        let (items, diags) = expand_all(&src);
        let message = diags.items().iter().map(|d| d.message.clone()).collect::<Vec<_>>().join("\n");
        assert!(!diags.has_errors(), "{message}");
        let names: Vec<&str> = items
            .iter()
            .filter_map(|item| match &item.data {
                ItemData::Fn(f) => Some(f.name.as_str()),
                _ => None,
            })
            .collect();
        assert!(names.contains(&"from_sibling"), "the file beside the included one was spliced: {names:?}");
        assert!(!names.contains(&"from_root"), "the file beside the package root was spliced: {names:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The crate root is a file with a path like any other, and its own `include!`
    /// resolves beside it: `[lib] path = "other/lib.rs"` is a root outside `src/`,
    /// so `other/b.rs` is the file it names and a `b.rs` beside the package root is
    /// not. An engine never told the root's path keeps the search, which is why
    /// this test names it.
    #[test]
    fn a_crate_roots_own_include_resolves_beside_the_root_file() {
        let dir = scratch_dir("root");
        std::fs::create_dir_all(dir.join("other")).expect("other");
        std::fs::write(dir.join("b.rs"), "pub fn from_package_root() { }\n").expect("the decoy beside the package root");
        std::fs::write(dir.join("other/b.rs"), "pub fn from_root_dir() { }\n").expect("the file beside the root");
        let root = dir.join("other/lib.rs");
        std::fs::write(&root, "include!(\"b.rs\");\n").expect("the crate root");
        let mut diags = Diags::new();
        let mut file = SynFrontend::default()
            .parse_file(FileId(0), "include!(\"b.rs\");\n", &mut diags)
            .expect("the root parses");
        let mut engine = BuiltinExpansion::default();
        engine.set_crate_root(Some(&root));
        engine.expand_file(&mut file.items, &mut diags);
        let message = diags.items().iter().map(|d| d.message.clone()).collect::<Vec<_>>().join("\n");
        assert!(!diags.has_errors(), "{message}");
        let names: Vec<&str> = file
            .items
            .iter()
            .filter_map(|item| match &item.data {
                ItemData::Fn(f) => Some(f.name.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(names, ["from_root_dir"], "the file beside the root was spliced, and only it");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A missing variable inside `concat!` is named, not reported as an argument
    /// that is not a literal.
    #[test]
    fn a_missing_variable_inside_concat_is_named() {
        let tokens: proc_macro2::TokenStream = "\"a\", env!(\"BUSTY_SURELY_UNSET\")".parse().expect("tokens");
        assert!(matches!(literal_macro("concat", &tokens), LiteralMacro::Missing(name) if name == "BUSTY_SURELY_UNSET"));
    }

}

/// Which representation the parser builds a body in.
///
/// `Count` builds the arena body beside the boxed one, measures it and drops it:
/// the run is the ordinary compile and only the census rows are new. `Replace`
/// builds the arena body *instead of* the boxed one, which is what makes the
/// parse phase's peak the arena's — and is why it is only legal on a run that
/// stops at the parse boundary, since no later phase has been converted yet.
///
/// The mode is one environment variable, read once: a per-body `getenv` would be
/// measured as part of the parse.
#[cfg(feature = "syn-frontend")]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ArenaMode {
    Off,
    Count,
    Replace,
}

#[cfg(feature = "syn-frontend")]
pub fn arena_mode() -> ArenaMode {
    static MODE: std::sync::OnceLock<ArenaMode> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| match std::env::var("BUSTY_AST_ARENA").as_deref() {
        Ok("count") => ArenaMode::Count,
        Ok("replace") => ArenaMode::Replace,
        Ok("off") | Err(_) => ArenaMode::Off,
        // A mode this build does not have is a usage error rather than a silent
        // `off`: a run that meant to measure the arena and measured the boxed tree
        // would publish a number about the wrong structure.
        Ok(other) => {
            eprintln!("error: BUSTY_AST_ARENA={other} is not a mode; this build has off, count, replace");
            std::process::exit(2);
        }
    })
}

// Whether a body built in this mode has to be kept resident: `Replace` drops the
// boxed body, so the arena is the only copy and something has to own it.
#[cfg(feature = "syn-frontend")]
thread_local! {
    static KEPT: std::cell::RefCell<Vec<arena::Tree>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The arena bodies this thread kept, so a caller can price what is resident
/// rather than what was allocated.
#[cfg(feature = "syn-frontend")]
pub fn kept_arena_bytes() -> u64 {
    KEPT.with(|kept| kept.borrow().iter().map(|tree| tree.bytes()).sum())
}

/// Build one block in the arena, as the smallest subset that carries the
/// statements shape: parentheses, integer literals, paths, unary and binary
/// operators, calls and method calls, fields, indexing, `let`, assignment,
/// `return`, and a block's tail expression. Everything else is refused by name
/// with the span it is at, so the census can say how much of a crate the arena
/// covers instead of pretending it covers all of it.
#[cfg(feature = "syn-frontend")]
fn arena_block(
    builder: &mut arena::Builder,
    block: &syn::Block,
    lines: &dyn SpanSource,
    file: FileId,
) -> arena::Built<arena::BodyId> {
    let mut stmts: Vec<arena::NodeId> = Vec::with_capacity(block.stmts.len());
    let tail_expr = match block.stmts.last() {
        Some(syn::Stmt::Expr(expr, None)) => Some(expr),
        _ => None,
    };
    for (at, stmt) in block.stmts.iter().enumerate() {
        if tail_expr.is_some() && at + 1 == block.stmts.len() {
            continue;
        }
        match stmt {
            syn::Stmt::Local(local) => stmts.push(arena_local(builder, local, lines, file)?),
            syn::Stmt::Expr(expr, _) => {
                let value = arena_expr(builder, expr, lines, file)?;
                stmts.push(builder.expr_statement(lines.span_of(stmt_span(stmt), file), value));
            }
            other => {
                return Err(arena::Refusal {
                    why: format!("a statement this subset does not carry ({})", statement_name(other)),
                    span: lines.span_of(stmt_span(other), file),
                })
            }
        }
    }
    let tail = match tail_expr {
        Some(expr) => Some(arena_expr(builder, expr, lines, file)?),
        None => None,
    };
    Ok(builder.body(&stmts, tail))
}

#[cfg(feature = "syn-frontend")]
fn stmt_span(stmt: &syn::Stmt) -> proc_macro2::Span {
    use syn::spanned::Spanned;
    stmt.span()
}

#[cfg(feature = "syn-frontend")]
fn statement_name(stmt: &syn::Stmt) -> &'static str {
    match stmt {
        syn::Stmt::Local(_) => "a local binding",
        syn::Stmt::Item(_) => "a nested item",
        syn::Stmt::Macro(_) => "a macro statement",
        syn::Stmt::Expr(_, _) => "an expression",
    }
}

/// `let name [= init];`. An annotation and a pattern are refused: the arena carries
/// a binding's name and its initialiser, and a type has no node in the subset.
#[cfg(feature = "syn-frontend")]
fn arena_local(
    builder: &mut arena::Builder,
    local: &syn::Local,
    lines: &dyn SpanSource,
    file: FileId,
) -> arena::Built<arena::NodeId> {
    use syn::spanned::Spanned;
    let span = lines.span_of(local.span(), file);
    let (name, mutable, name_span) = match &local.pat {
        syn::Pat::Ident(ident) => (
            ident.ident.to_string(),
            ident.mutability.is_some(),
            lines.span_of(ident.ident.span(), file),
        ),
        syn::Pat::Wild(_) => {
            return Err(arena::Refusal { why: "a `let _` binding".to_owned(), span })
        }
        other => {
            return Err(arena::Refusal {
                why: format!("a binding pattern this subset does not carry (`{}`)", pattern_name(other)),
                span,
            })
        }
    };
    let init = match &local.init {
        Some(init) => Some(arena_expr(builder, &init.expr, lines, file)?),
        None => None,
    };
    Ok(builder.let_binding(span, &name, name_span, mutable, init))
}

#[cfg(feature = "syn-frontend")]
fn pattern_name(pat: &syn::Pat) -> &'static str {
    match pat {
        syn::Pat::Ident(_) => "a name",
        syn::Pat::Wild(_) => "_",
        syn::Pat::Tuple(_) => "a tuple pattern",
        syn::Pat::Struct(_) => "a struct pattern",
        syn::Pat::TupleStruct(_) => "a tuple-struct pattern",
        syn::Pat::Lit(_) => "a literal pattern",
        syn::Pat::Path(_) => "a path pattern",
        syn::Pat::Type(_) => "a typed pattern",
        _ => "a pattern",
    }
}

#[cfg(feature = "syn-frontend")]
fn arena_expr(
    builder: &mut arena::Builder,
    expr: &syn::Expr,
    lines: &dyn SpanSource,
    file: FileId,
) -> arena::Built<arena::NodeId> {
    use syn::spanned::Spanned;
    let span = lines.span_of(expr.span(), file);
    let refuse = |what: &str| arena::Refusal { why: what.to_owned(), span };
    match expr {
        syn::Expr::Paren(paren) => arena_expr(builder, &paren.expr, lines, file),
        syn::Expr::Group(group) => arena_expr(builder, &group.expr, lines, file),
        syn::Expr::Lit(lit) => match &lit.lit {
            syn::Lit::Int(int) => match int_suffix_and_value(int) {
                Some((value, suffix)) => Ok(builder.int(span, value, suffix)),
                None => Err(refuse("an integer literal out of range")),
            },
            _ => Err(refuse("a literal this subset does not carry")),
        },
        syn::Expr::Path(path) if path.qself.is_none() => {
            let segments = path_segments(&path.path);
            builder.path(span, &segments)
        }
        syn::Expr::Unary(unary) => {
            let operand = arena_expr(builder, &unary.expr, lines, file)?;
            let op = match unary.op {
                syn::UnOp::Neg(_) => UnOp::Neg,
                syn::UnOp::Not(_) => UnOp::Not,
                syn::UnOp::Deref(_) => UnOp::Deref,
                _ => return Err(refuse("a unary operator this subset does not carry")),
            };
            Ok(builder.unary(span, op, operand))
        }
        syn::Expr::Binary(binary) => {
            let op = match binop_of(&binary.op) {
                Some(op) => op,
                None => return Err(refuse("a binary operator this subset does not carry")),
            };
            let lhs = arena_expr(builder, &binary.left, lines, file)?;
            let rhs = arena_expr(builder, &binary.right, lines, file)?;
            Ok(builder.binary(span, op, lhs, rhs))
        }
        syn::Expr::MethodCall(call) => {
            if call.turbofish.is_some() {
                return Err(refuse("a method call with an explicit type argument"));
            }
            let receiver = arena_expr(builder, &call.receiver, lines, file)?;
            let mut args = Vec::with_capacity(call.args.len());
            for arg in &call.args {
                args.push(arena_expr(builder, arg, lines, file)?);
            }
            let name = call.method.to_string();
            let name_span = lines.span_of(call.method.span(), file);
            builder.method_call(span, receiver, &name, name_span, &args)
        }
        syn::Expr::Call(call) => {
            // `f::<T>()`: the turbofish is written on the callee's last segment in
            // this syn version, and a call whose instantiation is named is outside
            // the subset, which carries no type arguments.
            //
            // Parentheses around the callee are the call's own syntax: `(f)(args)`
            // is `f(args)`, and they are read through before the shape decides
            // between a call by name and a call through a value.
            let func = match &*call.func {
                syn::Expr::Paren(paren) => &*paren.expr,
                syn::Expr::Group(group) => &*group.expr,
                other => other,
            };
            let (callee, callee_span) = match func {
                syn::Expr::Path(path) if path.qself.is_none() => {
                    if path.path.segments.iter().any(|segment| {
                        !matches!(segment.arguments, syn::PathArguments::None)
                    }) {
                        return Err(refuse("a call with an explicit type argument"));
                    }
                    (path_segments(&path.path), lines.span_of(func.span(), file))
                }
                // `(self.call)(args)`, `ops[i](args)`: the callee is a value, read
                // as an expression and called at the signature it has.
                other => {
                    let callee = arena_expr(builder, other, lines, file)?;
                    let mut args = Vec::with_capacity(call.args.len());
                    for arg in &call.args {
                        args.push(arena_expr(builder, arg, lines, file)?);
                    }
                    return builder.call_value(span, callee, &args);
                }
            };

            let mut args = Vec::with_capacity(call.args.len());
            for arg in &call.args {
                args.push(arena_expr(builder, arg, lines, file)?);
            }
            builder.call(span, &callee, callee_span, &args)
        }
        syn::Expr::Field(field) => {
            let base = arena_expr(builder, &field.base, lines, file)?;
            let name = match &field.member {
                syn::Member::Named(ident) => FieldName::Named(ident.to_string()),
                syn::Member::Unnamed(index) => FieldName::Index(index.index),
            };
            let field_span = lines.span_of(field.member.span(), file);
            Ok(builder.field(span, base, &name, field_span))
        }
        syn::Expr::Index(index) => {
            let base = arena_expr(builder, &index.expr, lines, file)?;
            let at = arena_expr(builder, &index.index, lines, file)?;
            Ok(builder.index(span, base, at))
        }
        syn::Expr::Assign(assign) => {
            let place = match place_tree(&assign.left, lines, file) {
                Some(place) => place,
                None => return Err(refuse("an assignment whose left side is not a place")),
            };
            let value = arena_expr(builder, &assign.right, lines, file)?;
            builder.assign(span, place, value)
        }
        syn::Expr::Return(ret) => match &ret.expr {
            Some(value) => {
                let value = arena_expr(builder, value, lines, file)?;
                Ok(builder.return_(span, Some(value)))
            }
            None => Ok(builder.return_(span, None)),
        },
        syn::Expr::Tuple(tuple) if tuple.elems.is_empty() => Ok(builder.unit(span)),
        other => Err(refuse(&format!("an expression this subset does not carry ({})", arena_shape(other)))),
    }
}

#[cfg(feature = "syn-frontend")]
fn arena_shape(expr: &syn::Expr) -> &'static str {
    match expr {
        syn::Expr::Array(_) => "an array literal",
        syn::Expr::Async(_) => "an async block",
        syn::Expr::Await(_) => "an await",
        syn::Expr::Block(_) => "a block",
        syn::Expr::Break(_) => "break",
        syn::Expr::Closure(_) => "a closure",
        syn::Expr::Continue(_) => "continue",
        syn::Expr::ForLoop(_) => "a for loop",
        syn::Expr::If(_) => "an if",
        syn::Expr::Infer(_) => "an inferred type",
        syn::Expr::Let(_) => "a let expression",
        syn::Expr::Loop(_) => "a loop",
        syn::Expr::Macro(_) => "a macro invocation",
        syn::Expr::Match(_) => "a match",
        syn::Expr::Range(_) => "a range",
        syn::Expr::Reference(_) => "a borrow",
        syn::Expr::Repeat(_) => "a repeat literal",
        syn::Expr::Struct(_) => "a struct literal",
        syn::Expr::Try(_) => "a `?`",
        syn::Expr::TryBlock(_) => "a try block",
        syn::Expr::Unsafe(_) => "an unsafe block",
        syn::Expr::While(_) => "a while loop",
        syn::Expr::Yield(_) => "a yield",
        _ => "an expression",
    }
}

/// The plain operator a compound assignment stands for: `^=` is `^`, and the
/// desugaring below writes `a = a ^ b`.
#[cfg(feature = "syn-frontend")]
fn assign_op(op: &syn::BinOp) -> Option<syn::BinOp> {
    Some(match op {
        syn::BinOp::AddAssign(_) => syn::BinOp::Add(Default::default()),
        syn::BinOp::SubAssign(_) => syn::BinOp::Sub(Default::default()),
        syn::BinOp::MulAssign(_) => syn::BinOp::Mul(Default::default()),
        syn::BinOp::DivAssign(_) => syn::BinOp::Div(Default::default()),
        syn::BinOp::RemAssign(_) => syn::BinOp::Rem(Default::default()),
        syn::BinOp::BitXorAssign(_) => syn::BinOp::BitXor(Default::default()),
        syn::BinOp::BitAndAssign(_) => syn::BinOp::BitAnd(Default::default()),
        syn::BinOp::BitOrAssign(_) => syn::BinOp::BitOr(Default::default()),
        syn::BinOp::ShlAssign(_) => syn::BinOp::Shl(Default::default()),
        syn::BinOp::ShrAssign(_) => syn::BinOp::Shr(Default::default()),
        _ => return None,
    })
}

/// Whether reading this expression twice is the same as reading it once. A name, a
/// field of one, an index of them, a dereference and a cast are; a call, a method
/// call, a block or an assignment is not.
#[cfg(feature = "syn-frontend")]
fn side_effect_free(expr: &syn::Expr) -> bool {
    match expr {
        syn::Expr::Lit(_) => true,
        syn::Expr::Path(path) => {
            path.qself.is_none()
                && path.path.segments.iter().all(|segment| matches!(segment.arguments, syn::PathArguments::None))
        }
        syn::Expr::Field(field) => side_effect_free(&field.base),
        syn::Expr::Index(index) => side_effect_free(&index.expr) && side_effect_free(&index.index),
        syn::Expr::Paren(paren) => side_effect_free(&paren.expr),
        syn::Expr::Cast(cast) => side_effect_free(&cast.expr),
        syn::Expr::Unary(unary) => matches!(unary.op, syn::UnOp::Deref(_)) && side_effect_free(&unary.expr),
        _ => false,
    }
}

/// `base[index] op= rhs` where `index` is not something this layer may write
/// twice: rustc evaluates the place once — `AddAssign::add_assign(&mut
/// base[index], rhs)` — and the `base[index] = base[index] op rhs` desugaring
/// evaluates the index a second time. Binding it once and writing the place
/// through the binding is the same program with one evaluation of the index, and
/// it is what the term `a[i] += 1` means to a reader who wrote the index as a call.
///
/// The name carries a `$`, which no source identifier can: a binding written in
/// the same block shadows this one rather than the other way round, because this
/// `let` sits in the block this arm builds and nothing the caller wrote is looked
/// up after it.
pub(crate) fn indexed_compound_assign(base: ExprTree, index: ExprTree, op: BinOp, rhs: ExprTree, span: Span) -> ExprTree {
    let name = format!("$index{}", span.lo);
    let bound = || ExprTree {
        span,
        kind: ExprKind::Path(Box::new(PathExpr { segments: vec![name.clone()], type_args: Vec::new(), span, qualifier_type_args: Vec::new() })),
    };
    let read = ExprTree {
        span,
        kind: ExprKind::Index { base: Box::new(base.clone()), index: Box::new(bound()) },
    };
    let value = ExprTree { span, kind: ExprKind::Binary(op, Box::new(read), Box::new(rhs)) };
    let assign = ExprTree {
        span,
        kind: ExprKind::IndexAssign { base: Box::new(base), index: Box::new(bound()), value: Box::new(value) },
    };
    ExprTree {
        span,
        kind: ExprKind::Block(Box::new(BodyTree::new(BodyInner {
            stmts: vec![StmtTree {
                span,
                form: StmtForm::Let(Box::new(LetStmt { is_const: false, name, name_span: span, mutable: false, ty: None, init: Some(index) })),
            }],
            tail: Some(Box::new(assign)),
        }))),
    }
}

#[cfg(feature = "syn-frontend")]
fn binop_of(op: &syn::BinOp) -> Option<BinOp> {
    Some(match op {
        syn::BinOp::Add(_) => BinOp::Add,
        syn::BinOp::Sub(_) => BinOp::Sub,
        syn::BinOp::Mul(_) => BinOp::Mul,
        syn::BinOp::Div(_) => BinOp::Div,
        syn::BinOp::Rem(_) => BinOp::Rem,
        syn::BinOp::And(_) => BinOp::And,
        syn::BinOp::Or(_) => BinOp::Or,
        syn::BinOp::BitAnd(_) => BinOp::BitAnd,
        syn::BinOp::BitOr(_) => BinOp::BitOr,
        syn::BinOp::BitXor(_) => BinOp::BitXor,
        syn::BinOp::Shl(_) => BinOp::Shl,
        syn::BinOp::Shr(_) => BinOp::Shr,
        syn::BinOp::Eq(_) => BinOp::Eq,
        syn::BinOp::Ne(_) => BinOp::Ne,
        syn::BinOp::Lt(_) => BinOp::Lt,
        syn::BinOp::Le(_) => BinOp::Le,
        syn::BinOp::Gt(_) => BinOp::Gt,
        syn::BinOp::Ge(_) => BinOp::Ge,
        _ => return None,
    })
}
