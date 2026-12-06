//! The fixture proc-macro crate the host tests and the hosting measurement build
//! with the real rustc (`rustc --crate-type proc-macro`).
//!
//! It is a fixture and says so: `Greeting` is the *working* derive the compiler
//! expands end to end (it reads the struct's name off the input tokens, which is
//! the proof that the item crossed the bridge), and the other exports are the
//! named failure modes requirement 4 lists — a panic, an unimplemented API, output
//! that does not parse, and output the compiler cannot compile. None of them is a
//! mock: each is a real `#[proc_macro_derive]` dylib built by rustc. `Chain`,
//! `Loop`, `Chatty` and `Noisy` are the expansion-phase ones: a derive that emits
//! a derive (a fixpoint, and one with none), and a macro that writes to stdout or
//! to a lot of stderr while it runs.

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

/// Returns a struct that carries a derive itself, so the compiler has to expand
/// the nested one to a fixpoint: `Chain` on a struct yields `Inner` deriving
/// `Greeting`, whose `main` prints the nested name.
#[proc_macro_derive(Chain)]
pub fn chain(_input: TokenStream) -> TokenStream {
    "#[derive(Greeting)] struct Inner;".parse().expect("an item with a derive is tokens")
}

/// Returns a struct carrying *itself*: expansion has no fixpoint, and the
/// compiler must refuse at its bound rather than expand without one.
#[proc_macro_derive(Loop)]
pub fn looping(_input: TokenStream) -> TokenStream {
    "#[derive(Loop)] struct Inner;".parse().expect("an item with a derive is tokens")
}

/// Prints to stdout while expanding. The host answers on the same pipe, so a
/// client that reads a line as its answer is reading the macro's own output.
#[proc_macro_derive(Chatty)]
pub fn chatty(_input: TokenStream) -> TokenStream {
    println!("chatty says hi");
    println!("chatty says hi again");
    "fn main() { println!(\"hello from Chatty\"); }".parse().expect("the derive's own output parses")
}

/// Writes far more to stderr than a pipe buffer holds: a client that pipes
/// stderr and never drains it hangs the macro here.
#[proc_macro_derive(Noisy)]
pub fn noisy(_input: TokenStream) -> TokenStream {
    for i in 0..20_000 {
        eprintln!("noisy line {i} of a derive that will not stop talking");
    }
    "fn main() { println!(\"hello from Noisy\"); }".parse().expect("the derive's own output parses")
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
