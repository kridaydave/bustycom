//! One generic trait implemented at **two argument lists** on one type is picked by
//! the argument's item, and an argument that declares no item is the bound that is
//! missing.
//!
//! `impl Extend<u64> for S` beside `impl Extend<String> for S` cannot be told apart
//! by the receiver: rustc selects the impl whose argument list is what the argument
//! iterates, and this build refused both shapes by name ("a call to `extend` of
//! `Extend` on a type the crate implements at more than one type argument, where the
//! arguments do not pick one") — including the legal ones, which is the direction
//! that costs a crate. `proc_macro2`'s `TokenStream::extend` is the instance: it is
//! what `quote` cannot be built without, and its argument's item is written in the
//! declaration (`I: IntoIterator<Item = TokenTree>`).
//!
//! The other half is a program rustc **refuses**: an argument that declares no
//! iterator has no item to pick with, and the call is `E0277 ... is not an iterator`.
//! Answering only the first half would have turned that refusal into an acceptance.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-extend-item-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Build and run one program: did it run, and what did it print.
fn run(name: &str, src: &str) -> (bool, String, String) {
    let dir = scratch(name);
    let file = dir.join("probe.rs");
    std::fs::write(&file, src).expect("the program");
    let bin = dir.join("probe");
    let build = Command::new(bustc())
        .args(["--edition=2021", "-o"])
        .arg(&bin)
        .arg(&file)
        .output()
        .expect("the compiler runs");
    let stderr = String::from_utf8_lossy(&build.stderr).into_owned();
    if !build.status.success() {
        let _ = std::fs::remove_dir_all(&dir);
        return (false, stderr, String::new());
    }
    let ran = Command::new(&bin).output().expect("the program runs");
    let stdout = String::from_utf8_lossy(&ran.stdout).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    (true, stderr, stdout)
}

const TWO_IMPLS: &str = r#"
struct S {
    seen: Vec<u64>,
}

impl core::iter::Extend<u64> for S {
    fn extend<I: IntoIterator<Item = u64>>(&mut self, items: I) {
        for item in items {
            self.seen.push(item);
        }
    }
}

impl core::iter::Extend<String> for S {
    fn extend<I: IntoIterator<Item = String>>(&mut self, items: I) {
        for _item in items {
            self.seen.push(99);
        }
    }
}
"#;

#[test]
fn a_declared_item_picks_the_impl() {
    let src = format!("{TWO_IMPLS}\nfn push_all<I: IntoIterator<Item = u64>>(s: &mut S, items: I) {{\n    s.extend(items);\n}}\nfn main() {{\n    let mut s = S {{ seen: Vec::new() }};\n    push_all(&mut s, vec![1u64, 2]);\n    println!(\"{{:?}}\", s.seen);\n}}\n");
    let (ok, stderr, stdout) = run("declared", &src);
    assert!(ok, "a legal call to a two-list trait was refused:\n{stderr}");
    assert_eq!(stdout, "[1, 2]\n", "the `Extend<String>` arm pushes 99, so a wrong pick cannot print this");
}

#[test]
fn an_adaptors_item_picks_the_impl() {
    let src = format!("{TWO_IMPLS}\nfn extend_by_map<I: IntoIterator<Item = u64>>(s: &mut S, items: I) {{\n    s.extend(items.into_iter().map(|item| item + 0));\n}}\nfn main() {{\n    let mut s = S {{ seen: Vec::new() }};\n    extend_by_map(&mut s, vec![3u64]);\n    println!(\"{{:?}}\", s.seen);\n}}\n");
    let (ok, stderr, stdout) = run("adaptor", &src);
    assert!(ok, "an argument whose item an adaptor carries was refused:\n{stderr}");
    assert_eq!(stdout, "[3]\n");
}

