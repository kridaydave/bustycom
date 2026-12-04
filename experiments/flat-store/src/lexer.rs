//! A lexer good enough to count Rust structure, and nothing more.
//!
//! It is not a parser and does not try to be one. Its whole job is to hand the
//! counter a stream in which these cannot be mistaken for code:
//!
//! - line comments (`//`, `///`, `//!`) and block comments nested to any depth,
//! - string literals with escapes, raw strings with any number of `#`, byte
//!   strings, C strings and their raw forms,
//! - character literals, including escapes and non-ASCII ones, without eating
//!   the lifetime that starts the same way (`'a` against `'a'`),
//! - numeric literals with suffixes, exponents and base prefixes, without
//!   swallowing the `..` of a range.
//!
//! Every token carries its byte offset and width inside one file, which is what
//! the store's [`Span`](crate::Span) wants: a node keeps its width, never an
//! absolute position.

/// What one token is, at the only granularity the counter needs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// An identifier or keyword; the counter decides which by its text.
    Ident,
    /// `'a`, `'static`, `'_`.
    Lifetime,
    Number,
    Str,
    Char,
    /// Punctuation, maximal munch (`->`, `=>`, `::`, `..=`, `<<=` ...).
    Punct,
    Open(char),
    Close(char),
    Eof,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Token {
    pub kind: Kind,
    pub lo: u32,
    pub width: u32,
}

impl Token {
    pub fn hi(self) -> u32 {
        self.lo + self.width
    }
}

/// Scans one file's bytes into tokens. Trivia is skipped, position is kept.
pub struct Lexer<'a> {
    text: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

/// The two- and three-byte operators Rust will not let us split, longest first.
const PUNCTS: [&str; 30] = [
    "...", "<<=", ">>=", "..=", "->", "=>", "::", "==", "!=", "<=", ">=", "&&", "||", "<<", ">>",
    "+=", "-=", "*=", "/=", "%=", "^=", "&=", "|=", "..", "..", "+", "-", "*", "/", "%",
];

impl<'a> Lexer<'a> {
    pub fn new(text: &'a str) -> Self {
        let bytes = text.as_bytes();
        let mut pos = 0;
        // A shebang is legal on line one and is not Rust: `#!` not followed by
        // `[` starts an attribute, so only the non-attribute form is skipped.
        if bytes.starts_with(b"#!") && bytes.get(2) != Some(&b'[') {
            while pos < bytes.len() && bytes[pos] != b'\n' {
                pos += 1;
            }
        }
        Self { text, bytes, pos }
    }

