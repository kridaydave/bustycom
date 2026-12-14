// kind = "pass"
// stdout = ""
// exit = 101
// ---
// `impl FromStr for proc_macro::{TokenStream, Literal}`, named through the trait
// so the impl is what is tested and not a method this build happened to add.
// rustc has these impls on stable and panics when one is called outside a
// procedural macro — the bridge is the only thing that can tokenize — and this
// build gives the same panic and the same exit status rather than a fabricated
// value. `proc-macro2`'s `FromStr2: FromStr<Err = LexError>` is the bound that
// needs the impl to exist at all.
extern crate proc_macro;

use std::str::FromStr;

fn main() {
    println!("{}", proc_macro::TokenStream::from_str("fn f() {}").is_ok());
}
