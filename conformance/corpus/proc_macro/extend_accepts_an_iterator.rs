// kind = "pass"
// stdout = "ok\n"
// exit = 0
//
// `proc_macro::TokenStream` implements `Extend<TokenTree>` and
// `Extend<TokenStream>`, as rustc declares them, so `stream.extend(..)` takes an
// iterator adaptor chain and not only a `Vec`. `proc-macro2`'s wrapper extends its
// compiler stream with `streams.into_iter().map(..)` in a carried generic body;
// an inherent `extend(Vec<TokenTree>)` refused that body with `expected
// Vec<TokenTree>, found Map<..>`. The body is never called — outside a procedural
// macro every producer panics on both compilers — so the program only prints.
// ---
extern crate proc_macro;

use proc_macro::{TokenStream, TokenTree};

fn trees(stream: &mut TokenStream, items: Vec<TokenTree>) {
    stream.extend(items.into_iter().map(|tree| tree));
}

fn streams(stream: &mut TokenStream, items: Vec<TokenStream>) {
    stream.extend(items.into_iter().map(|stream| stream));
}

fn main() {
    let _ = trees;
    let _ = streams;
    println!("ok");
}
