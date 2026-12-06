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

use busty_diag::Diags;
use busty_span::{FileId, Footprint, Span};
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
    /// An item-level macro invocation, with the path it names: a refusal has to say
    /// which macro it met, not that it met "a macro".
    Macro(String),
    /// Every other item: one row in the store, refused by name if a body needs it.
    Other,
}

#[derive(Clone, Debug)]
pub struct FnTree {
    pub name: String,
    /// Parameter patterns, counted. The slice accepts zero and refuses any other.
    pub params: usize,
    /// Generic parameters, lifetimes included. The slice accepts zero.
    pub generics: usize,
    /// A `where` clause. It is not a parameter, and it constrains the item just as
    /// hard — the review found `fn main() where Vec<u8>: Copy` compiling and
    /// printing, which rustc rejects with E0277 — so it is carried too.
    pub where_clause: bool,
    /// Whether a return type is written. `fn main()` has none.
    pub has_ret: bool,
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
    /// `...` in the parameter list.
    pub variadic: bool,
    pub body: Vec<StmtTree>,
}

/// One statement of a body, before expansion.
#[derive(Clone, Debug)]
pub struct StmtTree {
    pub span: Span,
    pub form: StmtForm,
}

#[derive(Clone, Debug)]
pub enum StmtForm {
    /// A macro invocation as written: its path and the text of its arguments.
    Macro(MacroCall),
    /// A statement this front end will not lower yet, named so the refusal says
    /// which one (`"let binding"`, `"expression statement"`, …).
    Other(&'static str),
}

#[derive(Clone, Debug)]
pub struct MacroCall {
    /// The path's segments, e.g. `["std", "println"]`.
    pub path: Vec<String>,
    /// Whether the path is written absolute (`::println!`). It is a different path
    /// from `println!`, and keeping only the segments made the two one.
    pub leading_colon: bool,
    /// The invocation's arguments as token text. Expansion re-parses them, which
    /// is what a macro engine does with a token stream.
    pub args: String,
}

impl MacroCall {
    /// The path as a reader writes it: `println`, `std::println`.
    pub fn dotted(&self) -> String {
        self.path.join("::")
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

/// What one body statement expands to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExpandedStmt {
    /// `println!("literal")`: one line of text on stdout.
    PrintlnStr { text: String, span: Span },
    /// A statement this compiler does not lower, named. Every one of these is a
    /// coded refusal downstream — none is dropped.
    Unsupported { what: String, span: Span },
}

/// The expansion phase's interface. It is a separate step from parsing because a
/// `cfg`-free crate still needs macro expansion before name resolution can see
/// the items a macro produced, and a body's macros before a body can be lowered.
pub trait Expand {
    /// Expand the file's item-level macro calls, appending the items they produced.
    /// Returns the number of invocations left unexpanded (never silently: each
    /// one has a diagnostic).
    fn expand_file(&mut self, parsed: &ParsedFile, diags: &mut Diags) -> Vec<ItemTree>;

