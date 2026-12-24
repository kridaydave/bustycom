//! `proc_macro::TokenStream` absorbs an iterator, as rustc declares it.
//!
//! rustc ships `impl Extend<TokenTree> for TokenStream` and `impl
//! Extend<TokenStream> for TokenStream`, so `stream.extend(tokens)` takes any
//! `IntoIterator` of either member — an adaptor chain included. `proc-macro2`'s
//! wrapper writes exactly that in `impl Extend<TokenStream> for TokenStream`
//! (`tts.stream.extend(streams.into_iter().map(TokenStream::unwrap_nightly))`),
//! and a surface whose `extend` was an inherent `Vec<TokenTree>` parameter refused
//! the carried body with `expected Vec<TokenTree>, found Map<..>`.
//!
//! Both surfaces are tested: a plain library crate gets the panicking
//! `PROC_MACRO_CRATE` surface, and a `--crate-type proc-macro` build gets the
//! working token-tree surface that `quote`'s derives extend.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-proc-macro-extend-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

const LIB: &str = r#"
extern crate proc_macro;

use proc_macro::{TokenStream, TokenTree};

pub fn trees(stream: &mut TokenStream, items: Vec<TokenTree>) {
    stream.extend(items.into_iter().map(|tree| tree));
}

pub fn streams(stream: &mut TokenStream, items: Vec<TokenStream>) {
    stream.extend(items.into_iter().map(|stream| stream));
}

pub fn walk<I: IntoIterator<Item = TokenTree>>(stream: &mut TokenStream, items: I) {
    stream.extend(items);
}
"#;

const PROC_MACRO: &str = r#"
extern crate proc_macro;

use proc_macro::{TokenStream, TokenTree};

#[proc_macro_derive(Noop)]
pub fn noop(input: TokenStream) -> TokenStream {
    let mut out = TokenStream::new();
    let mut trees: Vec<TokenTree> = Vec::new();
    for tree in input {
        trees.push(tree);
    }
    out.extend(trees.into_iter());
    let streams: Vec<TokenStream> = Vec::new();
    out.extend(streams.into_iter().map(|stream| stream));
    out
}
"#;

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

/// A library crate naming `proc_macro` extends a stream from an adaptor chain of
/// `TokenTree` and of `TokenStream`, and from a generic `IntoIterator` parameter.
#[test]
fn a_token_stream_takes_an_iterator_chain() {
    let dir = scratch("lib");
    let (ok, stderr) = compile(&dir, "pm", LIB, &["--crate-type", "lib", "--emit=metadata"]);
    assert!(ok, "a `TokenStream` extends from an iterator chain:\n{stderr}");
    assert!(!stderr.contains("mismatched types"), "no Vec-conversion refusal:\n{stderr}");
}

/// A proc-macro build's working token-tree stream takes the same iterators.
#[test]
fn a_proc_macro_build_extends_a_token_stream_from_an_iterator() {
    let dir = scratch("build");
    let (ok, stderr) = compile(&dir, "pmb", PROC_MACRO, &["--crate-type", "proc-macro"]);
    assert!(ok, "a proc-macro build extends a `TokenStream` from an iterator:\n{stderr}");
    assert!(!stderr.contains("mismatched types"), "no Vec-conversion refusal:\n{stderr}");
}

/// A generic body that extends a compiler stream from an adaptor chain is checked
/// with its own parameters — `proc-macro2`'s `wrapper.rs:244` shape — and must not be
/// withheld for a `Vec<TokenTree>` mismatch.
const CARRIED: &str = r#"
extern crate proc_macro;

pub enum TokenStream {
    Compiler(proc_macro::TokenStream),
    Fallback(Vec<u8>),
}

impl TokenStream {
    fn unwrap_nightly(self) -> proc_macro::TokenStream {
        match self {
            TokenStream::Compiler(s) => s,
            TokenStream::Fallback(_) => proc_macro::TokenStream::new(),
        }
    }
}

impl core::iter::Extend<TokenStream> for TokenStream {
    fn extend<I: IntoIterator<Item = TokenStream>>(&mut self, streams: I) {
        match self {
            TokenStream::Compiler(tts) => {
                tts.extend(streams.into_iter().map(TokenStream::unwrap_nightly));
            }
            TokenStream::Fallback(_) => {}
        }
    }
}
"#;

#[test]
fn a_carried_extend_body_is_not_withheld_for_a_vec_mismatch() {
    let dir = scratch("carried");
    let (ok, stderr) = compile(&dir, "dep", CARRIED, &["--crate-type", "lib", "--emit=dep-info,metadata,link"]);
    assert!(ok, "the dependency compiles:\n{stderr}");
    let side = std::fs::read_to_string(dir.join("libdep.bmeta")).expect("the side body file");
    assert!(
        !side.contains("expected `Vec<TokenTree>`"),
        "the abstract check must see `Extend<TokenTree>`, not an inherent Vec parameter: {side}"
    );
    assert!(
        !stderr.contains("expected `Vec<TokenTree>`"),
        "the withheld reason must not name a Vec:\n{stderr}"
    );
}
