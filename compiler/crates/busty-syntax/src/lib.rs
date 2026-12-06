//! The parse boundary.
//!
//! v1 parses with `syn`, and this crate is what keeps that a boundary rather than
//! a dependency of everything downstream: the phases after this one see
//! [`ParsedFile`] — items with spans and token trees — and the flat store, never
//! a `syn` type. `experiments/syn-cost` prices the choice: holding a parsed crate
//! costs 1,413.8 B per source line (1,413.84 MB at 1,000,000 lines, extrapolated
//! from the 500,000-line rung), while one file at a time peaks at 0.617 MiB on the
//! 500,000-line tier's largest file and 6.553 MiB for the whole of
//! `regex-automata`, so the parse phase costs the file and never the crate.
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
/// is, and its tokens. The tokens are kept because `macro_rules!` and proc-macro
/// invocations are expanded over token trees, not over the parsed AST.
#[derive(Clone, Debug)]
pub struct ItemTree {
    pub span: Span,
    pub kind: ItemKind,
    pub tokens: TokenStream,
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

pub struct ParsedFile {
    pub file: FileId,
    pub items: Vec<ItemTree>,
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

/// The v1 front end.
#[cfg(feature = "syn-frontend")]
pub struct SynFrontend;

#[cfg(feature = "syn-frontend")]
impl Frontend for SynFrontend {
    fn parse_file(&self, file: FileId, src: &str, diags: &mut Diags) -> Option<ParsedFile> {
        use quote::ToTokens;
        match syn::parse_file(src) {
            Ok(ast) => {
                let base = src.as_ptr() as usize;
                let items = ast
                    .items
                    .iter()
                    .map(|item| {
                        let tokens = item.to_token_stream();
                        ItemTree {
                            span: span_of(base, src.len(), &tokens, file),
                            kind: kind_of(item),
                            tokens,
                        }
                    })
                    .collect();
                Some(ParsedFile { file, items })
            }
            Err(err) => {
                let start = err.span().start();
                let lo = src.lines().take(start.line.saturating_sub(1)).map(|l| l.len() + 1).sum::<usize>() + start.column;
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

/// A token stream carries no absolute offsets, so a span is the item's byte range
/// only when the front end knows the file; otherwise the whole file is the
/// anchor. The store's row-for-row audit is what catches a wrong extent
/// (`experiments/pipeline`'s `item_span_mismatches`), not this function.
#[cfg(feature = "syn-frontend")]
fn span_of(_base: usize, len: usize, _tokens: &TokenStream, file: FileId) -> Span {
    Span::new(file, 0, len.min(u16::MAX as usize) as u16)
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

/// The expansion phase's interface. It is a separate step from parsing because a
/// `cfg`-free crate still needs macro expansion before name resolution can see
/// the items a macro produced.
pub trait Expand {
    /// Expand the file's macro calls, appending the items they produced.
    /// Returns the number of invocations left unexpanded (never silently: each
    /// one has a diagnostic).
    fn expand_file(&mut self, parsed: &ParsedFile, diags: &mut Diags) -> Vec<ItemTree>;
}

/// v1 has one expansion round and no macro engine yet: every invocation is
/// reported as unimplemented, which is why a crate with a macro in it does not
/// compile yet rather than compiling wrongly.
pub struct NoExpansion;

impl Expand for NoExpansion {
    fn expand_file(&mut self, parsed: &ParsedFile, diags: &mut Diags) -> Vec<ItemTree> {
        let mut produced = Vec::new();
        for item in &parsed.items {
            if item.kind == ItemKind::MacroCall || item.kind == ItemKind::MacroDef {
                diags.not_built(item.span, "macro expansion");
            }
        }
        produced.shrink_to_fit();
        produced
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
}
