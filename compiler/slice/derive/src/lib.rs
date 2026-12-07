//! The fixture proc-macro crate the host tests and the hosting measurement build
//! with the real rustc (`rustc --crate-type proc-macro`).
//!
//! It is a fixture and says so: `Greeting` is the *working* derive the compiler
//! expands end to end (it reads the struct's name off the input tokens, which is
//! the proof that the item crossed the bridge), and the other exports are the
//! named failure modes requirement 4 lists — a panic, an unimplemented API, output
//! that does not parse, and output the compiler cannot compile. None of them is a
//! mock: each is a real `#[proc_macro_derive]` dylib built by rustc. `Chain`,
//! `Loop`, `Fan`, `Chatty`, `Partial`, `Blob` and `Noisy` are the expansion-phase
//! ones: a derive that emits a derive (a fixpoint, and one with none), and macros
//! that write to stdout — with and without a newline, and one newline-free blob
//! past the client's byte bound — or a lot of stderr while they run.
//!
//! `Literals` and `Quoted` cover the literal path of the bridge: the first reads
//! every literal in its *input* and prints their text, the second parses a literal
//! of every kind from source text through `proc_macro::Literal::from_str`. The
//! compiler has no item shape that carries a literal *and* compiles — a unit struct
//! with an attribute is refused, by design — so the input path is exercised over
//! the host's own pipe, and the compiled one goes through `from_str`.
//!
//! `Yeller` emits an error diagnostic, which needs `proc_macro::Diagnostic` and
//! therefore the `proc_macro_diagnostic` feature: the four places that build this
//! fixture pass `RUSTC_BOOTSTRAP=<this crate's name>`, a hatch scoped to the
//! fixture's own rustc invocation.

#![feature(proc_macro_diagnostic)]

use proc_macro::{Ident, Literal, Span, TokenStream, TokenTree};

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

/// Returns a struct with a field: an item the data layer compiles, so the derive's
/// output is lowered like one written in the file.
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

/// Prints more lines than the client will skip before answering: the host is alive
/// when the client gives up, so the refusal has to say that rather than report a
/// death.
#[proc_macro_derive(Flood)]
pub fn flood(_input: TokenStream) -> TokenStream {
    for i in 0..5000 {
        println!("flood line {i}");
    }
    "fn main() { println!(\"hello from Flood\"); }".parse().expect("the derive's own output parses")
}

/// Prints a newline-free blob larger than the client's byte cap. The line bound
/// never fires on it — no line ever ends — so it exercises the byte bound, where
/// `Flood` only exercises the line count.
#[proc_macro_derive(Blob)]
pub fn blob(_input: TokenStream) -> TokenStream {
    use std::io::Write;
    let chunk = "x".repeat(64 * 1024);
    let mut stdout = std::io::stdout();
    // Four times the client's cap: the bound is reached, not approached.
    for _ in 0..(4 * 8 * 1024 * 1024 / chunk.len()) {
        stdout.write_all(chunk.as_bytes()).expect("stdout accepts the blob");
    }
    stdout.flush().expect("stdout flushes");
    "fn main() { println!(\"hello from Blob\"); }".parse().expect("the derive's own output parses")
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

/// Reads every literal in its input and prints their text: the host has to splice
/// a `proc_macro::Literal` of each kind into the bridge for the macro to see them.
#[proc_macro_derive(Literals)]
pub fn literals(input: TokenStream) -> TokenStream {
    fn collect(stream: TokenStream, into: &mut Vec<String>) {
        for tree in stream {
            match tree {
                TokenTree::Literal(literal) => into.push(literal.to_string()),
                TokenTree::Group(group) => collect(group.stream(), into),
                _ => {}
            }
        }
    }
    let mut found = Vec::new();
    collect(input, &mut found);
    let text = found.join(" | ");
    format!("fn main() {{ println!({text:?}); }}").parse().expect("the derive's own output parses")
}

/// Parses a literal of every quoted kind from its source text through
/// `proc_macro::Literal::from_str`, and prints what each one prints: the host's
/// `literal_from_str` is the same splice table, and a wrong index there makes every
/// one of these a `LexError`.
#[proc_macro_derive(Quoted)]
pub fn quoted(_input: TokenStream) -> TokenStream {
    let sources = [
        "\"hi\"",
        "b\"hi\"",
        "c\"hi\"",
        "b'h'",
        "'h'",
        "r\"hi\"",
        "r#\"hi\"#",
        "br\"hi\"",
        "br#\"hi\"#",
        "cr\"hi\"",
        "cr#\"hi\"#",
    ];
    let printed = sources
        .iter()
        .map(|source| {
            let literal: Literal = source.parse().unwrap_or_else(|error| {
                panic!("`{source}` did not parse as a literal: {error:?}")
            });
            literal.to_string()
        })
        .collect::<Vec<_>>()
        .join(" | ");
    format!("fn main() {{ println!({printed:?}); }}").parse().expect("the derive's own output parses")
}

/// Emits an error-level diagnostic and returns nothing: the host must collect it
/// and fail the expansion with a coded refusal naming the macro and its crate.
#[proc_macro_derive(Yeller)]
pub fn yeller(_input: TokenStream) -> TokenStream {
    Span::call_site().error("the Yeller derive refuses this struct").emit();
    TokenStream::new()
}

/// Flushes a line with no newline to stdout before answering. The host's answers
/// share that pipe; a client that reads the glued line as its answer waits for one
/// that will never come.
#[proc_macro_derive(Partial)]
pub fn partial(_input: TokenStream) -> TokenStream {
    use std::io::Write;
    print!("partial says hi");
    std::io::stdout().flush().expect("stdout flushes");
    "fn main() { println!(\"hello from Partial\"); }".parse().expect("the derive's own output parses")
}

/// Expands to nothing at all, so a file of independent derives can be expanded
/// without any of them producing a second item.
#[proc_macro_derive(Nothing)]
pub fn nothing(_input: TokenStream) -> TokenStream {
    TokenStream::new()
}

/// Emits three structs that each carry this derive: expansion multiplies per level,
/// so the whole-crate expansion limit is reached long before any depth bound.
#[proc_macro_derive(Fan)]
pub fn fan(_input: TokenStream) -> TokenStream {
    "#[derive(Fan)] struct FanA; #[derive(Fan)] struct FanB; #[derive(Fan)] struct FanC;"
        .parse()
        .expect("three deriving items are tokens")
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
