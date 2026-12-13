//! The server side of the `proc_macro` bridge.
//!
//! A proc-macro dylib's expansion runs *its* copy of the `proc_macro` client, which
//! serializes every request — "stringify this stream", "give me this ident's text",
//! "make a literal from this string" — through function pointers the caller
//! supplies. [`Server`] is that caller. Every method here is one request; the
//! client never sees this crate's types.
//!
//! The representations are chosen so the token operations are real rather than
//! textual: a stream is a `proc_macro2::TokenStream`, which round-trips token
//! trees, punctuation spacing, group delimiters and literal kinds. Spans are ids
//! with no source behind them: the host has no source map, so a macro that asks
//! for a byte range or a file name is refused **by name** rather than answered
//! with a fabricated location.

use std::cell::RefCell;
use std::ops::{Bound, Range};
use std::panic;
use std::str::FromStr;

use proc_macro::bridge::client::Client;
use proc_macro::bridge::server::{Server, SAME_THREAD};
use proc_macro::bridge::{DelimSpan, Diagnostic, ExpnGlobals, Group, Ident, Literal, LitKind, Punct, TokenTree};
use proc_macro::{Delimiter};
use proc_macro2::{Delimiter as PmDelimiter, Spacing, TokenStream as PmStream, TokenTree as PmTree};

use crate::ErrorCode;

/// A refusal for the caller to code, before the crate/macro names are attached.
pub(crate) struct Failure {
    pub(crate) code: ErrorCode,
    pub(crate) message: String,
}

thread_local! {
    /// The identifier strings this host process has handed out, by the id the
    /// client sees. One table for the host's lifetime, not one per expansion:
    /// ident equality is by id, so an id is never reused and nothing is freed.
    static SYMBOLS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// Set by [`refuse`] so a refusal that came from *this* host can be told
    /// apart from one that came from the macro, which is the difference between
    /// a coded "not implemented" and a "the proc macro panicked". The marker,
    /// not an unwind, is what carries the refusal: it outlives the call that
    /// set it and survives an expansion that ran to completion on defaults.
    static REFUSAL: RefCell<Option<String>> = const { RefCell::new(None) };
    /// Diagnostics the macro emitted: `(level, message)`.
    static DIAGNOSTICS: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
}

const DEF_SITE: u32 = 0;
const CALL_SITE: u32 = 1;
const MIXED_SITE: u32 = 2;

/// Run one derive expansion through the dylib's real client.
///
/// The panic hook is silenced for the duration: a panic in the *macro* is caught
/// by the bridge's dispatcher and returned as a `PanicMessage`, so nothing is lost
/// by not printing it, and a panic in *this* server must not print a raw backtrace
/// on a compiler's stderr. The message is carried either way.
///
/// The refusal marker is read *before* the outcome is looked at: a macro that
/// asked for an API this host does not implement is refused even when it went on
/// to answer with a complete expansion, because that expansion was assembled from
/// values [`refuse`] fabricated. Only the outcome of an expansion with no refusal
/// in it is ever emitted.
pub(crate) fn expand_derive(
    client: Client<proc_macro::TokenStream, proc_macro::TokenStream>,
    input: PmStream,
) -> Result<String, Failure> {
    REFUSAL.with(|slot| *slot.borrow_mut() = None);
    DIAGNOSTICS.with(|slot| slot.borrow_mut().clear());

    let previous = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));
    let outcome = client.run(&SAME_THREAD, Host, input, false);
    panic::set_hook(previous);

    let refusal = REFUSAL.with(|slot| slot.borrow_mut().take());
    let diagnostics: Vec<(String, String)> = DIAGNOSTICS.with(|slot| std::mem::take(&mut *slot.borrow_mut()));
    if let Some(message) = refusal {
        return Err(Failure { code: ErrorCode::ApiNotImplemented, message });
    }
    let errors: Vec<String> = diagnostics
        .iter()
        .filter(|(level, _)| level == "Error")
        .map(|(_, message)| message.clone())
        .collect();
    if !errors.is_empty() {
        return Err(Failure {
            code: ErrorCode::MacroDiagnostic,
            message: format!("emitted an error diagnostic: {}", errors.join("; ")),
        });
    }
    match outcome {
        Ok(tokens) => Ok(tokens.to_string()),
        Err(message) => Err(Failure {
            code: ErrorCode::Panicked,
            message: match message.as_str() {
                Some(text) => format!("panicked: {text}"),
                None => "panicked with a payload that is not a string".to_owned(),
            },
        }),
    }
}

