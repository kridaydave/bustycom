//! A zero-copy lexer over a single function body's bytes.
//!
//! Every token is two `u32` byte offsets into the source — no `String`, no
//! `Vec`, no per-token heap allocation. The parser slices the source at those
//! offsets only when it needs a token's text (an identifier's name, a literal's
//! spelling), so the lexer's whole output is one flat `Vec<Token>` that a
//! recursive-descent parser walks by index.
//!
//! The grammar is the Rust token grammar this compiler's bodies use: keywords and
//! identifiers (raw idents `r#…` included), lifetimes, all six literal families
//! with their suffixes and escapes, line and nested block comments, and every
//! punctuator — including the multi-byte ones (`::`, `->`, `=>`, `..`, `..=`,
//! `&&`, `<<`, `>>`, and the compound-assignment forms) consumed longest-first.
//!
//! Two facts about the byte offsets the lexer emits are load-bearing for the
//! parser and the differential test:
//!
//! * `lo`/`hi` are **absolute** file byte offsets: the caller hands the lexer the
//!   offset of the first byte of the slice it is given, and every token is
//!   reported relative to that. A `Span` is `Span::new(file, tok.lo, tok.hi - tok.lo)`.
//! * a token's `hi` is one past its last byte, so `src[lo..hi]` is exactly the
//!   token's source text — which is what a `syn` span's `lo`/`width` also cover,
//!   and is why the two front ends can be compared span for span.

use busty_span::FileId;

/// One delimiter kind, so the parser can match brackets without re-reading text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Delim {
    Paren,
    Bracket,
    Brace,
}

impl Delim {
    pub fn opening(self) -> u8 {
        match self {
            Delim::Paren => b'(',
            Delim::Bracket => b'[',
            Delim::Brace => b'{',
        }
    }

    pub fn closing(self) -> u8 {
        match self {
            Delim::Paren => b')',
            Delim::Bracket => b']',
            Delim::Brace => b'}',
        }
    }
}

/// What a token is. Punctuation is left as `Punct` and its exact spelling is read
/// from the source slice, because the parser conditions on spellings (`->` vs `-`)
/// and there is no value in enumerating forty operator variants to re-derive the
/// bytes they came from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// An identifier or keyword. Which of the two it is is a question about the
    /// text, so the parser asks; `_` is lexed as an identifier too.
    Ident,
    /// `'a`, `'static`, `'_`.
    Lifetime,
    /// `123`, `0xff`, `0b1010`, `0o77`, `1_000`, `1u64`.
    Int,
    /// `1.0`, `1e9`, `1.5e-3`, `1f32`.
    Float,
    /// `"…"`.
    Str,
    /// `r"…"`, `r#"…"#`.
    RawStr,
    /// `b"…"`, `br"…"`, `br#"…"#`.
    ByteStr,
    /// `c"…"`, `cr"…"`.
    CStr,
    /// `'a'`, `'\n'`, `'\u{80}'`.
    Char,
    /// `b'x'`.
    Byte,
    /// A punctuator: one or more of `!#$%&*+,-./:;<=>?@^|~`.
    Punct,
    /// `(`, `[`, `{`.
    Open(Delim),
    /// `)`, `]`, `}`.
    Close(Delim),
    /// The end of the token stream.
    Eof,
}

/// One token: its kind and the absolute `[lo, hi)` byte range it covers.
#[derive(Clone, Copy, Debug)]
pub struct Token {
    pub kind: Kind,
    pub lo: u32,
    pub hi: u32,
}

impl Token {
    #[inline]
    pub fn text<'a>(&self, src: &'a str) -> &'a str {
        &src[self.lo as usize..self.hi as usize]
    }

    /// This token as a span in `file`. The width is clamped to `u16::MAX` for the
    /// same reason [`busty_span::Span`] clamps every width (store: 8-byte span).
    pub fn span(&self, file: FileId) -> busty_span::Span {
        let width = (self.hi - self.lo).min(u16::MAX as u32) as u16;
        busty_span::Span::new(file, self.lo, width)
    }
}

