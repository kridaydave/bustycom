//! A `#[derive(Debug)]` payload's `PhantomData` argument, printed as rustc prints
//! it.
//!
//! `PhantomData<T>`'s `{:?}` is `PhantomData<` + `T`'s `type_name` + `>`, and the
//! name is the *instantiation's*: `struct P<T>(PhantomData<T>)` prints
//! `PhantomData<u8>` for `P<u8>` and `PhantomData<u64>` for `P<u64>`. So the
//! derived printer calls `core::any::type_name` and the text is computed where the
//! type is settled. Three things are checked here and each one has failed before:
//!
//! * two instantiations of one declaration print two different texts (the answer
//!   is *not* the parameter's own spelling, which is what a derive that read the
//!   source printed — the silent wrong output this facility exists to prevent);
//! * a named argument prints the crate-qualified path rustc prints
//!   (`probe::Foo`), which used to be a refusal because only resolution knows it;
//! * a shape the backend cannot spell exactly — a trait object — is still a
//!   refusal with a `BUSTY` code, never a plausible-looking wrong name.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// Compile one program out of tree; answer (exit status, stdout, stderr) of the
/// compile, and of the program the compile wrote.
fn compile(source: &str, name: &str) -> (Option<i32>, String, Option<i32>, String) {
    let dir = std::env::temp_dir().join(format!("bustc-debug-phantom-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let compiled = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .args(["--out-dir"])
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&compiled.stderr).into_owned();
    let stdout = String::from_utf8_lossy(&compiled.stdout).into_owned();
    if compiled.status.code() != Some(0) {
        return (compiled.status.code(), stdout, None, stderr);
    }
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    (
        compiled.status.code(),
        stdout,
        ran.status.code(),
        String::from_utf8_lossy(&ran.stdout).into_owned(),
    )
}

/// The `PhantomData<…>` application a shape's declaration spells. The refusal
/// names the innermost field type its walk reaches, which is this application in
/// both shapes — the bare payload is it, and behind `Option` the walk steps inside
/// and refuses on it there. Reading it out of the declaration keeps the expected
/// text the source's own spelling instead of a copy of it.
fn phantom_field(declaration: &str) -> &str {
    let start = declaration.find("PhantomData<").expect("the shape spells a `PhantomData` argument");
    let mut depth = 0usize;
    for (offset, character) in declaration[start..].char_indices() {
        match character {
            '<' => depth += 1,
            '>' => {
                depth -= 1;
                if depth == 0 {
                    return &declaration[start..start + offset + 1];
                }
            }
            _ => {}
        }
    }
    panic!("the shape's `PhantomData` application closes: {declaration}");
}

/// The case the whole facility exists for: a `PhantomData` of a *type parameter*,
/// at two instantiations. The two texts are rustc's, and they differ.
#[test]
fn a_phantom_argument_that_is_a_parameter_prints_the_instantiation() {
    let source = "\
use core::marker::PhantomData;
#[derive(Debug)]
struct P<T>(PhantomData<T>);
fn main() {
    let a: P<u8> = P(PhantomData);
    let b: P<u64> = P(PhantomData);
    println!(\"{:?} {:?}\", a, b);
}
";
    let (status, _, ran, stdout) = compile(source, "param");
    assert_eq!(status, Some(0), "a `PhantomData` of a parameter is printed: {status:?}");
    assert_eq!(ran, Some(0), "and the program runs");
    assert_eq!(stdout.trim_end(), "P(PhantomData<u8>) P(PhantomData<u64>)", "rustc's two texts");
}

/// A named argument carries the crate and module path rustc qualifies it with. The
/// two shapes below reach the printer by two different walks — a struct checks
/// every field first, the enum path's guard is `binds_through_ref` — and both used
/// to be refusals with the struct path's message.
#[test]
fn a_phantom_argument_that_is_a_named_type_prints_its_path() {
    let cases = [
        (
            "struct",
            "struct S { data: PhantomData<Foo>, tag: u8 }\nfn main() {\n    println!(\"{:?}\", S { data: PhantomData, tag: 1 });\n}\n",
            "S { data: PhantomData<probe::Foo>, tag: 1 }",
        ),
        (
            "enum",
            "enum E { A(PhantomData<Foo>) }\nfn main() {\n    println!(\"{:?}\", E::A(PhantomData));\n}\n",
            "A(PhantomData<probe::Foo>)",
        ),
    ];
    for (shape, body, expected) in cases {
        let source = format!("use core::marker::PhantomData;\nstruct Foo;\n#[derive(Debug)]\n{body}");
        let (status, stdout, ran, printed) = compile(&source, shape);
        assert_eq!(status, Some(0), "{shape}: accepted: {stdout}");
        assert_eq!(ran, Some(0), "{shape}: runs");
        assert_eq!(printed.trim_end(), expected, "{shape}: rustc's path");
    }
}

/// A shape whose rustc name this build cannot spell — a trait object — is refused
/// by class, with a code, rather than printed as a plausible-looking wrong name.
#[test]
fn a_phantom_argument_no_build_can_spell_is_refused_not_guessed() {
    let source = "\
use core::marker::PhantomData;
#[derive(Debug)]
struct S(PhantomData<&'static dyn core::fmt::Debug>);
fn main() {}
";
    let (status, stdout, _, stderr) = compile(source, "dyn-object");
    assert_eq!(status, Some(1), "a trait object is a refusal: status {status:?} stdout {stdout:?} stderr {stderr}");
    assert!(!stderr.contains("panicked at"), "the compiler panicked:\n{stderr}");
    assert!(stderr.contains("BUSTY002"), "the refusal carries its code:\n{stderr}");
    assert!(stderr.contains("a trait object"), "the refusal names the class:\n{stderr}");
}

/// The control: an argument the source spells is the text rustc's `type_name`
/// produces, so the derive writes it, and the program prints what rustc prints.
#[test]
fn a_phantom_argument_the_source_spells_still_prints() {
    let source = "\
use core::marker::PhantomData;
#[derive(Debug)]
enum E { A(PhantomData<&'static [u8]>), B(u8) }
fn main() {
    println!(\"{:?} {:?}\", E::A(PhantomData), E::B(7));
}
";
    let (status, _, ran, stdout) = compile(source, "spellable");
    assert_eq!(status, Some(0), "a spellable argument is accepted: {status:?}");
    assert_eq!(ran, Some(0), "and the program runs");
    assert_eq!(stdout.trim_end(), "A(PhantomData<&[u8]>) B(7)", "rustc's own text");
}