struct Host;

impl Server for Host {
    type TokenStream = PmStream;
    type Span = u32;
    type Symbol = u32;

    fn globals(&mut self) -> ExpnGlobals<u32> {
        ExpnGlobals { def_site: DEF_SITE, call_site: CALL_SITE, mixed_site: MIXED_SITE }
    }

    fn intern_symbol(ident: &str) -> u32 {
        SYMBOLS.with(|syms| {
            let mut syms = syms.borrow_mut();
            if let Some(i) = syms.iter().position(|s| s == ident) {
                return i as u32;
            }
            syms.push(ident.to_owned());
            (syms.len() - 1) as u32
        })
    }

    fn with_symbol_string(symbol: &u32, f: impl FnOnce(&str)) {
        SYMBOLS.with(|syms| {
            let syms = syms.borrow();
            f(syms.get(*symbol as usize).map(String::as_str).unwrap_or(""))
        });
    }

    fn injected_env_var(&mut self, var: &str) -> Option<String> {
        std::env::var(var).ok()
    }

    // No incremental state exists in this compiler, so tracking a read is a no-op
    // rather than a claim about a dep graph nobody reads.
    fn track_env_var(&mut self, _var: &str, _value: Option<&str>) {}

    fn track_path(&mut self, _path: &str) {}

    fn literal_from_str(&mut self, text: &str) -> Result<Literal<u32, u32>, String> {
        let parts = parse_literal(text)?;
        Ok(Literal {
            kind: parts.kind,
            symbol: Self::intern_symbol(&parts.value),
            suffix: parts.suffix.map(|s| Self::intern_symbol(&s)),
            span: CALL_SITE,
        })
    }

    fn emit_diagnostic(&mut self, diagnostic: Diagnostic<u32>) {
        DIAGNOSTICS.with(|slot| {
            slot.borrow_mut().push((format!("{:?}", diagnostic.level), diagnostic.message.clone()))
        });
    }

    fn ts_drop(&mut self, _stream: PmStream) {}

    fn ts_clone(&mut self, stream: &PmStream) -> PmStream {
        stream.clone()
    }

    fn ts_is_empty(&mut self, stream: &PmStream) -> bool {
        stream.is_empty()
    }

    fn ts_expand_expr(&mut self, _stream: &PmStream) -> Result<PmStream, ()> {
        record_refusal("TokenStream::expand_expr");
        // An empty expansion: the macro's own expression expansion is discarded
        // with the rest of the result the marker invalidated.
        Ok(PmStream::new())
    }

    fn ts_from_str(&mut self, src: &str) -> Result<PmStream, String> {
        PmStream::from_str(src).map_err(|e| e.to_string())
    }

    fn ts_to_string(&mut self, stream: &PmStream) -> String {
        stream.to_string()
    }

    fn ts_from_token_tree(&mut self, tree: TokenTree<PmStream, u32, u32>) -> PmStream {
        PmStream::from(tree_to_pm(tree))
    }

    fn ts_concat_trees(&mut self, base: Option<PmStream>, trees: Vec<TokenTree<PmStream, u32, u32>>) -> PmStream {
        let mut stream = base.unwrap_or_default();
        stream.extend(trees.into_iter().map(tree_to_pm));
        stream
    }