/// Why a byte slice is not a token stream this lexer reads.
#[derive(Clone, Debug)]
pub struct LexError {
    /// The absolute file offset the problem starts at.
    pub lo: u32,
    pub message: String,
}

/// The result of lexing: the flat token vector and the source it indexes into.
///
/// Tokens carry **absolute** file offsets (see [`Token`]), while `src` is only the
/// slice they were lexed from. `base` is the absolute offset of `src[0]`, so
/// [`Lexed::text`] subtracts it to index the slice correctly.
pub struct Lexed<'a> {
    pub tokens: Vec<Token>,
    pub src: &'a str,
    pub file: FileId,
    pub base: u32,
}

impl<'a> Lexed<'a> {
    /// The source text one token covers. `tok.lo`/`tok.hi` are absolute, so the
    /// slice is indexed at `tok.lo - base`.
    pub fn text(&self, tok: &Token) -> &'a str {
        let lo = (tok.lo - self.base) as usize;
        let hi = (tok.hi - self.base) as usize;
        &self.src[lo..hi]
    }
}

/// Lex `src` (which begins at absolute file offset `base`) for `file`.
///
/// The token vector always ends with exactly one [`Kind::Eof`] token whose range
/// is empty and sits at `base + src.len()`.
pub fn lex(src: &str, file: FileId, base: u32) -> Result<Lexed<'_>, LexError> {
    let bytes = src.as_bytes();
    let mut tokens: Vec<Token> = Vec::with_capacity(bytes.len() / 3 + 8);
    let mut i = 0usize;
    let len = bytes.len();
    while i < len {
        let start = i;
        let b = bytes[i];
        match b {
            b' ' | b'\t' | b'\r' | b'\n' => {
                i += 1;
                continue;
            }
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                i += 2;
                while i < len && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                i = skip_block_comment(bytes, i, base)?;
                continue;
            }
            b'(' => {
                push(&mut tokens, Kind::Open(Delim::Paren), start, start + 1, base);
                i += 1;
                continue;
            }
            b'[' => {
                push(&mut tokens, Kind::Open(Delim::Bracket), start, start + 1, base);
                i += 1;
                continue;
            }
            b'{' => {
                push(&mut tokens, Kind::Open(Delim::Brace), start, start + 1, base);
                i += 1;
                continue;
            }
            b')' => {
                push(&mut tokens, Kind::Close(Delim::Paren), start, start + 1, base);
                i += 1;
                continue;
            }
            b']' => {
                push(&mut tokens, Kind::Close(Delim::Bracket), start, start + 1, base);
                i += 1;
                continue;
            }
            b'}' => {
                push(&mut tokens, Kind::Close(Delim::Brace), start, start + 1, base);
                i += 1;
                continue;
            }
            b'"' => {
                i = skip_string(bytes, i, base)?;
                push(&mut tokens, Kind::Str, start, i, base);
                continue;
            }
            b'\'' => {
                let (kind, next) = lex_quote(bytes, i, base)?;
                i = next;
                push(&mut tokens, kind, start, i, base);
                continue;
            }
            b'b' | b'c' | b'r' if literal_prefix(bytes, i).is_some() => {
                let (kind, next) = lex_prefixed_literal(bytes, i, base)?;
                i = next;
                push(&mut tokens, kind, start, i, base);
                continue;
            }
            _ if b.is_ascii_digit() => {
                let (kind, next) = lex_number(bytes, i, base)?;
                i = next;
                push(&mut tokens, kind, start, i, base);
                continue;
            }
            _ if is_ident_start(b) => {
                // `r#name` is a raw identifier: `r`, `#`, then an ident. (A raw
                // *string* `r#"…"` was taken by `literal_prefix` above, so a `#`
                // here can only introduce a raw ident.)
                if b == b'r' && bytes.get(i + 1) == Some(&b'#') && bytes.get(i + 2).copied().is_some_and(is_ident_start) {
                    i += 2;
                } else {
                    i += 1;
                }
                while i < len && is_ident_continue(bytes[i]) {
                    i += 1;
                }
                push(&mut tokens, Kind::Ident, start, i, base);
                continue;
            }
            _ => {
                let next = lex_punct(bytes, i).ok_or_else(|| LexError {
                    lo: absolute(base, i),
                    message: format!("the byte `{}` does not begin a token", escaped(b)),
                })?;
                i = next;
                push(&mut tokens, Kind::Punct, start, i, base);
                continue;
            }
        }
    }
    tokens.push(Token { kind: Kind::Eof, lo: absolute(base, len), hi: absolute(base, len) });
    Ok(Lexed { tokens, src, file, base })
}

