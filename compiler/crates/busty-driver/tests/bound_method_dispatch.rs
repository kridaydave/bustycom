//! A call on a **type parameter** is answered by the parameter's own declaration,
//! not by a search over impls.
//!
//! `fn first<I: IntoIterator<Item = u8>>(it: I)` with `it.into_iter()` was refused
//! in the abstract body check with "multiple applicable items in scope: `into_iter`
//! is defined by more than one impl of `{type parameter}`" — the blanket
//! `impl<I: Iterator> IntoIterator for I` is in the field beside the bound, so a
//! search reads two applicable items for a call rustc settles from the declaration.
//! The callee is a row in the bound trait's declared-method table, and a required
//! method has no `DefId`, so the call is `BoundCall { trait_def, slot, sig, … }`
//! rather than a `MethodCall` naming a function.
//!
//! The witness is the library's side body file, because the abstract check is where
//! the call is met: a row that no longer names the ambiguity is the acceptance, and
//! the wall it does name is the next unit's.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-bound-call-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Build one library and read its side body file.
fn side_body(name: &str, src: &str) -> String {
    let dir = scratch(name);
    let file = dir.join("dep.rs");
    std::fs::write(&file, src).expect("the library");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let build = Command::new(bustc())
        .args(["--crate-name", "dep", "--edition=2021", "--crate-type", "lib", "--emit=dep-info,metadata,link", "--out-dir"])
        .arg(&out)
        .arg(&file)
        .output()
        .expect("the compiler runs");
    assert!(build.status.success(), "the library compiles:\n{}", String::from_utf8_lossy(&build.stderr));
    let text = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side body file");
    let _ = std::fs::remove_dir_all(&dir);
    text
}

fn row<'a>(text: &'a str, item: &str) -> &'a str {
    text.lines()
        .find(|line| line.starts_with(&format!("withheld\t{item}\t")))
        .unwrap_or_else(|| panic!("`{item}` is withheld by name: {text}"))
}

/// `into_iter()` on a parameter is the bound's method. Before this rule the row
/// read "multiple applicable items in scope: `into_iter` is defined by more than
/// one impl of `{type parameter}`"; the sentence it reads now names the *result* of
/// the call — an associated type — which is the positive evidence that the bound
/// was consulted and its answer is the projection rustc names.
#[test]
fn a_call_on_a_parameter_is_its_declared_bound() {
    let text = side_body(
        "into-iter",
        "pub fn first<I: IntoIterator<Item = u8>>(it: I) -> Option<u8> {\n\
             let mut i = it.into_iter();\n\
             i.next()\n\
         }\n",
    );
    let withheld = row(&text, "first");
    assert!(
        !withheld.contains("is defined by more than one impl"),
        "the bound decides the call, so the search's ambiguity is no longer the wall: {withheld}"
    );
    assert!(
        withheld.contains("associated type"),
        "and what the call answered is the associated type the declaration names: {withheld}"
    );
}

/// A method on an **associated type** comes from that type's own declared bound:
/// `IntoIterator` writes `type IntoIter: Iterator`, so `next` is `Iterator`'s. The
/// evidence is the call itself: the row now reports a type it could not equate
/// (`expected `u8`, found `{associated type}``) where it used to report that no
/// method of the name existed.
#[test]
fn a_call_on_an_associated_type_is_its_declared_bound() {
    let text = side_body(
        "assoc-type",
        "pub fn first<I: IntoIterator<Item = u8>>(it: I) -> u8 {\n\
             let mut i = it.into_iter();\n\
             match i.next() {\n\
                 Some(x) => x,\n\
                 None => 0,\n\
             }\n\
         }\n",
    );
    let withheld = row(&text, "first");
    assert!(
        !withheld.contains("no method named `next`"),
        "`next` is `Iterator`'s, promised by `IntoIterator::IntoIter`'s own bound: {withheld}"
    );
    assert!(
        withheld.contains("associated type") && withheld.contains("expected"),
        "and the call happened, so the row reports what it returned: {withheld}"
    );
}

/// The other direction: a parameter that declares **no** bound is not answered by
/// the rule, so a call on it still refuses and its body is still withheld — the rule
/// reads a declaration and never invents one.
#[test]
fn a_parameter_without_the_bound_still_refuses() {
    let src = "pub fn consume<T>(value: T) -> u64 {\n\
                   let mut i = value.into_iter();\n\
                   let _ = i.next();\n\
                   0u64\n\
               }\n";
    let dir = scratch("no-bound");
    let file = dir.join("dep.rs");
    std::fs::write(&file, src).expect("the library");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let build = Command::new(bustc())
        .args(["--crate-name", "dep", "--edition=2021", "--crate-type", "lib", "--emit=metadata", "--out-dir"])
        .arg(&out)
        .arg(&file)
        .output()
        .expect("the compiler runs");
    let text = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side body file");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(build.status.success(), "the library compiles and withholds the body");
    let withheld = row(&text, "consume");
    assert!(
        withheld.contains("into_iter"),
        "a parameter that promises nothing reaches no bound, so the call still refuses: {withheld}"
    );
    assert!(
        !text.lines().any(|line| line.starts_with("body\tconsume")),
        "and the body is not carried: {text}"
    );
}