    fn ts_concat_streams(&mut self, base: Option<PmStream>, streams: Vec<PmStream>) -> PmStream {
        let mut stream = base.unwrap_or_default();
        for part in streams {
            stream.extend(part);
        }
        stream
    }

    fn ts_into_trees(&mut self, stream: PmStream) -> Vec<TokenTree<PmStream, u32, u32>> {
        stream.into_iter().map(pm_to_tree).collect()
    }

    fn span_debug(&mut self, span: u32) -> String {
        format!("busty-span#{span}")
    }

    // Spans are opaque ids: a span is its own start, end and source.
    fn span_parent(&mut self, _span: u32) -> Option<u32> {
        None
    }

    fn span_source(&mut self, span: u32) -> u32 {
        span
    }

    fn span_start(&mut self, span: u32) -> u32 {
        span
    }

    fn span_end(&mut self, span: u32) -> u32 {
        span
    }

    fn span_resolved_at(&mut self, span: u32, _at: u32) -> u32 {
        span
    }

    fn span_save_span(&mut self, span: u32) -> usize {
        span as usize
    }

    fn span_recover_proc_macro_span(&mut self, id: usize) -> u32 {
        id as u32
    }

    // The rest need the expansion's source text, which a host that never read the
    // file does not have. Each is refused by name rather than approximated.
    fn span_byte_range(&mut self, _span: u32) -> Range<usize> {
        refuse("Span::byte_range")
    }

    fn span_line(&mut self, _span: u32) -> usize {
        refuse("Span::line")
    }

    fn span_column(&mut self, _span: u32) -> usize {
        refuse("Span::column")
    }

    fn span_file(&mut self, _span: u32) -> String {
        refuse("Span::file")
    }

    fn span_local_file(&mut self, _span: u32) -> Option<String> {
        refuse("Span::local_file")
    }

    fn span_join(&mut self, _span: u32, _other: u32) -> Option<u32> {
        refuse("Span::join")
    }

    fn span_subspan(&mut self, _span: u32, _start: Bound<usize>, _end: Bound<usize>) -> Option<u32> {
        refuse("Span::subspan")
    }

    fn span_source_text(&mut self, _span: u32) -> Option<String> {
        refuse("Span::source_text")
    }

    fn symbol_normalize_and_validate_ident(&mut self, _text: &str) -> Result<u32, ()> {
        record_refusal("a non-ASCII identifier");
        // The id has to be one this host's own table holds: `Ok(0)` would name
        // whatever symbol was interned first, and an id never handed out is not
        // in the table at all. The empty string is interned here, resolves to
        // "", and is what an identifier this host cannot spell reads back as.
        Ok(Self::intern_symbol(""))
    }
}

/// A refusal: record why, then answer with a value the caller's signature
/// already permits.
///
/// It used to panic, and the unwind was the message carrier: the panic crossed
/// the bridge's callbacks and `expand_derive` read it back as a `PanicMessage`.
/// That made a coded refusal depend on the compiler's panic strategy — under
/// `panic = "abort"` a panic here could not cross the callbacks, and a `BUSTY002`
/// degrades into a `BUSTY004 host-exited`. Recording the marker and returning is
/// what lets this host be built without unwind tables: the expansion runs to
/// completion on defaults, and `expand_derive` discards that result because the
/// marker is set.
fn refuse<T: Default>(api: &str) -> T {
    record_refusal(api);
    T::default()
}

/// Record the *first* refusal of this expansion, which is the API the macro
/// asked for first and the one the diagnostic should name; later ones are a
/// consequence of running on the defaults the first one produced.
fn record_refusal(api: &str) {
    let message = format!("asked for the proc_macro API `{api}`, which busty-macro-host does not implement");
    REFUSAL.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            *slot = Some(message);
        }
    });
}

