// kind = "pass"
// stdout = "ok\n"
// exit = 0
//
// The names and signatures a crate that speaks `proc_macro` pins: every member here
// is one `proc-macro2`'s wrapper names, and each is written in a position rustc
// accepts on the stable channel — a `Span::join` (nightly) or a `from_str_checked`
// (hidden) would not compile there, so neither is claimed here. The body is never
// called; what the case holds is that the surface exists, at these types.
// ---
extern crate proc_macro;

use proc_macro::{Delimiter, Group, Ident, LexError, Literal, Punct, Spacing, Span, TokenStream, TokenTree};

#[allow(dead_code)]
fn surface(err: LexError) -> (char, Spacing, Delimiter, LexError, Option<Span>) {
    let span: Span = Span::call_site();
    let mixed: Span = Span::mixed_site();
    let _resolved: Span = span.resolved_at(mixed);
    let _located: Span = mixed.located_at(span);
    let _span = span;
    let _again = span;

    let ident = Ident::new("name", span);
    let _raw = Ident::new_raw("name", span);
    let _ident_span: Span = ident.span();
    let _tree_span: Span = TokenTree::Ident(ident).span();

    let mut punct = Punct::new('+', Spacing::Joint);
    let ch: char = punct.as_char();
    let spacing: Spacing = punct.spacing();
    punct.set_span(span);

    let mut literal = Literal::string("text");
    literal.set_span(span);
    let _ = Literal::character('c');
    let _ = Literal::byte_character(b'b');
    let _ = Literal::byte_string(b"bytes");
    let _ = Literal::u8_suffixed(1u8);
    let _ = Literal::i128_unsuffixed(-1i128);
    let _ = Literal::usize_suffixed(1usize);
    let _ = Literal::f32_suffixed(1.0f32);
    let _ = Literal::f64_unsuffixed(1.5f64);

    let mut group = Group::new(Delimiter::Brace, TokenStream::new());
    group.set_span(span);
    let delim: Delimiter = group.delimiter();
    let _inner: TokenStream = group.stream();
    let _open: Span = group.span_open();
    let _close: Span = group.span_close();
    let _group_span: Span = group.span();

    let stream: TokenStream = TokenStream::new();
    let mut count = 0u32;
    for tree in stream {
        let span_of_tree = tree.span();
        let _ = span_of_tree;
        count = count + 1;
    }
    let _ = count;
    let _empty: TokenStream = TokenStream::default();
    (ch, spacing, delim, err, None)
}

fn main() {
    println!("ok");
}
