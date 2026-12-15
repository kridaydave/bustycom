//! A builtin collection type reached through the module that carries it.
//!
//! `Vec`, `Box` and `String` are builtins of this compiler rather than
//! declarations of the spliced floor, so `alloc::vec` and `alloc::boxed` ship as
//! modules with no `Vec` and no `Box` in them. A path was read by *spelling*
//! (`alloc::vec::Vec` was in a string table) and a `use` was read by module, which
//! left the shapes between them unresolvable: `use alloc::vec;` then `vec::Vec<T>`
//! in a type, and `vec::Vec::new()` in an expression, answered `E0433 could not
//! find Vec in alloc::vec` on programs rustc compiles and runs — the wall behind
//! `items/dyn_element_parameter_no_layout_refused.rs`, which wants a refusal for
//! the type and got a resolution failure for the path.
//!
//! The path is now resolved by module, the way the `use` always was: any spelling
//! that lands in `alloc::vec`, `std::vec`, `alloc::boxed`, `std::boxed`,
//! `alloc::string` or `std::string` and names the type that module carries is that
//! builtin. A crate's own module of the same name is not, and the test that says
//! so is the one that keeps this from being a match on the last segment.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-builtin-module-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Build one program with `compiler` and run it: `(stdout, stderr)`.
fn build_and_run(compiler: &Path, source: &str, name: &str) -> (String, String) {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(compiler)
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("the compiler runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(
        built.status.success(),
        "{} refused the program:\n{stderr}",
        compiler.display()
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        ran.status.success(),
        "the program exited {:?}:\n{}",
        ran.status.code(),
        String::from_utf8_lossy(&ran.stderr)
    );
    (String::from_utf8_lossy(&ran.stdout).into_owned(), stderr)
}

/// The stdout both compilers must produce from one program.
fn same_as_rustc(source: &str, name: &str) -> String {
    let (ours, _) = build_and_run(&bustc(), source, name);
    let (theirs, _) = build_and_run(Path::new("rustc"), source, name);
    assert_eq!(ours, theirs, "`{name}` printed differently than under rustc");
    ours
}

/// `Vec` in both positions, through the module and through a crate's own `use` of
/// it: `vec::Vec<T>` is the type `Vec<T>` is, and `vec::Vec::new()` is its
/// constructor.
#[test]
fn a_vector_through_the_alloc_module() {
    let out = same_as_rustc(
        r#"
extern crate alloc;
use alloc::vec;

fn count(r: &vec::Vec<u8>) -> usize {
    r.len()
}

fn main() {
    let mut v: vec::Vec<u8> = vec::Vec::new();
    v.push(7);
    println!("{} {}", count(&v), v[0]);
}
"#,
        "vec",
    );
    assert_eq!(out, "1 7\n");
}

/// The same through the absolute path, and through `std`'s copy of the module —
/// `hello`-shaped code writes all three spellings.
#[test]
fn a_vector_through_the_absolute_path_and_through_std() {
    let out = same_as_rustc(
        r#"
extern crate alloc;

fn main() {
    let mut a: alloc::vec::Vec<u8> = alloc::vec::Vec::new();
    a.push(1);
    let b: std::vec::Vec<u8> = std::vec::Vec::new();
    println!("{} {}", a[0], b.len());
}
"#,
        "paths",
    );
    assert_eq!(out, "1 0\n");
}

/// `Box` and `String`, the other two builtins, reached through their own modules:
/// `std::boxed::Box::new` and `alloc::string::String::new` are the constructors
/// the bare spellings are.
#[test]
fn box_and_string_through_their_modules() {
    let out = same_as_rustc(
        r#"
extern crate alloc;

fn main() {
    let b = std::boxed::Box::new(3u8);
    let c = alloc::boxed::Box::new(4u8);
    let s = alloc::string::String::new();
    println!("{} {} {}", *b + *c, s.len(), std::string::String::from("hi").len());
}
"#,
        "box_string",
    );
    assert_eq!(out, "7 0 2\n");
}

/// A crate's own module called `vec` is not the floor's, so its `Vec` is the type
/// the crate declared: the resolution is by the module a path walks to, not by the
/// last segment of it.
#[test]
fn a_crates_own_module_keeps_its_own_type() {
    let out = same_as_rustc(
        r#"
mod vec {
    pub struct Vec;
    impl Vec {
        pub fn new() -> Vec {
            Vec
        }
    }
}

fn main() {
    let v: vec::Vec = vec::Vec::new();
    let _ = v;
    println!("own");
}
"#,
        "own_module",
    );
    assert_eq!(out, "own\n");
}

/// The refusal the corpus row exists for stays a refusal that names the written
/// type: a parameter of a container of owning trait objects has no layout, and the
/// answer is resolution's sentence — not a resolution failure on the path, which is
/// what this row read while `vec::Vec::new()` was unanswerable.
#[test]
fn a_parameter_with_no_layout_is_refused_by_name() {
    let dir = scratch("parameter");
    std::fs::write(
        dir.join("main.rs"),
        r#"
extern crate alloc;
use alloc::vec;

pub trait E {}

fn count(r: &mut vec::IntoIter<Box<dyn E>>) -> usize {
    r.len()
}

fn main() {
    let mut it: vec::IntoIter<Box<dyn E>> = vec::Vec::new().into_iter();
    println!("{}", count(&mut it));
}
"#,
    )
    .expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(dir.join("main.rs"))
        .output()
        .expect("the compiler runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!built.status.success(), "the program is refused:\n{stderr}");
    assert!(
        stderr.contains("BUSTY002") && stderr.contains("`IntoIter<Box<dyn E>>` has no layout in this build"),
        "the refusal names the type the program wrote:\n{stderr}"
    );
    assert!(
        !stderr.contains("E0433"),
        "the path into `alloc::vec` resolves; only the layout is missing:\n{stderr}"
    );
}

/// A leading `::` names a crate in two segments, and the item its module carries is
/// what is left after them: `::alloc::vec::Vec::new()` is the vector's own
/// constructor. This path was a panic before it was an answer — the crate prefix
/// and the item were split at different points, and the slice ran past the end.
#[test]
fn a_global_path_into_the_alloc_module() {
    let out = same_as_rustc(
        r#"
extern crate alloc;

fn main() {
    let mut v: Vec<u8> = ::alloc::vec::Vec::new();
    v.push(4);
    println!("{}", v[0]);
}
"#,
        "global_path",
    );
    assert_eq!(out, "4\n");
}