/// A refused token tree, in this host's representation: an empty `None`-delimited
/// group, the one token tree whose construction cannot fail. A tree cannot use
/// [`refuse`]'s default, and a value that panicked here would be a second panic —
/// which is the failure this redesign exists to remove.
fn refuse_tree(api: &str) -> PmTree {
    record_refusal(api);
    PmTree::Group(proc_macro2::Group::new(PmDelimiter::None, PmStream::new()))
}

/// A refused token tree, in the bridge's representation: the same neutral group
/// with the call-site span every tree this host builds carries.
fn refuse_bridge_tree(api: &str) -> TokenTree<PmStream, u32, u32> {
    record_refusal(api);
    TokenTree::Group(Group {
        delimiter: Delimiter::None,
        stream: Some(PmStream::new()),
        span: DelimSpan::from_single(CALL_SITE),
    })
}

fn pm_delimiter(delimiter: Delimiter) -> PmDelimiter {
    match delimiter {
        Delimiter::Parenthesis => PmDelimiter::Parenthesis,
        Delimiter::Brace => PmDelimiter::Brace,
        Delimiter::Bracket => PmDelimiter::Bracket,
        Delimiter::None => PmDelimiter::None,
    }
}

fn bridge_delimiter(delimiter: PmDelimiter) -> Delimiter {
    match delimiter {
        PmDelimiter::Parenthesis => Delimiter::Parenthesis,
        PmDelimiter::Brace => Delimiter::Brace,
        PmDelimiter::Bracket => Delimiter::Bracket,
        PmDelimiter::None => Delimiter::None,
    }
}

fn symbol_text(symbol: u32) -> String {
    SYMBOLS.with(|syms| syms.borrow().get(symbol as usize).cloned().unwrap_or_default())
}

/// A token tree from the client, in this host's representation.
fn tree_to_pm(tree: TokenTree<PmStream, u32, u32>) -> PmTree {
    match tree {
        TokenTree::Group(group) => PmTree::Group(proc_macro2::Group::new(
            pm_delimiter(group.delimiter),
            group.stream.unwrap_or_default(),
        )),
        TokenTree::Punct(punct) => PmTree::Punct(proc_macro2::Punct::new(
            punct.ch as char,
            if punct.joint { Spacing::Joint } else { Spacing::Alone },
        )),
        TokenTree::Ident(ident) => {
            let text = symbol_text(ident.sym);
            let text = if ident.is_raw { format!("r#{text}") } else { text };
            ident_tree(&text)
        }
        TokenTree::Literal(literal) => {
            let suffix = literal.suffix.map(symbol_text);
            let source = assemble_literal(literal.kind, &symbol_text(literal.symbol), suffix.as_deref());
            match proc_macro2::Literal::from_str(&source) {
                Ok(literal) => PmTree::Literal(literal),
                Err(_) => refuse_tree("a literal the host could not reassemble from the bridge"),
            }
        }
    }
}

/// One identifier's token tree, parsed from its text so keywords and raw idents
/// are represented by the same lexer the compiler will see.
fn ident_tree(text: &str) -> PmTree {
    if let Ok(stream) = PmStream::from_str(text) {
        if let Some(tree @ PmTree::Ident(_)) = stream.into_iter().next() {
            return tree;
        }
    }
    refuse_tree("an identifier the host could not represent")
}

