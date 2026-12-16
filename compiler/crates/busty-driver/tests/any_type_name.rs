//! `core::any::type_name`: rustc's own spelling, per instantiation.
//!
//! The text is what `PhantomData<T>`'s derived `{:?}` writes, and it is the
//! *instantiation's* name rather than the declaration's: one `fn tn<T>()` prints
//! two different strings for `u8` and `u64`. Every expectation below is rustc
//! 1.99's bytes for the same program compiled with rustc, so this file is the
//! renderer's differential: a primitive is its own name, a lifetime is elided
//! (`&[u8]`), a tuple is `(u8, u16)`, and a named type carries the crate and
//! module path resolution gave it (`core::option::Option<u8>`, `probe::Foo`,
//! `probe::inner::Deep`).
//!
//! A shape whose name this build cannot spell exactly — a closure, a function
//! item, a trait object — is refused by class instead. A name that read plausibly
//! and differed from rustc's is the one outcome this facility must not produce,
//! which is why the refusal exists rather than a best-effort spelling.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// Compile one program out of tree and answer (compile status, program status,
/// program stdout).
fn run(source: &str, name: &str) -> (Option<i32>, Option<i32>, String) {
    let dir = std::env::temp_dir().join(format!("bustc-type-name-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let compiled = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    assert_eq!(
        compiled.status.code(),
        Some(0),
        "the program compiles: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    (
        compiled.status.code(),
        ran.status.code(),
        String::from_utf8_lossy(&ran.stdout).into_owned(),
    )
}

/// One generic function, two instantiations, two texts: the argument is the whole
/// of the answer and the declaration holds neither.
#[test]
fn one_declaration_prints_two_names() {
    let source = "\
fn tn<T>() -> &'static str {
    core::any::type_name::<T>()
}
fn main() {
    println!(\"{} {}\", tn::<u8>(), tn::<u64>());
}
";
    let (_, ran, stdout) = run(source, "generic");
    assert_eq!(ran, Some(0));
    assert_eq!(stdout.trim_end(), "u8 u64");
}

/// The shapes rustc spells differently from the source's own text: an elided
/// lifetime, rustc's comma in a tuple, a named type's crate and module path, a
/// prelude type's real crate (`alloc::vec::Vec`, not `std::vec::Vec`).
#[test]
fn the_spelling_is_rustc_spelling() {
    let source = "\
struct Foo;
mod inner {
    pub struct Deep;
}
fn main() {
    println!(\"{}\", core::any::type_name::<u8>());
    println!(\"{}\", core::any::type_name::<i128>());
    println!(\"{}\", core::any::type_name::<f32>());
    println!(\"{}\", core::any::type_name::<bool>());
    println!(\"{}\", core::any::type_name::<char>());
    println!(\"{}\", core::any::type_name::<str>());
    println!(\"{}\", core::any::type_name::<()>());
    println!(\"{}\", core::any::type_name::<&u8>());
    println!(\"{}\", core::any::type_name::<&mut u8>());
    println!(\"{}\", core::any::type_name::<&str>());
    println!(\"{}\", core::any::type_name::<&[u8]>());
    println!(\"{}\", core::any::type_name::<[u8; 4]>());
    println!(\"{}\", core::any::type_name::<(u8, u16)>());
    println!(\"{}\", core::any::type_name::<*const u8>());
    println!(\"{}\", core::any::type_name::<Option<u8>>());
    println!(\"{}\", core::any::type_name::<Vec<u8>>());
    println!(\"{}\", core::any::type_name::<String>());
    println!(\"{}\", core::any::type_name::<Box<u8>>());
    println!(\"{}\", core::any::type_name::<core::marker::PhantomData<u8>>());
    println!(\"{}\", core::any::type_name::<Foo>());
    println!(\"{}\", core::any::type_name::<inner::Deep>());
    println!(\"{}\", core::any::type_name::<&Vec<String>>());
    println!(\"{}\", core::any::type_name::<[Foo; 2]>());
    println!(\"{}\", core::any::type_name::<Option<String>>());
}
";
    let written = "\
u8
i128
f32
bool
char
str
()
&u8
&mut u8
&str
&[u8]
[u8; 4]
(u8, u16)
*const u8
core::option::Option<u8>
alloc::vec::Vec<u8>
alloc::string::String
alloc::boxed::Box<u8>
core::marker::PhantomData<u8>
probe::Foo
probe::inner::Deep
&alloc::vec::Vec<alloc::string::String>
[probe::Foo; 2]
core::option::Option<alloc::string::String>
";
    let (_, ran, stdout) = run(source, "shapes");
    assert_eq!(ran, Some(0));
    assert_eq!(stdout, written, "rustc 1.99's own text for each row");
}

/// A function pointer keeps its arrow only when it has a return type rustc writes,
/// and an unsafe one keeps its word: both are part of the name.
#[test]
fn a_function_pointer_is_its_signature() {
    let source = "\
fn main() {
    println!(\"{}\", core::any::type_name::<fn(u8) -> u64>());
    println!(\"{}\", core::any::type_name::<fn(u8)>());
}
";
    let (_, ran, stdout) = run(source, "fn-ptr");
    assert_eq!(ran, Some(0));
    assert_eq!(stdout.trim_end(), "fn(u8) -> u64\nfn(u8)");
}