fn push(out: &mut Vec<Token>, kind: Kind, lo: usize, hi: usize, base: u32) {
    out.push(Token { kind, lo: absolute(base, lo), hi: absolute(base, hi) });
}

#[inline]
fn absolute(base: u32, local: usize) -> u32 {
    base.saturating_add(local as u32)
}

fn escaped(b: u8) -> String {
    if b.is_ascii_graphic() {
        (b as char).to_string()
    } else {
        format!("\\x{b:02x}")
    }
}

#[inline]
pub fn is_ident_start(b: u8) -> bool {
    b == b'_' || b.is_ascii_alphabetic() || b >= 0x80
}

#[inline]
pub fn is_ident_continue(b: u8) -> bool {
    b == b'_' || b.is_ascii_alphanumeric() || b >= 0x80
}

/// The byte length of the UTF-8 scalar value starting at `at`, or 0 if the bytes
/// there are not a well-formed UTF-8 sequence (a malformed literal is refused by
/// the parser when it reads the text, so the lexer only needs a plausible width).
fn utf8_scalar_width(bytes: &[u8], at: usize) -> usize {
    match bytes.get(at) {
        None => 0,
        Some(b) if b & 0x80 == 0 => 1,
        Some(b) if b & 0xE0 == 0xC0 => 2,
        Some(b) if b & 0xF0 == 0xE0 => 3,
        Some(b) if b & 0xF8 == 0xF0 => 4,
        _ => 0,
    }
}

/// Skip a `/* … */` comment, counting nested `/*` so the close matches its open.
fn skip_block_comment(bytes: &[u8], at: usize, base: u32) -> Result<usize, LexError> {
    let len = bytes.len();
    let mut i = at + 2;
    let mut open = 1usize;
    while i < len {
        if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
            open += 1;
            i += 2;
        } else if bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/') {
            open -= 1;
            i += 2;
            if open == 0 {
                return Ok(i);
            }
        } else {
            i += 1;
        }
    }
    Err(LexError { lo: absolute(base, at), message: "a block comment is not closed".to_owned() })
}

/// Skip a plain `"…"` string starting at `at` (which is the opening quote),
/// honouring `\` escapes. Returns one past the closing quote.
fn skip_string(bytes: &[u8], at: usize, base: u32) -> Result<usize, LexError> {
    let len = bytes.len();
    let mut i = at + 1;
    while i < len {
        match bytes[i] {
            b'\\' => i += 2,
            b'"' => return Ok(i + 1),
            _ => i += 1,
        }
    }
    Err(LexError { lo: absolute(base, at), message: "a string literal is not closed".to_owned() })
}

