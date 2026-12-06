//! The fixture proc-macro crate the host tests and the hosting measurement build
//! with the real rustc (`rustc --crate-type proc-macro`).
//!
//! It is a fixture and says so: `Greeting` is the *working* derive the compiler
//! expands end to end (it reads the struct's name off the input tokens, which is
//! the proof that the item crossed the bridge), and the other exports are the
//! named failure modes requirement 4 lists — a panic, an unimplemented API, output
//! that does not parse, and output the compiler cannot compile. None of them is a
//! mock: each is a real `#[proc_macro_derive]` dylib built by rustc.

use proc_macro::{Ident, Span, TokenStream, TokenTree};

/// `#[derive(Greeting)] struct Greeter;` expands to a `main` that prints the
/// struct's name. The name is parsed from the input token stream, so a printed
/// name is evidence the tokens crossed the bridge in the right direction.
#[proc_macro_derive(Greeting)]
pub fn greeting(input: TokenStream) -> TokenStream {
    let name = input
        .into_iter()
        .find_map(|tree| match tree {
            TokenTree::Ident(ident) if ident.to_string() != "struct" => Some(ident.to_string()),
            _ => None,
        })
        .unwrap_or_else(|| "?".to_owned());
    format!("fn main() {{ println!(\"hello from {name}\"); }}").parse().expect("the derive's own output parses")
}

/// Counts the input's token trees. Exercises `ts_into_trees`, the bridge method a
/// `syn`-based derive uses to read its input.
#[proc_macro_derive(TokenCount)]
pub fn token_count(input: TokenStream) -> TokenStream {
    let count = input.into_iter().count();
    format!("fn main() {{ println!(\"{count} tokens\"); }}").parse().expect("the derive's own output parses")
}

/// Panics on every input: the coded refusal a panicking macro must produce.
#[proc_macro_derive(Panicky)]
pub fn panicky(_input: TokenStream) -> TokenStream {
    panic!("the Panicky derive refuses every struct");
}

/// Asks the host for an identifier it cannot represent: a non-ASCII one, which
/// the bridge answers through `symbol_normalize_and_validate_ident`, a method this
/// host refuses by name.
#[proc_macro_derive(Unicode)]
pub fn unicode(_input: TokenStream) -> TokenStream {
    let _ = Ident::new("café", Span::call_site());
    TokenStream::new()
}

/// Returns tokens that lex but are not items: the compiler's parse must refuse
/// them, naming this derive and its crate.
#[proc_macro_derive(Garbage)]
pub fn garbage(_input: TokenStream) -> TokenStream {
    "struct".parse().expect("one keyword is one token")
}

/// Returns a struct with a field, which this compiler cannot compile yet: the
/// refusal must name the derive that produced it.
#[proc_macro_derive(Fields)]
pub fn fields(_input: TokenStream) -> TokenStream {
    "struct Inner { x: u8 }".parse().expect("a struct is tokens")
}

/// An attribute macro, to prove a wrong kind is refused by kind.
#[proc_macro_attribute]
pub fn around(_attr: TokenStream, item: TokenStream) -> TokenStream {
    item
}

/// A function-like macro, for the same reason.
#[proc_macro]
pub fn bang(_input: TokenStream) -> TokenStream {
    TokenStream::new()
}
