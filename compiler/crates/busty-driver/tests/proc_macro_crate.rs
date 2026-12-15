//! A `--crate-type proc-macro` crate this compiler builds.
//!
//! Three facts are tested, and each of them was a wall before this landing:
//! `#[proc_macro_derive]` is a classified attribute; the crate links as a *shared
//! object*, which holds strings, `format!` and the panic machinery only when a
//! global the object does not define is read through the global offset table; and
//! the artifact carries the declaration table `busty-macro-host` reads.
//!
//! The source below is a derive of the shape a real crate writes: it walks the
//! token trees it was handed, reads an identifier's text, and answers with a
//! stream it parsed from text.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-proc-macro-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn compile(dir: &Path, name: &str, source: &str, args: &[&str]) -> (bool, String) {
    let file = dir.join(format!("{name}.rs"));
    std::fs::write(&file, source).expect("the case is written");
    let output = Command::new(bustc())
        .arg("--edition=2024")
        .arg(format!("--crate-name={name}"))
        .args(args)
        .arg(&file)
        .arg("-o")
        .arg(dir.join(format!("lib{name}.so")))
        .output()
        .expect("bustc runs");
    (output.status.success(), String::from_utf8_lossy(&output.stderr).into_owned())
}

const DERIVE: &str = r#"
extern crate proc_macro;

use proc_macro::TokenStream;
use proc_macro::TokenTree;

#[proc_macro_derive(Greeting)]
pub fn greeting(input: TokenStream) -> TokenStream {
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
    let body = format!("fn main() {{ println!(\"{}\"); }}", name);
    TokenStream::from_str_checked(&body).unwrap_or(TokenStream::new())
}

#[proc_macro_derive(Counter, attributes(count, unit))]
pub fn counter(input: TokenStream) -> TokenStream {
    input
}
"#;

/// A proc-macro crate compiles, links as a shared object, and carries the
/// declarations a loader reads: both derives, with the helper attributes the
/// second one registered.
#[test]
fn a_proc_macro_crate_declares_its_derives() {
    let dir = scratch("declares");
    let (ok, stderr) = compile(&dir, "greeter", DERIVE, &["--crate-type", "proc-macro"]);
    assert!(ok, "a proc-macro crate did not compile:\n{stderr}");
    let artifact = dir.join("libgreeter.so");
    let bytes = std::fs::read(&artifact).expect("the dylib was written");
    let text = String::from_utf8_lossy(&bytes);
    let marker = busty_driver_marker();
    assert!(text.contains(marker), "the artifact carries no declaration table");
    assert!(text.contains("Greeting|derive|"), "the first derive is missing from the table");
    assert!(
        text.contains("Counter|derive|count,unit"),
        "the second derive's helper attributes are missing from the table"
    );
}

/// The marker this compiler writes and the marker the host scans for are one
/// spelling: a table this build cannot be found by is a dylib nothing loads.
#[test]
fn the_table_marker_is_the_loaders() {
    assert_eq!(busty_driver_marker(), busty_macro_host::BUSTC_DECLS_MARKER);
    assert_eq!(busty_driver_end(), busty_macro_host::BUSTC_DECLS_END);
}

fn busty_driver_marker() -> &'static str {
    busty_driver::prelude::PROC_MACRO_DECLS_MARKER
}

fn busty_driver_end() -> &'static str {
    busty_driver::prelude::PROC_MACRO_DECLS_END
}

/// `#[proc_macro_derive]` in a crate that is not a proc-macro build is refused by
/// name: a library that compiled and exported nothing a loader reads would be the
/// one silent failure this check exists to prevent.
#[test]
fn the_attribute_needs_a_proc_macro_crate() {
    let dir = scratch("needs-type");
    let (ok, stderr) = compile(&dir, "notamacro", DERIVE, &["--crate-type", "lib"]);
    assert!(!ok, "a `#[proc_macro_derive]` compiled outside a proc-macro build");
    assert!(
        stderr.contains("--crate-type proc-macro"),
        "the refusal does not name the crate type it needs:\n{stderr}"
    );
}

/// The other two entry-point attributes are refused by kind, with a sentence that
/// says which one: they name macros this compiler cannot invoke at all.
#[test]
fn a_function_like_macro_is_refused_by_kind() {
    let dir = scratch("bang");
    let source = r#"
extern crate proc_macro;

use proc_macro::TokenStream;

#[proc_macro]
pub fn shout(input: TokenStream) -> TokenStream {
    input
}
"#;
    let (ok, stderr) = compile(&dir, "banger", source, &["--crate-type", "proc-macro"]);
    assert!(!ok, "a `#[proc_macro]` was accepted");
    assert!(stderr.contains("a function-like proc macro"), "the refusal does not name the kind:\n{stderr}");
}

/// A derive that answers through the token tree: the stream the crate's own body
/// builds is a `Vec`/`Rc`-backed tree, so the crate must link with the allocator,
/// `format!` and the panic machinery all present in a shared object.
#[test]
fn the_surface_is_real_in_a_proc_macro_build() {
    let dir = scratch("surface");
    let source = r##"
extern crate proc_macro;

use proc_macro::{Delimiter, Ident, Literal, Punct, Spacing, Span, TokenStream, TokenTree};

#[proc_macro_derive(Walk)]
pub fn walk(input: TokenStream) -> TokenStream {
    let mut out = TokenStream::new();
    for tree in input.clone() {
        match tree {
            TokenTree::Ident(ident) => {
                // A `&String` argument is not how this build spells a `&str`
                // (deref coercion is a wall of its own), so the token text is
                // compared and the identifier is built from a literal.
                let span = ident.span();
                let _text = ident.to_string();
                let copy = Ident::new("token", span);
                out = TokenStream::from(TokenTree::Ident(copy));
            }
            TokenTree::Group(group) => {
                let inner = group.stream();
                if let Delimiter::Brace = group.delimiter() {
                    let _empty = inner.is_empty();
                }
            }
            TokenTree::Punct(punct) => {
                let same = punct.spacing() == Spacing::Joint;
                let _ = same;
            }
            TokenTree::Literal(literal) => {
                let _same = literal.span();
            }
        }
    }
    let _punctuation = Punct::new(';', Spacing::Alone);
    let _text = Literal::string("hi");
    let _shown = input.to_string();
    out
}
"##;
    let (ok, stderr) = compile(&dir, "walker", source, &["--crate-type", "proc-macro"]);
    assert!(ok, "the token-tree surface did not compile in a proc-macro build:\n{stderr}");
}