/// Classify a byte that starts a prefixed literal (`b`, `c`, `r`): is it the first
/// byte of a raw/byte/C string, or an ordinary identifier character? Returns the
/// literal kind, or `None` when the byte is just the start of an identifier.
fn literal_prefix(bytes: &[u8], at: usize) -> Option<Kind> {
    match bytes[at] {
        b'b' => match bytes.get(at + 1) {
            Some(b'"') => Some(Kind::ByteStr),
            Some(b'\'') => Some(Kind::Byte),
            Some(b'r') => match bytes.get(at + 2) {
                Some(b'"') => Some(Kind::ByteStr),
                Some(b'#') => Some(Kind::ByteStr),
                _ => None,
            },
            _ => None,
        },
        b'c' => match bytes.get(at + 1) {
            Some(b'"') => Some(Kind::CStr),
            Some(b'r') => match bytes.get(at + 2) {
                Some(b'"') => Some(Kind::CStr),
                Some(b'#') => Some(Kind::CStr),
                _ => None,
            },
            _ => None,
        },
        b'r' => {
            // `r"…"` / `r#"…"#` are raw strings; `r#ident` is a raw identifier,
            // which is not a literal, and `r` alone an identifier.
            if bytes.get(at + 1) == Some(&b'"') {
                Some(Kind::RawStr)
            } else if bytes.get(at + 1) == Some(&b'#') {
                let mut i = at + 2;
                while bytes.get(i) == Some(&b'#') {
                    i += 1;
                }
                match bytes.get(i) {
                    Some(b'"') => Some(Kind::RawStr),
                    _ => None,
                }
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Lex a prefixed literal (`b"…"`, `br#"…"#`, `c"…"`, `r"…"`, `b'x'`). Returns the
/// kind and one past the last byte.
fn lex_prefixed_literal(bytes: &[u8], at: usize, base: u32) -> Result<(Kind, usize), LexError> {
    let kind = literal_prefix(bytes, at).expect("caller checked");
    if kind == Kind::Byte {
        // `b'x'`: the same shape as a char literal, one byte later.
        let (_, end) = lex_quote(bytes, at + 1, base)?;
        return Ok((Kind::Byte, end));
    }
    let quote = match kind {
        Kind::RawStr | Kind::ByteStr | Kind::CStr => {
            // The quote is the byte after the `r`, or after the hashes.
            let mut i = at + 1;
            while i < bytes.len() && bytes[i] != b'"' {
                i += 1;
            }
            i
        }
        _ => unreachable!(),
    };
    let raw = matches!(kind, Kind::RawStr) || matches!(bytes.get(at + 1), Some(&b'r'));
    let end = if raw {
        skip_raw_string(bytes, quote, base)?
    } else {
        skip_string(bytes, quote, base)?
    };
    Ok((kind, end))
}

/// Skip a raw string body that opens at `quote`; the closing hashes mirror the
/// opening ones. Returns one past the trailing hashes.
fn skip_raw_string(bytes: &[u8], quote: usize, base: u32) -> Result<usize, LexError> {
    let len = bytes.len();
    // Count the hashes between the `r` and the quote by walking back from `quote`.
    let mut hashes = 0usize;
    let mut back = quote;
    while back > 0 && bytes[back - 1] == b'#' {
        hashes += 1;
        back -= 1;
    }
    let mut i = quote + 1;
    while i < len {
        if bytes[i] == b'"' {
            let mut close = 0usize;
            let mut j = i + 1;
            while close < hashes && bytes.get(j) == Some(&b'#') {
                close += 1;
                j += 1;
            }
            if close == hashes {
                return Ok(j);
            }
        }
        i += 1;
    }
    Err(LexError { lo: absolute(base, quote), message: "a raw string literal is not closed".to_owned() })
}

/// Disambiguate a `'` byte: a char literal (`'a'`, `'\n'`) or a lifetime (`'a`).
fn lex_quote(bytes: &[u8], at: usize, base: u32) -> Result<(Kind, usize), LexError> {
    let len = bytes.len();
    let next = at + 1;
    if next >= len {
        return Err(LexError { lo: absolute(base, at), message: "a `'` that begins neither a character literal nor a lifetime".to_owned() });
    }
    // `'\…'`: an escape, then a closing quote.
    if bytes[next] == b'\\' {
        let mut i = next + 1;
        // `\u{…}`, `\x41`, or a single escaped char.
        if bytes.get(i) == Some(&b'u') && bytes.get(i + 1) == Some(&b'{') {
            i += 2;
            while i < len && bytes[i] != b'}' {
                i += 1;
            }
            i += 1;
        } else if bytes.get(i) == Some(&b'x') {
            i += 3;
        } else {
            i += 1;
        }
        if bytes.get(i) == Some(&b'\'') {
            return Ok((Kind::Char, i + 1));
        }
        return Err(LexError { lo: absolute(base, at), message: "a character literal is not closed".to_owned() });
    }
    // `'x'`: exactly one UTF-8 scalar value, then a closing quote. A `'` followed
    // by more than one identifier character (and no immediate close) is a lifetime,
    // not a char. So decide by trying to measure exactly one scalar value and check
    // for the closing quote; failing that, treat what follows as a lifetime.
    let width = utf8_scalar_width(bytes, next);
    if width > 0 && bytes.get(next + width) == Some(&b'\'') {
        return Ok((Kind::Char, next + width + 1));
    }
    if is_ident_start(bytes[next]) {
        let mut i = next;
        while i < len && is_ident_continue(bytes[i]) {
            i += 1;
        }
        return Ok((Kind::Lifetime, i));
    }
    Err(LexError { lo: absolute(base, at), message: "a `'` that begins neither a character literal nor a lifetime".to_owned() })
}

/// Lex an integer or float literal: digits with `_` separators, a radix prefix, and
/// an optional suffix. A `.` followed by a digit (not by another `.` or an
/// identifier char) makes it a float, as does a `e`/`E` exponent.
fn lex_number(bytes: &[u8], at: usize, base: u32) -> Result<(Kind, usize), LexError> {
    let len = bytes.len();
    let mut i = at;
    // Radix prefix.
    let mut radix = 10u32;
    if bytes[i] == b'0' && i + 1 < len {
        match bytes[i + 1] {
            b'x' | b'X' => {
                radix = 16;
                i += 2;
            }
            b'o' | b'O' => {
                radix = 8;
                i += 2;
            }
            b'b' | b'B' => {
                radix = 2;
                i += 2;
            }
            _ => {}
        }
    }
    let mut saw_digit = false;
    if radix == 10 {
        while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
            saw_digit |= bytes[i].is_ascii_digit();
            i += 1;
        }
    } else {
        while i < len && (is_radix_digit(bytes[i], radix) || bytes[i] == b'_') {
            saw_digit |= bytes[i] != b'_';
            i += 1;
        }
    }
    if !saw_digit {
        return Err(LexError { lo: absolute(base, at), message: "a number literal has no digits".to_owned() });
    }
    // Float: only from base 10, and only when the dot is followed by a digit or is
    // a lone trailing dot that is not a range (`1.` and `1.0` are floats; `1..2`
    // is a range).
    if radix == 10 && i < len && bytes[i] == b'.' {
        let after = bytes.get(i + 1).copied();
        let range = after == Some(b'.');
        let field = after.is_some_and(is_ident_start);
        if !range && !field {
            // `1.` or `1.0…`.
            i += 1;
            while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                i += 1;
            }
            if i < len && (bytes[i] == b'e' || bytes[i] == b'E') {
                i = skip_exponent(bytes, i);
            }
            i = skip_suffix(bytes, i);
            return Ok((Kind::Float, i));
        }
    }
    if radix == 10 && i < len && (bytes[i] == b'e' || bytes[i] == b'E') {
        i = skip_exponent(bytes, i);
        i = skip_suffix(bytes, i);
        return Ok((Kind::Float, i));
    }
    i = skip_suffix(bytes, i);
    Ok((Kind::Int, i))
}

fn is_radix_digit(b: u8, radix: u32) -> bool {
    match radix {
        2 => (b'0'..=b'1').contains(&b),
        8 => (b'0'..=b'7').contains(&b),
        16 => b.is_ascii_hexdigit(),
        _ => b.is_ascii_digit(),
    }
}

fn skip_exponent(bytes: &[u8], at: usize) -> usize {
    let mut i = at + 1;
    if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
        i += 1;
    }
    while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
        i += 1;
    }
    i
}