/// A token tree from this host, as the bridge's representation.
fn pm_to_tree(tree: PmTree) -> TokenTree<PmStream, u32, u32> {
    match tree {
        PmTree::Group(group) => TokenTree::Group(Group {
            delimiter: bridge_delimiter(group.delimiter()),
            stream: Some(group.stream()),
            span: DelimSpan::from_single(CALL_SITE),
        }),
        PmTree::Punct(punct) => TokenTree::Punct(Punct {
            ch: punct.as_char() as u8,
            joint: punct.spacing() == Spacing::Joint,
            span: CALL_SITE,
        }),
        PmTree::Ident(ident) => {
            let text = ident.to_string();
            let (is_raw, plain) = match text.strip_prefix("r#") {
                Some(rest) => (true, rest.to_owned()),
                None => (false, text),
            };
            TokenTree::Ident(Ident { sym: Host::intern_symbol(&plain), is_raw, span: CALL_SITE })
        }
        PmTree::Literal(literal) => match splice_literal(&literal.to_string()) {
            Some(parts) => TokenTree::Literal(Literal {
                kind: parts.kind,
                symbol: Host::intern_symbol(&parts.value),
                suffix: parts.suffix.map(|s| Host::intern_symbol(&s)),
                span: CALL_SITE,
            }),
            None => refuse_bridge_tree("a literal the host could not splice into the bridge"),
        },
    }
}

/// A literal's parts, in the convention the bridge uses: `value` is what sits
/// between the quotes (escapes as written) and `suffix` follows the closing
/// quote. For integers and floats `value` is the digits.
struct LiteralParts {
    kind: LitKind,
    value: String,
    suffix: Option<String>,
}

/// Split one literal's source text into the bridge's parts.
///
/// `quote_at` is the *index of the opening quote*, so the value is the bytes
/// between the quote and the closing quote one byte past `value_end`. The index is
/// zero for `"…"` and `'…'`, one for `b"…"`, `c"…"` and `b'…'`, and past the
/// prefixes for the raw forms; every one of them has to name the quote itself.
fn splice_literal(text: &str) -> Option<LiteralParts> {
    let bytes = text.as_bytes();
    let (kind, quote_at, hashes, quote) = if text.starts_with("\"") {
        (LitKind::Str, 0, 0, b'"')
    } else if text.starts_with("b\"") {
        (LitKind::ByteStr, 1, 0, b'"')
    } else if text.starts_with("c\"") {
        (LitKind::CStr, 1, 0, b'"')
    } else if text.starts_with("b'") {
        (LitKind::Byte, 1, 0, b'\'')
    } else if text.starts_with('\'') {
        (LitKind::Char, 0, 0, b'\'')
    } else if let Some((base, len)) = raw_prefix(text) {
        let mut hashes = 0;
        while bytes.get(len + hashes) == Some(&b'#') {
            hashes += 1;
        }
        let kind = match base {
            'b' => LitKind::ByteStrRaw(hashes as u8),
            'c' => LitKind::CStrRaw(hashes as u8),
            _ => LitKind::StrRaw(hashes as u8),
        };
        (kind, len + hashes, hashes, b'"')
    } else {
        return split_number(text);
    };
    if bytes.get(quote_at) != Some(&quote) {
        return None;
    }
    let close_len = 1 + hashes;
    if text.len() < quote_at + 1 + close_len {
        return None;
    }
    let value_end = text.len() - close_len;
    if bytes.get(value_end) != Some(&quote) {
        return None;
    }
    // A quoted literal cannot carry a suffix in Rust's grammar.
    Some(LiteralParts { kind, value: text[quote_at + 1..value_end].to_owned(), suffix: None })
}

/// The prefix of a raw literal (`r`, `br`, `cr`) and its length in bytes.
fn raw_prefix(text: &str) -> Option<(char, usize)> {
    if text.starts_with("br") || text.starts_with("cr") {
        let kind = text.chars().next()?;
        Some((kind, 2))
    } else if text.starts_with('r') {
        Some(('r', 1))
    } else {
        None
    }
}

