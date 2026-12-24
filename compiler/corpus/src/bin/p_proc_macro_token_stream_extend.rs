// `proc_macro::TokenStream` is `Extend<TokenTree>` and `Extend<TokenStream>`, as
// rustc declares it — the surface `proc-macro2`'s carried wrapper bodies call with
// an iterator adaptor chain.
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
    println!("{}", TokenStream::new().is_empty());
}