/// A literal suffix is `[A-Za-z_][A-Za-z0-9_]*` glued to the digits. `i64`, `u8`,
/// `f32`, `usize` all read this way; the parser judges which suffixes are real.
fn skip_suffix(bytes: &[u8], at: usize) -> usize {
    let mut i = at;
    if i < bytes.len() && is_ident_start(bytes[i]) {
        i += 1;
        while i < bytes.len() && is_ident_continue(bytes[i]) {
            i += 1;
        }
    }
    i
}

/// Lex one punctuator, longest match first. Returns one past its last byte.
///
/// The three-operand forms (`>>=`, `<<=`) and the generics-closing `>>` are lexed
/// whole; the parser splits a `>>`/`>=`/`>>=` back into single `>` when a type
/// argument list closes, which is exactly what `syn` does with the same bytes.
fn lex_punct(bytes: &[u8], at: usize) -> Option<usize> {
    const THREE: [&[u8]; 4] = [b"<<=", b">>=", b"...", b"..="];
    const TWO: [&[u8]; 20] = [
        b"::", b"->", b"=>", b"..", b"==", b"!=", b"<=", b">=", b"&&", b"||", b"<<", b">>", b"+=", b"-=",
        b"*=", b"/=", b"%=", b"^=", b"&=", b"|=",
    ];
    for p in THREE {
        if bytes.len() >= at + 3 && &bytes[at..at + 3] == p {
            return Some(at + 3);
        }
    }
    for p in TWO {
        if bytes.len() >= at + 2 && &bytes[at..at + 2] == p {
            return Some(at + 2);
        }
    }
    const SINGLE: &[u8] = b"!#$%&*+,-./:;<=>?@^|~";
    if SINGLE.contains(&bytes[at]) {
        return Some(at + 1);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(src: &str) -> Vec<Kind> {
        lex(src, FileId(0), 0).unwrap().tokens.iter().map(|t| t.kind).collect()
    }

    fn texts(src: &str) -> Vec<String> {
        let lexed = lex(src, FileId(0), 0).unwrap();
        lexed.tokens.iter().filter(|t| t.kind != Kind::Eof).map(|t| t.text(src).to_owned()).collect()
    }

    #[test]
    fn identifiers_and_keywords_are_one_kind() {
        let src = "let x = foo_bar1;";
        let lexed = lex(src, FileId(0), 0).unwrap();
        assert_eq!(lexed.tokens[0].text(src), "let");
        assert_eq!(lexed.tokens[1].text(src), "x");
        assert_eq!(lexed.tokens[2].text(src), "=");
        assert_eq!(lexed.tokens[3].text(src), "foo_bar1");
    }

    #[test]
    fn raw_identifiers_are_read_whole() {
        let src = "r#type";
        let lexed = lex(src, FileId(0), 0).unwrap();
        assert_eq!(lexed.tokens[0].text(src), "r#type");
        assert_eq!(lexed.tokens[0].kind, Kind::Ident);
    }

    #[test]
    fn lifetimes_and_chars_are_distinguished() {
        assert_eq!(texts("'a"), vec!["'a"]);
        assert_eq!(texts("'static"), vec!["'static"]);
        assert_eq!(texts("'a'"), vec!["'a'"]);
        assert_eq!(kinds("'a'")[0], Kind::Char);
        assert_eq!(kinds("'a")[0], Kind::Lifetime);
        assert_eq!(texts("'\\n'"), vec!["'\\n'"]);
        assert_eq!(texts("'\\''"), vec!["'\\''"]);
        assert_eq!(texts("'\\u{80}'"), vec!["'\\u{80}'"]);
    }

    #[test]
    fn all_literal_families_lex() {
        assert_eq!(kinds("\"hi\"")[0], Kind::Str);
        assert_eq!(kinds("r\"hi\"")[0], Kind::RawStr);
        assert_eq!(kinds("r#\"a\"#")[0], Kind::RawStr);
        assert_eq!(kinds("b\"hi\"")[0], Kind::ByteStr);
        assert_eq!(kinds("br#\"a\"#")[0], Kind::ByteStr);
        assert_eq!(kinds("b'x'")[0], Kind::Byte);
        assert_eq!(kinds("c\"hi\"")[0], Kind::CStr);
        assert_eq!(kinds("123")[0], Kind::Int);
        assert_eq!(kinds("0xff")[0], Kind::Int);
        assert_eq!(kinds("0b1010")[0], Kind::Int);
        assert_eq!(kinds("0o77")[0], Kind::Int);
        assert_eq!(kinds("1_000u64")[0], Kind::Int);
        assert_eq!(kinds("1.0")[0], Kind::Float);
        assert_eq!(kinds("1.5e-3")[0], Kind::Float);
        assert_eq!(kinds("1e9")[0], Kind::Float);
        assert_eq!(kinds("9_223_372_036_854_775_807u64")[0], Kind::Int);
    }

    #[test]
    fn a_dot_after_an_integer_is_a_range_or_a_field_not_a_float() {
        // `1..2` is a range: the first token is the integer `1`, then `..`.
        let lexed = lex("1..2", FileId(0), 0).unwrap();
        assert_eq!(lexed.tokens[0].text("1..2"), "1");
        assert_eq!(lexed.tokens[1].text("1..2"), "..");
        // `x.0` is a field; the `0` is an integer.
        let src = "x.0";
        let lexed = lex(src, FileId(0), 0).unwrap();
        assert_eq!(lexed.tokens[1].text(src), ".");
        assert_eq!(lexed.tokens[2].text(src), "0");
    }

    #[test]
    fn comments_are_whitespace_and_nest() {
        let lexed = lex("a /* /* nested */ */ b // tail\nc", FileId(0), 0).unwrap();
        let names: Vec<&str> = lexed.tokens.iter().filter(|t| t.kind == Kind::Ident).map(|t| t.text("a /* /* nested */ */ b // tail\nc")).collect();
        assert_eq!(names, vec!["a", "b", "c"]);
    }

    #[test]
    fn punctuators_are_longest_match() {
        assert_eq!(texts(">>="), vec![">>="]);
        assert_eq!(texts("<<="), vec!["<<="]);
        assert_eq!(texts("..="), vec!["..="]);
        assert_eq!(texts("::"), vec!["::"]);
        assert_eq!(texts("->"), vec!["->"]);
        assert_eq!(texts("&&"), vec!["&&"]);
        // A `>` then `=` with a space is two tokens.
        let lexed = lex("> =", FileId(0), 0).unwrap();
        assert_eq!(lexed.tokens[0].text("> ="), ">");
        assert_eq!(lexed.tokens[1].text("> ="), "=");
    }

    #[test]
    fn spans_are_absolute_bytes() {
        // The slice starts at file offset 100, so the first token is at 100.
        let lexed = lex("let x", FileId(3), 100).unwrap();
        assert_eq!(lexed.tokens[0].lo, 100);
        assert_eq!(lexed.tokens[0].hi, 103);
        assert_eq!(lexed.tokens[1].lo, 104);
        let span = lexed.tokens[0].span(FileId(3));
        assert_eq!(span.lo, 100);
        assert_eq!(span.width, 3);
    }

    #[test]
    fn an_unclosed_string_is_an_error_at_its_quote() {
        let err = match lex("let s = \"oops", FileId(0), 0) {
            Ok(_) => panic!("should not lex"),
            Err(e) => e,
        };
        assert_eq!(err.lo, 8);
    }

    #[test]
    fn negative_number_is_a_minus_token_then_a_number() {
        // The lexer never folds a sign into a number: `-1` is `-` then `1`.
        let lexed = lex("-1", FileId(0), 0).unwrap();
        assert_eq!(lexed.tokens[0].text("-1"), "-");
        assert_eq!(lexed.tokens[1].kind, Kind::Int);
    }
}
