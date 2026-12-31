//! A generic body is checked once **with its parameters open**, and a bound the
//! body needs of a parameter the declaration does not promise is `E0277`.
//!
//! The build used to check a generic body only at its instantiations. At an
//! instantiation the argument answers every bound, so the declaration's own promise
//! was never asked: `fn dup<T>(o: Option<&T>) -> Option<T> { o.cloned() }` compiled
//! and printed `true` while rustc refused it, in a crate that calls `dup` and in one
//! that does not.
//!
//! The other half of the rule is the abstention, and it is the half that keeps the
//! first from being a false refusal: a parameter reaching an operation through a
//! `where` clause, a supertrait or a closure must be **decided** correctly, and one
//! reaching it through an `impl`'s parameter list — which this check does not model —
//! must be left alone. Each of those is a test here, because a rule that refused all
//! of them would pass the first test and break programs rustc compiles.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-open-bound-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// The compiler's answer to one library source: did it build, and what did it say.
fn build(name: &str, src: &str) -> (bool, String) {
    let dir = scratch(name);
    let file = dir.join("probe.rs");
    std::fs::write(&file, src).expect("the program");
    let out = Command::new(bustc())
        .args(["--edition=2021", "--crate-type", "lib", "--emit=metadata"])
        .arg("-o")
        .arg(dir.join("probe.rmeta"))
        .arg(&file)
        .output()
        .expect("the compiler runs");
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    (out.status.success(), stderr)
}

fn refused(name: &str, src: &str) -> String {
    let (ok, stderr) = build(name, src);
    assert!(!ok, "{name}: a body that needs an undeclared bound compiled:\n{stderr}");
    stderr
}

fn accepted(name: &str, src: &str) {
    let (ok, stderr) = build(name, src);
    assert!(ok, "{name}: a body whose bound its declaration promises was refused:\n{stderr}");
}

/// The program the build used to compile: `cloned` over an `Option<&T>` needs
/// `T: Clone` and the signature declares nothing.
#[test]
fn an_undeclared_bound_is_the_bound_that_is_missing() {
    let stderr = refused(
        "undeclared",
        "pub fn dup<T>(o: Option<&T>) -> Option<T> { o.cloned() }\n",
    );
    assert!(stderr.contains("E0277"), "the code rustc gives:\n{stderr}");
    assert!(stderr.contains("`T: Clone`"), "the bound rustc names, and the parameter's own name:\n{stderr}");
    // The statement that needed it, not the declaration's signature: rustc points
    // inside the body.
    assert!(stderr.contains("1:"), "a location in the body's line:\n{stderr}");
}

/// The same body with nothing instantiating it: rustc checks every item's body, so
/// this is the half a check at the instantiations can never reach.
#[test]
fn an_uninstantiated_body_is_checked_too() {
    refused("unused", "pub fn dup<T>(o: Option<&T>) -> Option<T> { o.cloned() }\n");
}

/// A declaration that writes the bound is answered from it — the arm that keeps the
/// rule from refusing every generic body that uses one.
#[test]
fn a_declared_bound_answers() {
    accepted("declared", "pub fn dup<T: Clone>(o: Option<&T>) -> Option<T> { o.cloned() }\n");
}

/// A `where` predicate is folded into the parameter's rows, so it answers too.
#[test]
fn a_where_clause_answers() {
    accepted("where", "pub fn dup<T>(o: Option<&T>) -> Option<T> where T: Clone { o.cloned() }\n");
}

/// A `where` clause on a projection of a parameter promises the bound for that
/// projection too: `where P::Token: Parse` answers the obligation `P::Token:
/// Parse` an open body's call asks.
#[test]
fn a_where_clause_projection_answers() {
    accepted(
        "projection",
        r#"pub trait Parse: Sized {}
pub trait Peek { type Token; }
pub struct Punctuated<T, P>(T, P);
impl<T, P> Punctuated<T, P> {
    pub fn parse_terminated_with<'a>(input: u16, parser: fn(u16) -> Option<T>) -> Option<Self>
    where P: Parse {
        let _ = input;
        let _ = parser;
        None
    }
}
pub struct Buffer;
impl Buffer {
    pub fn parse_terminated<T, P>(&self, parser: fn(u16) -> Option<T>, sep: P) -> Option<Punctuated<T, P::Token>>
    where P: Peek, P::Token: Parse {
        let _ = sep;
        Punctuated::parse_terminated_with(1, parser)
    }
}
"#,
    );
}

/// A supertrait of a declared bound answers: `T: Show` where `Show: Clone` is a
/// promise of `Clone`, and a check that read only the written rows would refuse it.
#[test]
fn a_supertrait_answers() {
    accepted(
        "supertrait",
        "pub trait Show: Clone {}\npub fn dup<T: Show>(o: Option<&T>) -> Option<T> { o.cloned() }\n",
    );
}

/// A closure written in an open body is in the same parameter scope, so the bound it
/// needs is the same question — and it is asked there rather than skipped.
#[test]
fn a_closure_in_an_open_body_asks_the_same_question() {
    let stderr = refused(
        "closure",
        "pub fn via<T>(o: Option<&T>) -> Option<T> {\n    let f = |x: Option<&T>| x.cloned();\n    f(o)\n}\n",
    );
    assert!(stderr.contains("E0277") && stderr.contains("`T: Clone`"), "{stderr}");
}

/// A method's parameters are its `impl`'s as much as its own, and a bound reached
/// through the `impl`'s list is the shape this check does not model: it abstains, and
/// the body keeps the check it always had, at its instantiations.
#[test]
fn a_methods_impl_bound_is_left_alone() {
    accepted(
        "method",
        r#"pub struct W<T>(pub T);

impl<T: Clone> W<T> {
    pub fn dup(&self) -> W<T> {
        W(self.0.clone())
    }

    pub fn dup2<U: Clone>(&self, u: U) -> U {
        u.clone()
    }
}
"#,
    );
}

/// A parameter a body only passes through is no bound at all: the check asks about
/// the operations a body performs, never about the parameter's existence.
#[test]
fn a_body_that_asks_nothing_is_not_refused() {
    accepted("plain", "pub fn ident<T>(value: T) -> T { value }\n");
}
