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

#[test]
fn the_proc_macro_crate_is_in_the_extern_prelude() {
    let dir = scratch("prelude");
    let (ok, stderr) = compile(
        &dir,
        "prelude_only",
        "use proc_macro::TokenStream;\n#[proc_macro_derive(Noop)]\npub fn noop(input: TokenStream) -> TokenStream { input }\n",
        &["--crate-type", "proc-macro"],
    );
    assert!(ok, "`use proc_macro::TokenStream` resolves without `extern crate proc_macro`:\n{stderr}");
}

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

/// The expander's symbols and its answer sentinels are one definition on both
/// sides: a name either end spells differently is a dylib the host cannot call, and a
/// sentinel that differs reads as an answer length of several petabytes.
#[test]
fn the_expander_symbols_are_the_loaders() {
    assert_eq!(busty_driver::prelude::PROC_MACRO_PUT_SYMBOL, busty_macro_host::BUSTC_PUT_SYMBOL);
    assert_eq!(busty_driver::prelude::PROC_MACRO_EXPAND_SYMBOL, busty_macro_host::BUSTC_EXPAND_SYMBOL);
    assert_eq!(busty_driver::prelude::PROC_MACRO_ANSWER_SYMBOL, busty_macro_host::BUSTC_ANSWER_SYMBOL);
    assert_eq!(busty_driver::prelude::PROC_MACRO_NO_SUCH_MACRO, busty_macro_host::BUSTC_NO_SUCH_MACRO);
    assert_eq!(busty_driver::prelude::PROC_MACRO_BAD_INPUT, busty_macro_host::BUSTC_BAD_INPUT);
    assert_eq!(busty_driver::prelude::PROC_MACRO_TOO_LARGE, busty_macro_host::BUSTC_TOO_LARGE);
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

/// The host binary beside the compiler, built on demand when this invocation did
/// not build the whole workspace's binaries.
fn host_binary() -> PathBuf {
    let exe = bustc();
    let dir = exe.parent().expect("the compiler's directory");
    let candidate = dir.join("busty-macro-host");
    if candidate.is_file() {
        return candidate;
    }
    let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let build = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()))
        .args(["build", "--quiet", "-p", "busty-macro-host"])
        .current_dir(&workspace)
        .status()
        .expect("cargo builds the host");
    assert!(build.success(), "building busty-macro-host failed");
    assert!(candidate.is_file(), "the host was not built at {}", candidate.display());
    candidate
}

/// A derive this compiler built is *expanded* by this compiler: the artifact carries
/// the three entry points a loader calls, the host reads them out of the dynamic
/// symbol table, and the consumer compiled against the dylib prints what rustc prints.
///
/// That is the whole difference between `serde_derive` compiling and `serde` working:
/// the declaration table says what the crate declares, and an expansion needs a
/// function the loader can name. `Greeting` reads the struct's name off the tokens it
/// is handed, so the line the program prints is evidence of the round trip.
#[test]
fn a_bustc_built_derive_expands_and_the_program_runs() {
    let dir = scratch("expands");
    let (ok, stderr) = compile(&dir, "greeter", DERIVE, &["--crate-type", "proc-macro"]);
    assert!(ok, "a proc-macro crate did not compile:\n{stderr}");
    let dylib = dir.join("libgreeter.so");
    let bytes = std::fs::read(&dylib).expect("the dylib was written");
    let text = String::from_utf8_lossy(&bytes);
    for symbol in [
        busty_macro_host::BUSTC_PUT_SYMBOL,
        busty_macro_host::BUSTC_EXPAND_SYMBOL,
        busty_macro_host::BUSTC_ANSWER_SYMBOL,
    ] {
        assert!(text.contains(symbol), "the artifact exports no `{symbol}` entry point");
    }
    // The consumer is a separate compilation that links the dylib the first one
    // produced, exactly as cargo hands a proc-macro dependency back.
    std::fs::write(dir.join("user.rs"), "#[derive(Greeting)]\nstruct Greeter;\n").expect("the consumer");
    let build = Command::new(bustc())
        .current_dir(&dir)
        .arg("--edition=2024")
        .arg("--crate-name=user")
        .arg("--crate-type=bin")
        .arg("--extern")
        .arg(format!("greeter={}", dylib.display()))
        .arg("user.rs")
        .arg("-o")
        .arg("user")
        .env("BUSTY_MACRO_HOST", host_binary())
        .output()
        .expect("bustc runs");
    assert!(build.status.success(), "the consumer did not compile:\n{}", String::from_utf8_lossy(&build.stderr));
    let run = Command::new(dir.join("user")).output().expect("the program runs");
    assert!(run.status.success(), "the program exited {:?}", run.status);
    // `Greeting` answers with a `main` that prints the name it read off its input.
    assert_eq!(String::from_utf8_lossy(&run.stdout), "Greeter\n");
}

