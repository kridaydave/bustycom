extern crate proc_macro;

use proc_macro::TokenStream;

#[proc_macro_derive(Declared, attributes(declared))]
pub fn declared(_input: TokenStream) -> TokenStream {
    TokenStream::new()
}