    /// Expand one body's macro invocations. A statement the engine cannot expand
    /// arrives as [`ExpandedStmt::Unsupported`] with its diagnostic already
    /// recorded.
    fn expand_body(&mut self, stmts: &[StmtTree], diags: &mut Diags) -> Vec<ExpandedStmt>;
}

/// The v1 front end.
#[cfg(feature = "syn-frontend")]
pub struct SynFrontend;

#[cfg(feature = "syn-frontend")]
impl Frontend for SynFrontend {
    fn parse_file(&self, file: FileId, src: &str, diags: &mut Diags) -> Option<ParsedFile> {
        use quote::ToTokens;
        use syn::spanned::Spanned;
        match syn::parse_file(src) {
            Ok(ast) => {
                let lines = LineIndex::new(src);
                let items = ast
                    .items
                    .iter()
                    .map(|item| ItemTree {
                        span: lines.span_of(item.span(), file),
                        kind: kind_of(item),
                        tokens: item.to_token_stream(),
                        data: match item {
                            syn::Item::Fn(f) => ItemData::Fn(fn_tree(f, &lines, file)),
                            syn::Item::Macro(m) => ItemData::Macro(
                                m.mac
                                    .path
                                    .segments
                                    .iter()
                                    .map(|seg| seg.ident.to_string())
                                    .collect::<Vec<_>>()
                                    .join("::"),
                            ),
                            _ => ItemData::Other,
                        },
                    })
                    .collect();
                Some(ParsedFile { file, items, attrs: ast.attrs.len() })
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

/// Whether a signature writes a return type that is not the unit type. `-> ()` is
/// `()` either way, and rustc accepts `fn main() -> ()`.
#[cfg(feature = "syn-frontend")]
fn writes_a_value(output: &syn::ReturnType) -> bool {
    match output {
        syn::ReturnType::Default => false,
        syn::ReturnType::Type(_, ty) => match ty.as_ref() {
            syn::Type::Tuple(tuple) => !tuple.elems.is_empty(),
            _ => true,
        },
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
fn fn_tree(f: &syn::ItemFn, lines: &LineIndex<'_>, file: FileId) -> FnTree {
    FnTree {
        name: f.sig.ident.to_string(),
        params: f.sig.inputs.len(),
        generics: f.sig.generics.params.len(),
        where_clause: f.sig.generics.where_clause.is_some(),
        has_ret: writes_a_value(&f.sig.output),
        attrs: f.attrs.len(),
        unsafety: f.sig.unsafety.is_some(),
        abi: f.sig.abi.is_some(),
        constness: f.sig.constness.is_some(),
        asyncness: f.sig.asyncness.is_some(),
        variadic: f.sig.variadic.is_some(),
        body: f.block.stmts.iter().map(|s| stmt_tree(s, lines, file)).collect(),
    }
}

#[cfg(feature = "syn-frontend")]
fn stmt_tree(s: &syn::Stmt, lines: &LineIndex<'_>, file: FileId) -> StmtTree {
    use quote::ToTokens;
    use syn::spanned::Spanned;
    let attributed = match s {
        syn::Stmt::Macro(m) => !m.attrs.is_empty(),
        syn::Stmt::Local(l) => !l.attrs.is_empty(),
        _ => false,
    };
    if attributed {
        return StmtTree { span: lines.span_of(s.span(), file), form: StmtForm::Other("a statement attribute") };
    }
    let (span, form) = match s {
        syn::Stmt::Macro(m) => (
            m.span(),
            StmtForm::Macro(MacroCall {
                path: m
                    .mac
                    .path
                    .segments
                    .iter()
                    .map(|seg| seg.ident.to_string())
                    .collect(),
                leading_colon: m.mac.path.leading_colon.is_some(),
                args: m.mac.tokens.to_token_stream().to_string(),
            }),
        ),
        syn::Stmt::Local(_) => (s.span(), StmtForm::Other("a `let` binding")),
        syn::Stmt::Item(_) => (s.span(), StmtForm::Other("a nested item")),
        syn::Stmt::Expr(expr, _) => (s.span(), StmtForm::Other(expr_kind(expr))),
    };
    StmtTree { span: lines.span_of(span, file), form }
}

/// The name a refused expression statement is reported by.
#[cfg(feature = "syn-frontend")]
fn expr_kind(expr: &syn::Expr) -> &'static str {
    match expr {
        syn::Expr::Lit(_) => "a literal expression statement",
        syn::Expr::Call(_) => "a function call",
        syn::Expr::MethodCall(_) => "a method call",
        syn::Expr::If(_) => "an `if` expression",
        syn::Expr::Match(_) => "a `match` expression",
        syn::Expr::Loop(_) => "a `loop` expression",
        syn::Expr::While(_) => "a `while` expression",
        syn::Expr::ForLoop(_) => "a `for` expression",
        syn::Expr::Block(_) => "a block expression",
        syn::Expr::Assign(_) => "an assignment",
        syn::Expr::Binary(_) => "a binary expression",
        syn::Expr::Unary(_) => "a unary expression",
        syn::Expr::Return(_) => "a `return` statement",
        syn::Expr::Macro(_) => "a macro invocation",
        syn::Expr::Path(_) => "a path expression statement",
        _ => "an expression statement",
    }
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

    fn expand_body(&mut self, stmts: &[StmtTree], diags: &mut Diags) -> Vec<ExpandedStmt> {
        stmts
            .iter()
            .map(|stmt| {
                diags.not_built(stmt.span, "macro expansion");
                ExpandedStmt::Unsupported { what: unexpanded_what(&stmt.form), span: stmt.span }
            })
            .collect()
    }
}

fn unexpanded_what(form: &StmtForm) -> String {
    match form {
        StmtForm::Macro(call) => format!("the `{}!` macro", call.dotted()),
        StmtForm::Other(what) => (*what).to_owned(),
    }
}

/// The expansion engine this slice has: `println!` with one string literal is a
/// builtin that prints the literal and a newline, and everything else is refused
/// by name.
///
/// The path taken here is the one `docs/busty-compiler-architecture.md` §12 called
/// the second slice's hard call. There is no `core::fmt`, no `Display`, no
/// sysroot metadata in this build, so `println!` is not lowered to a formatting
/// call: it is expanded to a single print of the literal text. A literal with a
/// format placeholder is refused rather than printed with the braces left in,
/// because silently printing `{}` is the class of acceptance that corrupts a
/// program instead of failing it.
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

    /// A statement the engine cannot expand is reported as
    /// [`ExpandedStmt::Unsupported`] and *not* diagnosed here: the type checker is
    /// the phase that has no rule for it, so the one coded refusal a reader sees
    /// comes from one place rather than two half-sentences.
    fn expand_body(&mut self, stmts: &[StmtTree], diags: &mut Diags) -> Vec<ExpandedStmt> {
        let _ = diags;
        stmts.iter().map(expand_stmt).collect()
    }
}

#[cfg(feature = "syn-frontend")]
fn expand_stmt(stmt: &StmtTree) -> ExpandedStmt {
    let unsupported = |what: String| ExpandedStmt::Unsupported { what, span: stmt.span };
    let call = match &stmt.form {
        StmtForm::Macro(call) => call,
        StmtForm::Other(what) => return unsupported((*what).to_owned()),
    };
    let dotted = call.dotted();
    // The whole path, not its last segment: `nosuchmodule::println!` compiled and
    // printed when only the tail was checked, which is acceptance of a path this
    // compiler cannot resolve (rustc's E0433).
    if call.leading_colon || call.path.as_slice() != ["println"] {
        // `::println!` is a different path from `println!`, and it says so in the
        // refusal rather than looking like the written path.
        let written = match call.leading_colon {
            true => format!("::{dotted}"),
            false => dotted,
        };
        return unsupported(format!("the macro path `{written}!`"));
    }
    if call.args.trim().is_empty() {
        return ExpandedStmt::PrintlnStr { text: String::new(), span: stmt.span };
    }
    // Every decision below is taken on the literal's **value**, never on the token
    // text: the review found `println!("\x7d")` printing `}` where rustc refuses
    // (the escape hides a brace from a token scan) and `println!("\u{263A}")`
    // refused as a placeholder for a brace that is not in the value.
    match syn::parse_str::<syn::LitStr>(&call.args) {
        Ok(literal) => {
            let text = literal.value();
            if text.contains('\0') {
                // `puts` stops at a NUL: the object would hold the whole literal and
                // the program would print a prefix, which is a wrong program rather
                // than a smaller one.
                return unsupported("`println!` of a literal containing a NUL byte".to_owned());
            }
            if text.contains('{') || text.contains('}') {
                // A noun phrase: this is appended to "is not implemented in this build", and
                // the old wording read "…: this build prints no format string is not
                // implemented in this build".
                return unsupported("`println!` of a literal containing a brace (this build prints no format string)".to_owned());
            }
            ExpandedStmt::PrintlnStr { text, span: stmt.span }
        }
        Err(_) => {
            let braces = call.args.contains('{') || call.args.contains('}');
            match braces {
                true => unsupported("`println!` with a format placeholder and arguments".to_owned()),
                false => unsupported(format!(
                    "`println!` with arguments other than one string literal (`{}`)",
                    call.args
                )),
            }
        }
    }
}

#[cfg(all(test, feature = "syn-frontend"))]
mod tests {
    use super::*;

    #[test]
    fn one_function_is_one_item_with_its_span() {
        let src = "fn main() {}\n";
        let mut diags = Diags::new();
        let parsed = SynFrontend.parse_file(FileId(0), src, &mut diags).expect("parses");
        assert_eq!(parsed.items.len(), 1);
        assert_eq!(parsed.items[0].kind, ItemKind::Fn);
        assert!(!diags.has_errors());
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
    fn a_macro_invocation_is_reported_not_dropped() {
        let mut diags = Diags::new();
        let parsed = SynFrontend.parse_file(FileId(0), "println!(\"x\");", &mut diags).expect("parses");
        let produced = NoExpansion.expand_file(&parsed, &mut diags);
        assert!(produced.is_empty());
        assert!(diags.has_errors(), "an unexpanded macro must not pass silently");
    }

    fn expand(src: &str) -> (Vec<ExpandedStmt>, Diags) {
        let mut diags = Diags::new();
        let parsed = SynFrontend.parse_file(FileId(0), src, &mut diags).expect("parses");
        let ItemData::Fn(f) = &parsed.items[0].data else { panic!("not a function") };
        let mut engine = BuiltinExpansion;
        let stmts = engine.expand_body(&f.body, &mut diags);
        (stmts, diags)
    }

    #[test]
    fn println_with_one_literal_expands_to_that_literal() {
        let (stmts, diags) = expand("fn main() { println!(\"hello\"); }");
        assert!(!diags.has_errors());
        match &stmts[0] {
            ExpandedStmt::PrintlnStr { text, .. } => assert_eq!(text, "hello"),
            other => panic!("expected a print, got {other:?}"),
        }
    }

    #[test]
    fn a_statement_span_is_its_own_bytes_not_the_files() {
        let src = "fn main() {\n    println!(\"hello\");\n}\n";
        let mut diags = Diags::new();
        let parsed = SynFrontend.parse_file(FileId(0), src, &mut diags).expect("parses");
        let ItemData::Fn(f) = &parsed.items[0].data else { panic!("not a function") };
        let span = f.body[0].span;
        let text = &src[span.lo as usize..span.hi() as usize];
        assert_eq!(text, "println!(\"hello\");");
    }

    #[test]
    fn a_placeholder_or_a_second_argument_is_refused_by_name() {
        for (src, names) in [
            ("fn main() { println!(\"{} x\", 1); }", "format placeholder"),
            ("fn main() { println!(\"a {}\"); }", "brace"),
            ("fn main() { print!(\"hello\"); }", "`print!`"),
            // The path is checked whole, not by its last segment: a qualified
            // `println!` is a path this compiler cannot resolve.
            ("fn main() { nosuchmodule::println!(\"hello\"); }", "nosuchmodule::println!"),
            ("fn main() { core::println!(\"hello\"); }", "core::println!"),
            ("fn main() { let x = 1; }", "`let` binding"),
        ] {
            let (stmts, _) = expand(src);
            match &stmts[0] {
                // The refusal is the type checker's diagnostic, not expansion's:
                // one owner, one sentence.
                ExpandedStmt::Unsupported { what, .. } => assert!(what.contains(names), "{src}: {what}"),
                other => panic!("{src} must be unsupported, got {other:?}"),
            }
        }
    }
}