    pub fn text(&self) -> &'a str {
        self.text
    }

    /// The next token without consuming it. Re-lexes from the saved position, so
    /// it costs one token scan and no state.
    pub fn peek(&mut self) -> Token {
        let saved = self.pos;
        let token = self.advance();
        self.pos = saved;
        token
    }

    fn peek_byte(&self, ahead: usize) -> Option<u8> {
        self.bytes.get(self.pos + ahead).copied()
    }

    fn skip_trivia(&mut self) {
        loop {
            match self.peek_byte(0) {
                Some(byte) if byte.is_ascii_whitespace() => self.pos += 1,
                // `//` runs to the newline; `///` and `//!` are the same shape.
                Some(b'/') if self.peek_byte(1) == Some(b'/') => {
                    while self.peek_byte(0).is_some_and(|byte| byte != b'\n') {
                        self.pos += 1;
                    }
                }
                // `/* ... */` nests in Rust, unlike C.
                Some(b'/') if self.peek_byte(1) == Some(b'*') => {
                    self.pos += 2;
                    let mut depth = 1usize;
                    while depth > 0 && self.pos < self.bytes.len() {
                        if self.peek_byte(0) == Some(b'/') && self.peek_byte(1) == Some(b'*') {
                            depth += 1;
                            self.pos += 2;
                        } else if self.peek_byte(0) == Some(b'*') && self.peek_byte(1) == Some(b'/')
                        {
                            depth -= 1;
                            self.pos += 2;
                        } else {
                            self.pos += 1;
                        }
                    }
                }
                _ => return,
            }
        }
    }

    pub fn advance(&mut self) -> Token {
        self.skip_trivia();
        let lo = self.pos;
        let Some(byte) = self.peek_byte(0) else {
            return Token {
                kind: Kind::Eof,
                lo: lo as u32,
                width: 0,
            };
        };
        if let Some(kind) = self.try_prefixed_literal() {
            return self.token(kind, lo);
        }
        match byte {
            b'"' => {
                self.pos += 1;
                self.skip_escaped(b'"');
                self.token(Kind::Str, lo)
            }
            b'\'' => self.char_or_lifetime(lo),
            b'0'..=b'9' => {
                self.skip_number();
                self.token(Kind::Number, lo)
            }
            b'(' | b'[' | b'{' => {
                self.pos += 1;
                self.token(Kind::Open(byte as char), lo)
            }
            b')' | b']' | b'}' => {
                self.pos += 1;
                self.token(Kind::Close(byte as char), lo)
            }
            byte if is_ident_start(byte) => {
                self.skip_ident();
                self.token(Kind::Ident, lo)
            }
            _ => self.punct(lo),
        }
    }

    fn token(&self, kind: Kind, lo: usize) -> Token {
        Token {
            kind,
            lo: lo as u32,
            width: (self.pos - lo) as u32,
        }
    }

    /// `r"..."`, `r#"..."#`, `b"..."`, `br#"..."#`, `c"..."`, `cr#"..."#`.
    fn try_prefixed_literal(&mut self) -> Option<Kind> {
        let mut index = self.pos;
        let mut raw = false;
        if self.bytes.get(index) == Some(&b'b') || self.bytes.get(index) == Some(&b'c') {
            index += 1;
        }
        if self.bytes.get(index) == Some(&b'r') {
            raw = true;
            index += 1;
        }
        let hashes = {
            let start = index;
            while self.bytes.get(index) == Some(&b'#') {
                index += 1;
            }
            index - start
        };
        if self.bytes.get(index) != Some(&b'"') {
            return None;
        }
        self.pos = index + 1;
        if raw {
            loop {
                match self.peek_byte(0) {
                    None => break,
                    Some(b'"') => {
                        let mut follow = 1;
                        let mut seen = 0;
                        while self.bytes.get(self.pos + follow) == Some(&b'#') {
                            seen += 1;
                            follow += 1;
                        }
                        if seen >= hashes {
                            self.pos += 1 + hashes;
                            break;
                        }
                        self.pos += 1;
                    }
                    Some(_) => self.pos += 1,
                }
            }
        } else {
            self.skip_escaped(b'"');
        }
        Some(Kind::Str)
    }

    /// Consume up to and including `close`, honouring backslash escapes.
    fn skip_escaped(&mut self, close: u8) {
        while let Some(byte) = self.peek_byte(0) {
            if byte == b'\\' {
                self.pos += 2;
            } else if byte == close {
                self.pos += 1;
                return;
            } else {
                self.pos += 1;
            }
        }
    }

    fn char_or_lifetime(&mut self, lo: usize) -> Token {
        // `'a` is a lifetime, `'a'` a char; `'}'`, `'1'`, `' '` and `'_'` are
        // chars too, and a char's contents must never reach the counter.
        match self.peek_byte(1) {
            Some(b'\\') => {
                // `'\''`: past the backslash and the escaped byte, then to the
                // closing quote, which may itself be the escaped quote.
                self.pos += 3;
                self.skip_escaped(b'\'');
                self.token(Kind::Char, lo)
            }
            // `''` is malformed; consume it as one token rather than looping.
            Some(b'\'') => {
                self.pos += 2;
                self.token(Kind::Char, lo)
            }
            Some(byte) => {
                let width = if byte >= 0x80 { utf8_len(byte) } else { 1 };
                if self.peek_byte(1 + width) == Some(b'\'') {
                    self.pos += 2 + width;
                    return self.token(Kind::Char, lo);
                }
                self.pos += 1;
                if is_ident_start(byte) {
                    self.skip_ident();
                } else {
                    self.pos += width;
                }
                self.token(Kind::Lifetime, lo)
            }
            None => {
                self.pos += 1;
                self.token(Kind::Lifetime, lo)
            }
        }
    }

    fn skip_number(&mut self) {
        // `1`, `0xff_u8`, `1e5`, `1.5f64`, `1.5e-3`; never `1..2`, `1.0+x` or
        // `1u64.count_ones()`, whose `+`/`.` belongs to the next token.
        while let Some(byte) = self.peek_byte(0) {
            if byte.is_ascii_alphanumeric() || byte == b'_' {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.peek_byte(0) == Some(b'.') && self.peek_byte(1).is_some_and(|b| b.is_ascii_digit())
        {
            self.pos += 1;
            while let Some(byte) = self.peek_byte(0) {
                if byte.is_ascii_alphanumeric() || byte == b'_' {
                    self.pos += 1;
                } else {
                    break;
                }
            }
        }
        // A sign is part of the number only straight after an exponent marker.
        let after_exponent = matches!(
            self.text().as_bytes().get(self.pos.saturating_sub(1)),
            Some(b'e' | b'E')
        );
        if after_exponent
            && matches!(self.peek_byte(0), Some(b'+' | b'-'))
            && self.peek_byte(1).is_some_and(|b| b.is_ascii_digit())
        {
            self.pos += 1;
            while let Some(byte) = self.peek_byte(0) {
                if byte.is_ascii_digit() || byte == b'_' {
                    self.pos += 1;
                } else {
                    break;
                }
            }
        }
        // `1e-3f64` and `1.5e+3_f32` carry their type suffix after the exponent
        // digits, and it belongs to the literal, not to the next token. An
        // operator is never alphanumeric, so `1e-3+x` still stops at the `+`.
        while let Some(byte) = self.peek_byte(0) {
            if byte.is_ascii_alphanumeric() || byte == b'_' {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn skip_ident(&mut self) {
        // A raw identifier is one token: `r#type`, `r#match`.
        if self.peek_byte(0) == Some(b'r')
            && self.peek_byte(1) == Some(b'#')
            && self.peek_byte(2).is_some_and(is_ident_start)
        {
            self.pos += 2;
        }
        while let Some(byte) = self.peek_byte(0) {
            if is_ident_continue(byte) {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn punct(&mut self, lo: usize) -> Token {
        // Raw identifiers (`r#type`) reach here only through `is_ident_start` on
        // `r`, so `#` after an `r` is already consumed by `skip_ident`.
        for candidate in PUNCTS {
            if self.bytes[self.pos..].starts_with(candidate.as_bytes()) {
                self.pos += candidate.len();
                return self.token(Kind::Punct, lo);
            }
        }
        self.pos += 1;
        self.token(Kind::Punct, lo)
    }
}

/// The byte width of the UTF-8 character that starts with `byte`.
fn utf8_len(byte: u8) -> usize {
    match byte {
        0x00..=0x7f => 1,
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        _ => 4,
    }
}

fn is_ident_start(byte: u8) -> bool {
    byte == b'_' || byte.is_ascii_alphabetic() || byte >= 0x80
}

fn is_ident_continue(byte: u8) -> bool {
    byte == b'_' || byte.is_ascii_alphanumeric() || byte >= 0x80
}
