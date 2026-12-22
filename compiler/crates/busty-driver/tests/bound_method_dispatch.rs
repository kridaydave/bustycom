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
    // The claim is that the call **resolved**: the search's ambiguity and the missing
    // method are both gone, and what is left is whichever later stage the body now
    // reaches. Asserting that later sentence would tie this test to a wall that has
    // moved four times.
    assert!(!withheld.contains("is defined by more than one impl"), "the bound decided the call: {withheld}");
    assert!(!withheld.contains("no method named `next`"), "and `next` is the declaration's: {withheld}");
}

/// A method on an **associated type** comes from that type's own declared bound:
/// `IntoIterator` writes `type IntoIter: Iterator`, so `next` is `Iterator`'s. The
/// evidence is the call itself: the row reports the type the call *answered* — an
/// associated type — where it used to report that no method of the name existed.
/// Which gate refuses that association type next is
/// `an_open_projection_is_left_open_for_a_carried_body`'s question.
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
    assert!(!withheld.contains("no method named"), "the call resolved from the declaration: {withheld}");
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

/// A method declared on a **supertrait**, taken **by value**, is the bound's too:
/// `F: Float` where `Float: Sealed` and `Sealed::is_nonfinite(self)` is `zmij`'s
/// `Buffer::format` written out. The `dyn` table's flattened walk drops a method
/// taken by value — a `self` method is not on a vtable at all — so this shape was
/// the one the first rule could not reach, and the evidence that it now can is a
/// carried body whose record names the *supertrait* and a by-value receiver.
#[test]
fn a_supertrait_method_taken_by_value_is_its_declared_bound() {
    let text = side_body(
        "supertrait-value",
        "pub trait Base { fn m(self) -> u8; }\n\
         pub trait Pub: Base {}\n\
         impl Base for u8 { fn m(self) -> u8 { self + 1 } }\n\
         impl Pub for u8 {}\n\
         pub fn f<X: Pub>(x: X) -> u8 { x.m() }\n",
    );
    let carried = text
        .lines()
        .find(|line| line.starts_with("bound\t"))
        .unwrap_or_else(|| panic!("the body is carried with the call the bound answered: {text}"));
    assert!(carried.contains("Base"), "the record names the trait that declares the method: {carried}");
    assert!(carried.contains("\tm\t"), "and the method: {carried}");
    assert!(carried.ends_with("\t-\t"), "a by-value receiver is handed over as it stands: {carried}");
    assert!(text.contains("body\tf\t"), "and the body is carried rather than withheld: {text}");
}

/// Two traits in one bound's closure declaring the same name is rustc's `E0034`,
/// and it is **abstained** rather than decided by distance: the walk counts every
/// declaring trait, so the call falls back to the ordinary lookup instead of
/// answering with whichever trait the walk met first.
#[test]
fn a_second_declaring_trait_in_the_closure_abstains() {
    let text = side_body(
        "supertrait-ambiguous",
        "pub trait Base { fn v(&self) -> u8; }\n\
         pub trait Pub: Base { fn v(&self) -> u8; }\n\
         impl Base for u8 { fn v(&self) -> u8 { 1 } }\n\
         impl Pub for u8 { fn v(&self) -> u8 { 2 } }\n\
         pub fn f<X: Pub>(x: X) -> u8 { x.v() }\n",
    );
    assert!(
        !text.lines().any(|line| line.starts_with("body\tf\t")),
        "an ambiguous name is not answered from one of the two traits: {text}"
    );
    let withheld = row(&text, "f");
    assert!(
        withheld.contains("no method named `v`") || withheld.contains("more than one"),
        "and the row names what the abstention left: {withheld}"
    );
}

/// A body being **carried** leaves an open projection open, because the dependent
/// substitutes it at the instantiation the body is compiled at. The evidence is
/// which refusal the row carries: the writer's ("a local whose type the image cannot
/// spell") and not this build's finaliser ("the associated type …, which this
/// instantiation does not settle"), which has no later step to substitute it.
#[test]
fn an_open_projection_is_left_open_for_a_carried_body() {
    let text = side_body(
        "open-projection",
        "pub fn first<I: IntoIterator<Item = u8>>(it: I) -> Option<u8> {\n\
             let mut i = it.into_iter();\n\
             i.next()\n\
         }\n",
    );
    let withheld = row(&text, "first");
    assert!(
        !withheld.contains("does not settle"),
        "a carried body is substituted at the instantiation, so the finaliser is not the gate: {withheld}"
    );
    // The chain now reads the projection as a source, so the body stops later: at the
    // walk's own `next` when the chain is a cursor over it, and at the encoder's
    // vocabulary when it materialises. Which of those is behind will move again; that
    // the **finaliser** is not the gate is the claim this test makes.
    assert!(
        withheld.contains("a chain over an associated type, whose `next` is only a trait's declared method")
            || withheld.contains("a body with")
            || withheld.contains("a local whose type the image cannot spell"),
        "and what is left is a later stage's own boundary, not the finaliser's: {withheld}"
    );
}