#[test]
fn an_argument_that_declares_no_iterator_is_the_missing_bound() {
    let src = format!("{TWO_IMPLS}\nfn bad<I>(s: &mut S, items: I) {{\n    s.extend(items);\n}}\nfn main() {{\n    let mut s = S {{ seen: Vec::new() }};\n    bad(&mut s, vec![1u64]);\n    println!(\"{{}}\", s.seen.len());\n}}\n");
    let (ok, stderr, _) = run("undeclared", &src);
    assert!(!ok, "a call whose argument is not an iterator compiled:\n{stderr}");
    assert!(stderr.contains("E0277"), "rustc's code for the missing bound:\n{stderr}");
    assert!(stderr.contains("I: IntoIterator"), "the bound rustc names:\n{stderr}");
}

/// The item an **adaptor chain** carries decides the pick inside a generic body, and
/// the witness is the library's own side body file: the abstract check is where the
/// ambiguity is met, so the withheld reason must no longer name it.
///
/// `two.extend(items.into_iter().map(Piece::A))` over `I: IntoIterator<Item = u64>`
/// has an argument whose item is `Piece` — the mapped function's return — while the
/// parameter's declaration says `u64`. Only the adaptor names the impl rustc picks,
/// and the argument's own type is the source, so nothing else can.
#[test]
fn an_adaptors_item_settles_a_two_list_pick_in_a_generic_body() {
    let dir = scratch("adaptor-item");
    let src = "\
pub struct Two(pub u64);
pub enum Piece { A(u64), B }
impl core::iter::Extend<Piece> for Two {
    fn extend<I: IntoIterator<Item = Piece>>(&mut self, items: I) {
        for item in items { match item { Piece::A(n) => self.0 += n, Piece::B => {} } }
    }
}
impl core::iter::Extend<String> for Two {
    fn extend<I: IntoIterator<Item = String>>(&mut self, items: I) {
        for _item in items { self.0 += 1000; }
    }
}
pub fn two_list_extend<I: IntoIterator<Item = u64>>(two: &mut Two, items: I) {
    two.extend(items.into_iter().map(Piece::A));
}
";
    let file = dir.join("dep.rs");
    std::fs::write(&file, src).expect("the library");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let build = Command::new(bustc())
        .args(["--crate-name", "twolist", "--edition=2021", "--crate-type", "lib", "--emit=dep-info,metadata,link", "--out-dir"])
        .arg(&out)
        .arg(&file)
        .output()
        .expect("the compiler runs");
    assert!(build.status.success(), "the library compiles:\n{}", String::from_utf8_lossy(&build.stderr));
    let side = out.join("libtwolist.bmeta");
    let text = std::fs::read_to_string(&side).expect("the side body file");
    let row = text.lines().find(|line| line.starts_with("withheld\ttwo_list_extend\t"));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        row.is_none_or(|row| !row.contains("do not pick one")),
        "the adaptor's item decides the impl, so the ambiguity is no longer the wall: {text}"
    );
    assert!(
        text.lines().any(|line| line.starts_with("body\ttwo_list_extend\t")) || row.is_some(),
        "the generic body either crossed or was withheld for a later shape: {text}"
    );
}

/// Two impls whose argument lists the call's argument does **not** settle keep the
/// refusal they had: `call` names a `u8` item against impls at `u64` and `String`,
/// so nothing picks one and a guess would pick a body rustc would not run.
#[test]
fn an_argument_that_settles_no_impl_still_refuses_by_name() {
    let src = format!("{TWO_IMPLS}\nfn pick<I: IntoIterator<Item = u8>>(s: &mut S, items: I) {{\n    s.extend(items);\n}}\nfn main() {{\n    let mut s = S {{ seen: Vec::new() }};\n    pick(&mut s, vec![1u8]);\n    println!(\"{{}}\", s.seen.len());\n}}\n");
    let (ok, stderr, _) = run("unsettled", &src);
    assert!(!ok, "an impl no argument names was picked:\n{stderr}");
    assert!(
        stderr.contains("do not pick one"),
        "the sentence a reader gets must still name the ambiguity:\n{stderr}"
    );
}