/// The loader's own view of a `bustc`-built dylib: it lists the derives, expands one
/// through the generated entry points, and answers a name the table does not hold with
/// `host/no-such-macro` rather than an empty expansion.
#[test]
fn the_loader_expands_through_the_generated_entry_points() {
    let dir = scratch("loader");
    let (ok, stderr) = compile(&dir, "greeter", DERIVE, &["--crate-type", "proc-macro"]);
    assert!(ok, "a proc-macro crate did not compile:\n{stderr}");
    // SAFETY: this test's own dylib, built from the fixture above in this process's
    // lifetime; loading it runs only the code that fixture contains.
    let krate = unsafe { busty_macro_host::ProcMacroCrate::load(&dir.join("libgreeter.so")) }
        .expect("the dylib loads");
    let names: Vec<String> = krate.macros().iter().map(|mac| mac.name.clone()).collect();
    assert_eq!(names, vec!["Greeting".to_owned(), "Counter".to_owned()]);
    let answer = krate.expand_derive("Greeting", "struct Greeter;").expect("the derive expands");
    // The answer is token text, and this surface renders every tree separated: the
    // compiler re-parses it, so the spacing is not the derive's own spelling.
    assert!(answer.contains("fn main"), "the expansion is not the derive's answer: {answer}");
    assert!(answer.contains("Greeter"), "the expansion lost the name read off the input: {answer}");
    let unknown = krate.expand_derive("Nope", "struct Greeter;").expect_err("no such macro");
    assert_eq!(unknown.code, busty_macro_host::ErrorCode::NoSuchMacro);
    assert!(unknown.sentence().contains("Nope"), "{}", unknown.sentence());
}

/// A derive declared inside a module expands too: the `pub` wrapper the dispatcher
/// calls is generated into the module the `#[proc_macro_derive]` function lives in,
/// because that function is private as often as not and a root-level dispatcher
/// cannot name it.
#[test]
fn a_derive_in_a_module_is_reached_through_its_own_module() {
    let dir = scratch("module-derive");
    let source = r#"
extern crate proc_macro;

use core::str::FromStr;
use proc_macro::TokenStream;

mod inner {
    use core::str::FromStr;
    use proc_macro::TokenStream;

    #[proc_macro_derive(Deep)]
    fn deep(_input: TokenStream) -> TokenStream {
        TokenStream::from_str("fn main() { println!(\"deep\"); }").unwrap_or(TokenStream::new())
    }
}
"#;
    let (ok, stderr) = compile(&dir, "nested", source, &["--crate-type", "proc-macro"]);
    assert!(ok, "a proc-macro crate with a derive in a module did not compile:\n{stderr}");
    std::fs::write(dir.join("user.rs"), "#[derive(Deep)]\nstruct Greeter;\n").expect("the consumer");
    let build = Command::new(bustc())
        .current_dir(&dir)
        .arg("--edition=2024")
        .arg("--crate-name=user")
        .arg("--crate-type=bin")
        .arg("--extern")
        .arg(format!("nested={}", dir.join("libnested.so").display()))
        .arg("user.rs")
        .arg("-o")
        .arg("user")
        .env("BUSTY_MACRO_HOST", host_binary())
        .output()
        .expect("bustc runs");
    assert!(build.status.success(), "the consumer did not compile:\n{}", String::from_utf8_lossy(&build.stderr));
    let run = Command::new(dir.join("user")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&run.stdout), "deep\n");
}
