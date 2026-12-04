//! The lexer has one job: never let a literal or a comment reach the counter as
//! if it were code, and never split a lifetime from a char.

use flat_store::lexer::{Kind, Lexer};

fn tokens(text: &str) -> Vec<(Kind, String)> {
    let mut lexer = Lexer::new(text);
    let mut out = Vec::new();
    loop {
        let token = lexer.advance();
        if token.kind == Kind::Eof {
            break;
        }
        let lo = token.lo as usize;
        let hi = token.hi() as usize;
        out.push((token.kind, text[lo..hi].to_string()));
    }
    out
}

fn kinds(text: &str) -> Vec<Kind> {
    tokens(text).into_iter().map(|(kind, _)| kind).collect()
}

fn texts(text: &str) -> Vec<String> {
    tokens(text).into_iter().map(|(_, text)| text).collect()
}

#[test]
fn line_comments_do_not_reach_the_counter() {
    assert_eq!(kinds("// fn hidden() {}\nx"), vec![Kind::Ident]);
    assert_eq!(kinds("/// doc\n//! inner\n}"), vec![Kind::Close('}')]);
}

#[test]
fn block_comments_nest() {
    // A /* b /* c */ d */ e: the second `*/` does not end the outer comment.
    assert_eq!(kinds("/* a /* b */ c */ x"), vec![Kind::Ident]);
    assert_eq!(texts("/* a /* b */ c */ x"), vec!["x"]);
    // An unterminated comment eats the rest of the file, as rustc's does.
    assert!(kinds("/* unterminated fn f() {").is_empty());
}

#[test]
fn strings_keep_their_contents_out_of_the_stream() {
    let text = r#"let a = "fn not_a_fn() {"; let b = 1;"#;
    let tokens = texts(text);
    assert_eq!(
        tokens.iter().filter(|t| *t == "fn").count(),
        0,
        "a string literal must not look like a keyword"
    );
    assert_eq!(
        tokens
            .iter()
            .filter(|t| *t == "\"fn not_a_fn() {\"")
            .count(),
        1
    );
    assert_eq!(tokens.iter().filter(|t| *t == "1").count(), 1);
}

#[test]
fn escaped_quotes_and_backslashes_stay_inside_the_literal() {
    let text = r#""a\"b\\" x"#;
    assert_eq!(texts(text), vec![r#""a\"b\\""#, "x"]);
}

#[test]
fn raw_strings_take_any_hash_count() {
    assert_eq!(texts(r##"r"a\""##), vec![r##"r"a\""##]);
    assert_eq!(
        texts(r###"r#"a "q" b"# y"###),
        vec![r##"r#"a "q" b"#"##, "y"]
    );
    // The hashes must match: an inner `"#` does not end a `##` string.
    assert_eq!(
        texts(r###"r##"a "# b"## y"###),
        vec![r###"r##"a "# b"##"###, "y"]
    );
}

#[test]
fn byte_c_char_and_prefixed_raw_strings_are_one_token() {
    assert_eq!(kinds(r#"b"bytes""#), vec![Kind::Str]);
    assert_eq!(kinds(r##"br#"raw bytes"#"##), vec![Kind::Str]);
    assert_eq!(kinds(r#"c"cstr""#), vec![Kind::Str]);
    assert_eq!(kinds(r##"cr#"raw cstr"#"##), vec![Kind::Str]);
}

#[test]
fn char_literals_and_lifetimes_are_not_confused() {
    let tokens = tokens(r#"<'a, 'static>(x: &'a u8) { let c = 'x'; let q = '\''; }"#);
    let lifetimes: Vec<&str> = tokens
        .iter()
        .filter(|(kind, _)| *kind == Kind::Lifetime)
        .map(|(_, text)| text.as_str())
        .collect();
    assert_eq!(lifetimes, vec!["'a", "'static", "'a"]);
    let chars: Vec<&str> = tokens
        .iter()
        .filter(|(kind, _)| *kind == Kind::Char)
        .map(|(_, text)| text.as_str())
        .collect();
    assert_eq!(chars, vec!["'x'", r"'\''"]);
}

#[test]
fn byte_and_escaped_char_literals_are_chars() {
    let tokens = tokens(r#"b'a' b'\n' '\u{1f600}' 'é'"#);
    assert_eq!(
        tokens
            .iter()
            .filter(|(kind, _)| *kind == Kind::Char)
            .count(),
        4
    );
}

#[test]
fn numbers_do_not_eat_a_range() {
    assert_eq!(texts("1..2"), vec!["1", "..", "2"]);
    assert_eq!(texts("1..=2"), vec!["1", "..=", "2"]);
    assert_eq!(texts("1.5f64"), vec!["1.5f64"]);
    assert_eq!(texts("1e-3"), vec!["1e-3"]);
    assert_eq!(texts("0xff_u8"), vec!["0xff_u8"]);
}

#[test]
fn raw_identifiers_are_one_token() {
    assert_eq!(texts("r#type # type"), vec!["r#type", "#", "type"]);
}

#[test]
fn a_shebang_is_skipped_but_an_inner_attribute_is_not() {
    assert_eq!(texts("#!/usr/bin/env rust\nfn f"), vec!["fn", "f"]);
    assert_eq!(
        texts("#![allow(dead_code)]\nfn f"),
        vec![
            "#",
            "!",
            "[",
            "allow",
            "(",
            "dead_code",
            ")",
            "]",
            "fn",
            "f"
        ]
    );
}

#[test]
fn unicode_identifiers_are_identifiers() {
    assert_eq!(
        kinds("let café = 1;"),
        vec![
            Kind::Ident,
            Kind::Ident,
            Kind::Punct,
            Kind::Number,
            Kind::Punct
        ]
    );
}

#[test]
fn maximal_munch_is_one_token() {
    assert_eq!(
        texts("a -> b => c <<= d"),
        vec!["a", "->", "b", "=>", "c", "<<=", "d"]
    );
}

#[test]
fn a_number_stops_before_an_operator_or_a_field() {
    assert_eq!(texts("1.0+x"), vec!["1.0", "+", "x"]);
    assert_eq!(
        texts("1u64.count_ones()"),
        vec!["1u64", ".", "count_ones", "(", ")"]
    );
    assert_eq!(texts("1e-3 1.5e-3 1E5"), vec!["1e-3", "1.5e-3", "1E5"]);
}

#[test]
fn ascii_char_literals_never_leak_their_contents() {
    assert_eq!(
        texts(r"'}' '{' '1' ' ' '_' '/'"),
        vec![r"'}'", r"'{'", r"'1'", r"' '", r"'_'", r"'/'"]
    );
    // A lifetime is still a lifetime when its name is one character.
    assert_eq!(
        kinds("&'a T"),
        vec![Kind::Punct, Kind::Lifetime, Kind::Ident]
    );
}

#[test]
fn a_signed_exponent_keeps_its_type_suffix() {
    assert_eq!(texts("1e-3f64"), vec!["1e-3f64"]);
    assert_eq!(texts("1.5e+3_f32"), vec!["1.5e+3_f32"]);
    // An operator after the exponent is still not part of the number.
    assert_eq!(texts("1e-3+x"), vec!["1e-3", "+", "x"]);
}
