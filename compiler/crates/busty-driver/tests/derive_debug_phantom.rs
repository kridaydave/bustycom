//! A `#[derive(Debug)]` payload's `PhantomData` argument: refused by name when the
//! source cannot spell it, never an ICE.
//!
//! `PhantomData<T>`'s `{:?}` writes `PhantomData<` + `T`'s `type_name` + `>`, and
//! this build can spell that text from the source for a number, a reference, a
//! slice, an array of literal length, a tuple or a pointer only. A named argument
//! (`PhantomData<Foo>`) carries the crate or module path rustc qualifies it with,
//! which only resolution knows, so the derive refuses it.
//!
//! The refusal is checked on the struct path by `debug_check`, which walks every
//! field before the printer does. The enum path's guard is `binds_through_ref`, and
//! that predicate accepts any application type — so a variant payload of
//! `PhantomData<Foo>` reached the printer with the name still unknown and the
//! printer *asserted* the check had run. It had not: the compiler exited 101 with
//! `panicked at derive.rs: "debug_check refused the name"` on
//!
//! ```text
//! enum E { A(PhantomData<Foo>) }
//! ```
//!
//! and on `A(Option<PhantomData<Foo>>)`, which is the same arm one container down.
//! Both now answer the struct path's own `BUSTY002`. The `PhantomData<&[u8]>`
//! payload below is the control: it printed before and still prints, so the guard
//! did not become a blanket refusal of `PhantomData` payloads.
//!
//! The refusal names which of the two reasons applies, because they prescribe
//! different work: a named type's path is resolution's, and a type parameter's
//! text does not exist until an instantiation picks it (`P<u8>` and `P<u64>` print
//! two different `PhantomData<..>` from one declaration). clap_builder's four
//! walls are the second shape.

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

/// The two payload shapes that reached the printer with the name unknown. Each is
/// a refusal with the struct path's message — and the exit status is rustc's
/// compilation error, not the 101 an internal error gets.
#[test]
fn a_phantom_argument_only_resolution_can_name_is_refused_not_an_ice() {
    const SHAPES: [(&str, &str); 2] = [
        ("a bare", "enum E { A(PhantomData<Foo>) }"),
        ("one container down", "enum E { A(Option<PhantomData<Foo>>) }"),
    ];
    for (shape, declaration) in SHAPES {
        let source = format!(
            "use core::marker::PhantomData;\nstruct Foo;\n#[derive(Debug)]\n{declaration}\nfn main() {{}}\n"
        );
        let (status, stdout, _, stderr) = compile(&source, &shape.replace(' ', "-"));
        assert_eq!(
            status,
            Some(1),
            "{shape}: a payload the source cannot spell is a refusal, not an ICE, and not a panic: \
             status {status:?} stdout {stdout:?} stderr {stderr}"
        );
        assert!(!stderr.contains("panicked at"), "{shape}: the compiler panicked:\n{stderr}");
        assert!(stderr.contains("BUSTY002"), "{shape}: the refusal carries its code:\n{stderr}");
        // The message quotes the field's type the way `describe` spells it: one
        // pair of backticks around the source's own text. Building the phrase that
        // way is what keeps it from carrying a backtick inside the quoted type.
        let named = format!("with a field of type `{}`", phantom_field(declaration));
        assert!(
            stderr.contains(&named),
            "{shape}: the refusal names the payload's own type as {named}:\n{stderr}"
        );
    }
}

/// The two reasons an argument's text can be missing, which are two different
/// units of work. A named type's text is `resolution`'s — the defining crate and
/// module path rustc prints (`core::option::Option<u8>`) — and the refusal says so.
/// A type parameter's text is nobody's until the parameter is instantiated:
/// rustc answers `P::<u8>`'s field with `PhantomData<u8>` and `P::<u64>`'s with
/// `PhantomData<u64>` from the same declaration, so a refusal that called the
/// parameter a path resolution could name would send the reader to the wrong fix.
/// clap_builder's four `#[derive(Debug)]` walls are all this shape.
#[test]
fn a_type_parameter_argument_is_refused_as_a_parameter_not_as_a_path() {
    const SHAPES: [(&str, &str); 2] = [
        // These names key the scratch directory the helper stages, and the names
        // the named-type test above uses are its own: two tests in one process
        // share a pid, so a repeated name hands one test the other's output when
        // the file runs at CI's default parallelism.
        ("a parameter", "PhantomData<T>"),
        ("a parameter behind a reference", "PhantomData<&'static T>"),
    ];
    for (shape, field) in SHAPES {
        // The instantiation is written as a typed `let`, not a turbofish: the
        // shape under test is the derive's text, and a construction this build
        // refuses for its own reason would make the assertion pass vacuously.
        let source = format!(
            "use core::marker::PhantomData;\n#[derive(Debug)]\nstruct P<T>({field});\nfn main() {{ let a: P<u8> = P(PhantomData); println!(\"{{:?}}\", a); }}\n"
        );
        let (status, stdout, _, stderr) = compile(&source, &shape.replace(' ', "-"));
        assert_eq!(
            status,
            Some(1),
            "{shape}: a parameter argument is a refusal: status {status:?} stdout {stdout:?} stderr {stderr}"
        );
        assert!(!stderr.contains("panicked at"), "{shape}: the compiler panicked:\n{stderr}");
        assert!(stderr.contains("BUSTY002"), "{shape}: the refusal carries its code:\n{stderr}");
        assert!(
            stderr.contains("`T` is a type parameter"),
            "{shape}: the refusal names the parameter as one:\n{stderr}"
        );
        assert!(
            !stderr.contains("only resolution knows"),
            "{shape}: a parameter is not a path resolution holds, so the sentence may not claim one:\n{stderr}"
        );
    }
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
