extern crate proc_macro;

use core::str::FromStr;
use proc_macro::TokenStream;
use proc_macro::TokenTree;

#[proc_macro_derive(Declared)]
pub fn declared(input: TokenStream) -> TokenStream {
    let mut name = String::from("?");
    for tree in input {
        match tree {
            TokenTree::Ident(ident) => {
                let text = ident.to_string();
                if text != "struct" {
                    name = text;
                }
            }
            _ => {}
        }
    }
    let body = format!("fn main() {{ println!(\"hello from {}\"); }}", name);
    TokenStream::from_str(&body).unwrap_or(TokenStream::new())
}