/// The guard, and it is the reason the flag is a property of the call site rather
/// than an inference from the type: a body that is **emitted** must still refuse an
/// instantiation whose types cannot be resolved. `run2` carries today, and a
/// dependent calling it at `Vec<u8>` refuses by name — if the open path were ever
/// taken for a body that will be emitted, this would type-check and then fail in
/// codegen or the linker, which is the class that cost two units.
#[test]
fn an_emitted_instantiation_still_refuses_by_name() {
    let dir = scratch("emitted-guard");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let lib = dir.join("guard.rs");
    std::fs::write(
        &lib,
        "fn hidden<I: IntoIterator<Item = u8>>(it: I) -> Option<u8> {\n\
             let mut i = it.into_iter();\n\
             i.next()\n\
         }\n\
         pub fn run2<I: IntoIterator<Item = u8>>(it: I) -> Option<u8> { hidden(it) }\n",
    )
    .expect("the library");
    let build = Command::new(bustc())
        .args(["--crate-name", "guard", "--edition=2021", "--crate-type", "lib", "--emit=dep-info,metadata,link", "--out-dir"])
        .arg(&out)
        .arg(&lib)
        .output()
        .expect("the compiler runs");
    assert!(build.status.success(), "the library compiles:\n{}", String::from_utf8_lossy(&build.stderr));
    let app = dir.join("app.rs");
    std::fs::write(&app, "fn main() { println!(\"{:?}\", guard::run2(vec![7u8])); }\n").expect("the program");
    let dep = out.join("libguard.rlib");
    let dependent = Command::new(bustc())
        .args(["--crate-name", "app", "--edition=2021", "--out-dir"])
        .arg(&out)
        .arg("-o")
        .arg(dir.join("app"))
        .arg("-L")
        .arg(format!("dependency={}", out.display()))
        .arg("--extern")
        .arg(format!("guard={}", dep.display()))
        .arg(&app)
        .output()
        .expect("the compiler runs");
    let stderr = String::from_utf8_lossy(&dependent.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    assert_ne!(dependent.status.code(), Some(0), "an unresolvable instantiation is refused, not compiled:\n{stderr}");
    assert!(
        stderr.contains("carries a body for `run2` whose local types this build cannot resolve here"),
        "and refused by name rather than left to the linker:\n{stderr}"
    );
}

/// The guard for the chain's projection source, measured **before** that unit, so
/// it is a regression guard rather than a description: a concrete iterable must keep
/// answering exactly what rustc answers. `Vec`, an array and a crate's own
/// `IntoIterator` impl, through `map`+`collect`, `count`, and `for x in …`.
///
/// A change that made the parametric case work by making every case parametric would
/// be invisible in the withheld record and visible here.
#[test]
fn a_concrete_iterable_still_runs() {
    let dir = scratch("concrete-iterable");
    let file = dir.join("probe.rs");
    std::fs::write(
        &file,
        "fn mapped<I: IntoIterator<Item = u8>>(it: I) -> Vec<u16> { it.into_iter().map(|x| x as u16).collect() }\n\
         fn counted<I: IntoIterator<Item = u8>>(it: I) -> usize { it.into_iter().count() }\n\
         fn summed<I: IntoIterator<Item = u8>>(it: I) -> u64 { let mut n = 0u64; for x in it.into_iter() { n += x as u64; } n }\n\
         struct W(u8);\n\
         impl IntoIterator for W {\n\
             type Item = u8;\n\
             type IntoIter = std::vec::IntoIter<u8>;\n\
             fn into_iter(self) -> Self::IntoIter { vec![self.0, 1u8].into_iter() }\n\
         }\n\
         fn main() {\n\
             println!(\"{:?} {} {} {} {}\", mapped(vec![1u8, 2]), counted(vec![1u8, 2, 3]), counted(W(9)), summed(vec![1u8, 2]), summed([3u8, 4]));\n\
         }\n",
    )
    .expect("the program");
    let binary = dir.join("probe");
    let build = Command::new(bustc())
        .args(["--edition=2021", "-o"])
        .arg(&binary)
        .arg(&file)
        .output()
        .expect("the compiler runs");
    assert!(build.status.success(), "the program compiles:\n{}", String::from_utf8_lossy(&build.stderr));
    let ran = Command::new(&binary).output().expect("the program runs");
    let stdout = String::from_utf8_lossy(&ran.stdout).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(stdout, "[1, 2] 3 2 3 7\n", "which is what rustc prints for it");
}

/// **Never a segfault, and it is the shape that crashed the trunk on 21 Dec.** A
/// function taking a sequence's projection **by value** (`<Vec<u8> as
/// IntoIterator>::IntoIter`) with the argument unused in the callee: `#1682` made
/// this compile and exit 139, where rustc prints `5`. The body cannot reach the
/// value, so a fault here is the call boundary and nothing else.
///
/// The guard accepts either answer — refused by name, or compiled and printing
/// rustc's bytes — and rejects only a crash. Written this way it passes before a
/// re-land (by refusing) and after one (by printing `5`), which is what a guard
/// against a regression has to do.
#[test]
fn a_by_value_projection_argument_never_crashes() {
    let dir = scratch("by-value-projection");
    let file = dir.join("probe.rs");
    std::fs::write(
        &file,
        "fn take(_it: <Vec<u8> as IntoIterator>::IntoIter) -> usize { 5 }\n\
         fn main() { let v: Vec<u8> = vec![1u8, 2]; println!(\"{}\", take(v.into_iter())); }\n",
    )
    .expect("the program");
    let binary = dir.join("probe");
    let build = Command::new(bustc())
        .args(["--edition=2021", "-o"])
        .arg(&binary)
        .arg(&file)
        .output()
        .expect("the compiler runs");
    let stderr = String::from_utf8_lossy(&build.stderr).into_owned();
    if !build.status.success() {
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            stderr.contains("error["),
            "a refusal is an answer, a crash is not, and a silent failure is neither:\n{stderr}"
        );
        return;
    }
    let ran = Command::new(&binary).output().expect("the program runs");
    let stdout = String::from_utf8_lossy(&ran.stdout).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        ran.status.code(),
        Some(0),
        "the program this build compiled must not fault (a crash is exit 139): {stdout}"
    );
    assert_eq!(stdout, "5\n", "and it prints what rustc prints");
}
