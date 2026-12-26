//! A trait path written without the arguments its declaration requires.
//!
//! rustc's E0107 is about arity and not about defaults: `trait Add<Rhs = Self>`
//! is nameable bare, and `trait Foo<A, B = u8>` is not — it has to write `A`.
//! Five positions name a trait, and the rule that reads them is one function
//! where the path becomes a trait reference, so these tests pin every position
//! rather than the one the conformance corpus happens to write: a parameter
//! list, a `where` clause, the bound on an associated type, a supertrait list and
//! an `impl` header.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// The program was refused, and this is what the compiler said.
fn refuse(source: &str, name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("bustc-trait-arity-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!built.status.success(), "{name}: a program rustc rejects compiled");
    String::from_utf8_lossy(&built.stderr).into_owned()
}

/// The program built and this is what it printed.
fn accept(source: &str, name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("bustc-trait-arity-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    assert!(
        built.status.success(),
        "{name}: a program rustc accepts was refused: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    let _ = std::fs::remove_dir_all(&dir);
    String::from_utf8_lossy(&ran.stdout).into_owned()
}

/// The `missing generics` sentence rustc writes for a path that wrote none, with
/// the trait's own name rather than the path's.
fn missing_generics(trait_name: &str) -> String {
    format!("error[E0107]: missing generics for trait `{}`", trait_name)
}

#[test]
fn a_parameter_list_writes_the_argument_its_trait_declares() {
    let stderr = refuse("fn f<T: core::ops::RangeBounds>(_x: T) {}\nfn main() {}\n", "param");
    assert!(stderr.contains(&missing_generics("RangeBounds")), "{stderr}");
    // One complaint: the parameter is still registered, so the field that names
    // it is not a second error about a type the source did declare.
    assert!(!stderr.contains("E0425"), "{stderr}");
}

#[test]
fn a_where_clause_reads_the_same_rule() {
    let stderr = refuse("fn f<T>() where T: core::ops::RangeBounds {}\nfn main() {}\n", "where");
    assert!(stderr.contains(&missing_generics("RangeBounds")), "{stderr}");
}

#[test]
fn an_associated_type_bound_reads_the_same_rule() {
    let stderr = refuse("trait Ass<A> {}\ntrait Sup {\n    type B: Ass;\n}\nfn main() {}\n", "assoc");
    assert!(stderr.contains(&missing_generics("Ass")), "{stderr}");
}

#[test]
fn a_supertrait_list_reads_the_same_rule() {
    let stderr = refuse("trait Ass<A> {}\ntrait Sup: Ass {}\nfn main() {}\n", "super");
    assert!(stderr.contains(&missing_generics("Ass")), "{stderr}");
}

#[test]
fn an_impl_header_reads_the_same_rule() {
    let stderr = refuse(
        "struct Meters;\nimpl core::ops::RangeBounds for Meters {\n    fn start_bound(&self) -> core::ops::Bound<&usize> { loop {} }\n    fn end_bound(&self) -> core::ops::Bound<&usize> { loop {} }\n}\nfn main() {}\n",
        "impl",
    );
    assert!(stderr.contains(&missing_generics("RangeBounds")), "{stderr}");
}

/// A count that is wrong without being zero is rustc's other E0107 sentence,
/// from the same rule. A trailing default does not rescue a missing required
/// argument — `trait Foo<A, B = u8>` written bare is still "missing generics",
/// because `A` has no default — and a list that is short but not empty is the
/// takes/supplied sentence.
#[test]
fn a_partial_list_is_the_takes_and_supplied_sentence() {
    let stderr = refuse("trait Foo<A, B = u8> {}\nfn f<T: Foo>(_x: T) {}\nfn main() {}\n", "partial");
    assert!(stderr.contains(&missing_generics("Foo")), "{stderr}");
    let stderr = refuse("trait Foo<A, B> {}\nfn f<T: Foo<u8>>(_x: T) {}\nfn main() {}\n", "short");
    assert!(
        stderr.contains("error[E0107]: trait takes 2 generic arguments but 1 generic argument was supplied"),
        "{stderr}"
    );
}

/// The legal half: a parameter whose default the declaration wrote fills in, and
/// none of these is refused. `Add`'s one parameter declares `Rhs = Self`, so
/// `impl core::ops::Add for Meters` is `Add<Meters>`; `From<u8>` writes its
/// argument; and a supertrait whose parameter defaults to a concrete type needs
/// no argument at all.
#[test]
fn a_defaulted_trait_argument_still_fills_in() {
    let stdout = accept(
        r#"
struct Meters(i64);

impl core::ops::Add for Meters {
    type Output = Meters;
    fn add(self, other: Meters) -> Meters {
        Meters(self.0 + other.0)
    }
}

struct Width(u8);

impl From<u8> for Width {
    fn from(n: u8) -> Width {
        Width(n)
    }
}

trait Sup<T = i64> {
    fn value(&self) -> T;
}

trait Sub: Sup {}

struct S;

impl Sup for S {
    fn value(&self) -> i64 {
        11
    }
}

impl Sub for S {}

fn main() {
    println!("{}", (Meters(3) + Meters(4)).0);
    println!("{}", Width::from(9u8).0);
    println!("{}", S.value());
}
"#,
        "defaults",
    );
    assert_eq!(stdout, "7\n9\n11\n");
}

/// A bound written above the trait it names is folded in pass 2 before that
/// trait's parameter row exists, so the arity has to come from the declaration
/// itself: `syn`'s `token.rs` writes `S: IntoSpans<Span>` and `span.rs`, later
/// in the crate, declares `trait IntoSpans<S>`. The declaration is still held
/// to its own arity — a bare `S: IntoSpans` above the trait is `E0107`.
#[test]
fn a_bound_above_the_trait_it_names_reads_the_arity_it_declared() {
    let stdout = accept(
        r#"
mod token {
    use crate::span::IntoSpans;
    use crate::span::Span;

    pub struct Group {
        pub span: Span,
    }

    pub fn group<S: IntoSpans<Span>>(span: S) -> Group {
        Group { span: span.into_spans() }
    }
}

mod span {
    #[derive(Clone, Copy)]
    pub struct Span;

    pub trait IntoSpans<S> {
        fn into_spans(self) -> S;
    }

    impl IntoSpans<Span> for Span {
        fn into_spans(self) -> Span {
            self
        }
    }
}

fn main() {
    let _ = token::group(span::Span);
    println!("ok");
}
"#,
        "bound-above-trait",
    );
    assert_eq!(stdout, "ok\n");
    let stderr = refuse("mod token {\n    pub fn group<S: crate::span::IntoSpans>(_span: S) {}\n}\nmod span {\n    pub trait IntoSpans<S> {}\n}\nfn main() {}\n", "bound-above-trait-bare");
    assert!(stderr.contains(&missing_generics("IntoSpans")), "{stderr}");
}