fn split_number(text: &str) -> Option<LiteralParts> {
    let bytes = text.as_bytes();
    if !bytes.first()?.is_ascii_digit() {
        return None;
    }
    let base = if text.starts_with("0x") || text.starts_with("0X") {
        16
    } else if text.starts_with("0o") || text.starts_with("0O") {
        8
    } else if text.starts_with("0b") || text.starts_with("0B") {
        2
    } else {
        10
    };
    let mut i = if base == 10 { 0 } else { 2 };
    let mut float = false;
    while i < bytes.len() {
        let ch = bytes[i];
        match ch {
            b'0'..=b'9' | b'_' => i += 1,
            b'.' if base == 10 && !float => {
                float = true;
                i += 1;
            }
            b'e' | b'E' if base == 10 => {
                float = true;
                i += 1;
                if matches!(bytes.get(i), Some(b'+') | Some(b'-')) {
                    i += 1;
                }
            }
            c if base == 16 && (c | 0x20).is_ascii_hexdigit() => i += 1,
            _ => break,
        }
    }
    let suffix = &text[i..];
    if !suffix.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    Some(LiteralParts {
        kind: if float { LitKind::Float } else { LitKind::Integer },
        value: text[..i].to_owned(),
        suffix: if suffix.is_empty() { None } else { Some(suffix.to_owned()) },
    })
}

fn parse_literal(text: &str) -> Result<LiteralParts, String> {
    PmStream::from_str(text).map_err(|e| e.to_string()).and_then(|stream| {
        let mut trees = stream.into_iter();
        match (trees.next(), trees.next()) {
            (Some(PmTree::Literal(literal)), None) => {
                splice_literal(&literal.to_string()).ok_or_else(|| format!("`{text}` is not one literal"))
            }
            _ => Err(format!("`{text}` is not exactly one literal")),
        }
    })
}

fn assemble_literal(kind: LitKind, value: &str, suffix: Option<&str>) -> String {
    let suffix = suffix.unwrap_or("");
    match kind {
        LitKind::Byte => format!("b'{value}'{suffix}"),
        LitKind::Char => format!("'{value}'{suffix}"),
        LitKind::Str => format!("\"{value}\"{suffix}"),
        LitKind::StrRaw(n) => format!("r{0}\"{value}\"{0}{suffix}", "#".repeat(n as usize)),
        LitKind::ByteStr => format!("b\"{value}\"{suffix}"),
        LitKind::ByteStrRaw(n) => format!("br{0}\"{value}\"{0}{suffix}", "#".repeat(n as usize)),
        LitKind::CStr => format!("c\"{value}\"{suffix}"),
        LitKind::CStrRaw(n) => format!("cr{0}\"{value}\"{0}{suffix}", "#".repeat(n as usize)),
        LitKind::Integer | LitKind::Float | LitKind::ErrWithGuar => format!("{value}{suffix}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(text: &str) -> String {
        let parts = splice_literal(text).unwrap_or_else(|| panic!("`{text}` did not splice"));
        assemble_literal(parts.kind, &parts.value, parts.suffix.as_deref())
    }

    #[test]
    fn every_quoted_literal_form_splices_at_its_own_quote() {
        // The index of the opening quote is what the off-by-one got wrong, so
        // every form is named here rather than one from each family.
        for text in [
            "\"hi\"",
            "\"a\\\"b\"",
            "b\"hi\"",
            "c\"hi\"",
            "b'h'",
            "'h'",
            "'\\n'",
            "r\"hi\"",
            "r#\"hi\"#",
            "r##\"hi\"##",
            "br\"hi\"",
            "br#\"hi\"#",
            "cr\"hi\"",
            "cr#\"hi\"#",
        ] {
            assert_eq!(round_trip(text), text, "`{text}` did not survive the round trip");
        }
    }

    #[test]
    fn a_numeric_literal_keeps_its_digits_and_suffix() {
        assert_eq!(round_trip("42"), "42");
        assert_eq!(round_trip("0xffu8"), "0xffu8");
        assert_eq!(round_trip("1.5e3"), "1.5e3");
    }

    #[test]
    fn a_value_that_is_not_one_literal_is_refused() {
        assert!(splice_literal("").is_none());
        assert!(splice_literal("\"unterminated").is_none());
        assert!(splice_literal("x").is_none());
    }
}
