//! A line-oriented recogniser for exactly the grammar [`crate::source`] emits.
//!
//! This is not a Rust parser and does not pretend to be: it accepts the shapes
//! the generator writes and rejects everything else with the line number, so a
//! fixture that drifts out of the grammar is a loud failure rather than a silent
//! empty bundle.
//!
//! Recognised lines, after trimming:
//!
//! ```text
//! // ...                                   comment, skipped
//! pub struct Mark<N> { pub tag: u64 }      item head
//! #[inline]                                attribute, skipped
//! pub fn probe_<N>(v: u64) -> u64 {        function head
//! let <name> = <callee>(<arg>, <imm>);     one statement
//! let m = Mark<N> { tag: <name> };         marker binding, one statement
//! combine(&m, <name>, v)                   tail expression
//! }                                        close
//! ```

use crate::ir::Span;
use crate::source::callee_index;

/// One recognised statement: the text it covers, the local it defines and the
/// helper it calls.
#[derive(Clone, Debug)]
pub struct ParsedStmt {
    pub span: Span,
    pub lhs: String,
    pub callee: u8,
    pub imm: u64,
}

/// One recognised item: its byte span in the source text and its statements.
#[derive(Clone, Debug)]
pub struct ParsedItem {
    pub no: u32,
    pub span: Span,
    pub stmts: Vec<ParsedStmt>,
}

/// Parse the whole text into items, in source order.
pub fn parse_source(text: &str) -> Result<Vec<ParsedItem>, String> {
    let mut items: Vec<ParsedItem> = Vec::new();
    let mut current: Option<ParsedItem> = None;
    let mut in_fn = false;
    let mut at = 0usize;

    for (number, line) in text.split_inclusive('\n').enumerate() {
        let start = at;
        at += line.len();
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("//") || trimmed == "#[inline]" {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("pub struct Mark") {
            let no = rest
                .split_whitespace()
                .next()
                .and_then(|word| word.parse::<u32>().ok())
                .ok_or_else(|| bad(number, trimmed, "item head without an index"))?;
            if current.is_some() {
                return Err(bad(number, trimmed, "item head inside an item"));
            }
            current = Some(ParsedItem {
                no,
                span: Span::new(0, start as u32, line.trim_end().len() as u32),
                stmts: Vec::new(),
            });
            continue;
        }
        if trimmed.starts_with("pub fn probe_") {
            if current.is_none() {
                return Err(bad(number, trimmed, "function head before an item"));
            }
            if !trimmed.ends_with("-> u64 {") {
                return Err(bad(number, trimmed, "function head without a body"));
            }
            in_fn = true;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("let ") {
            let item = current
                .as_mut()
                .ok_or_else(|| bad(number, trimmed, "statement outside an item"))?;
            if !in_fn {
                return Err(bad(number, trimmed, "statement outside a body"));
            }
            item.stmts.push(parse_stmt(number, trimmed, rest, start, line)?);
            continue;
        }
        if trimmed.starts_with("combine(&m,") || trimmed == "combine(&m, v, v)" {
            continue;
        }
        if trimmed == "}" {
            if let Some(mut item) = current.take() {
                item.span.width = (start + line.trim_end().len()) as u32 - item.span.lo;
                item.stmts.shrink_to_fit();
                items.push(item);
            }
            in_fn = false;
            continue;
        }
        return Err(bad(number, trimmed, "unrecognised shape"));
    }

    if current.is_some() {
        return Err("unterminated item at end of source".to_string());
    }
    Ok(items)
}

fn parse_stmt(
    number: usize,
    trimmed: &str,
    rest: &str,
    start: usize,
    line: &str,
) -> Result<ParsedStmt, String> {
    let (lhs, tail) = rest
        .split_once('=')
        .ok_or_else(|| bad(number, trimmed, "statement without `=`"))?;
    let lhs = lhs.trim().to_string();
    if lhs.is_empty() || !lhs.chars().all(|c| c.is_alphanumeric() || c == '_') {
        return Err(bad(number, trimmed, "statement without a plain local name"));
    }
    let tail = tail.trim();
    let span = Span::new(0, start as u32, line.trim_end().len() as u32);

    // `Mark<N> { tag: <name> };` carries no call: the marker binding is a move.
    if tail.starts_with("Mark") {
        if !tail.ends_with(';') {
            return Err(bad(number, trimmed, "marker binding without a `;`"));
        }
        return Ok(ParsedStmt {
            span,
            lhs,
            callee: crate::ir::CALLEE_CALL,
            imm: 0,
        });
    }

    let (callee, args) = tail
        .split_once('(')
        .ok_or_else(|| bad(number, trimmed, "statement without a call"))?;
    let callee = callee_index(callee.trim())
        .ok_or_else(|| bad(number, trimmed, "call to an unknown helper"))?;
    let args = args
        .strip_suffix(");")
        .ok_or_else(|| bad(number, trimmed, "call without a closing `);`"))?;
    let (arg, imm) = args
        .split_once(',')
        .ok_or_else(|| bad(number, trimmed, "call with one argument"))?;
    if arg.trim().is_empty() {
        return Err(bad(number, trimmed, "call without an argument"));
    }
    let imm = imm
        .trim()
        .parse::<u64>()
        .map_err(|_| bad(number, trimmed, "call without a numeric immediate"))?;
    Ok(ParsedStmt {
        span,
        lhs,
        callee,
        imm,
    })
}

fn bad(number: usize, line: &str, why: &str) -> String {
    format!("line {}: {}: {line:?}", number + 1, why)
}
