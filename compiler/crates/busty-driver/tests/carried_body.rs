//! A dependency's generic item, **called**: its body crosses in the side file and
//! the dependent compiles the instantiation itself.
//!
//! Every case here is a program, through `--extern`, with the dependency built the
//! way cargo builds one (`--emit=dep-info,metadata,link`). The shapes are separated
//! one per file because a refusal on line one hides every line after it:
//!
//! * a carried body prints what the library's own body computes — the acceptance,
//!   and the byte-for-byte answer rustc gives;
//! * a body this format does not spell (a tuple aggregate) is **withheld**, and a
//!   call to it is refused by name rather than compiled from half a body;
//! * a carried body instantiated at a type that **owns storage it does not return**
//!   is refused at the instantiation: this format carries no release, and a body
//!   that leaked a library's buffer would be a wrong answer where rustc runs.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("bustc-carried-{}-{name}-{nanos}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn run(args: &[&std::ffi::OsStr]) -> (Option<i32>, String, String) {
    let output = Command::new(bustc()).args(args).output().expect("bustc runs");
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// The dependency of every case below: three generic bodies this format spells, one
/// it does not, and nothing else. `make_pair` is a body **rustc accepts** and this
/// build withholds — the neighbour that proves the withholding is the format's
/// limitation and not the body's status as a program.
const DEP: &str = "\
pub fn ident<T>(value: T) -> T { value }
pub fn take<T>(a: T, b: T) -> T { let x = a; x }
pub fn keep<T>(value: T) { let _held = value; }
pub fn make_pair<T: Copy>(value: T) -> (T, T) { (value, value) }
";

/// Build the dependency and return its output directory.
fn dependency(dir: &PathBuf) -> PathBuf {
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(dir.join("dep.rs"), DEP).expect("the dependency");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "dep".as_ref(),
        "--edition=2024".as_ref(),
        "--crate-type".as_ref(),
        "lib".as_ref(),
        "--emit=dep-info,metadata,link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        dir.join("dep.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the dependency compiles:\n{stderr}");
    out
}

/// Build a binary against that dependency and run it, returning its stdout.
fn program(dir: &PathBuf, out: &PathBuf, source: &str) -> (Option<i32>, String, String) {
    std::fs::write(dir.join("app.rs"), source).expect("the program");
    let binary = dir.join("app");
    let (code, stdout, stderr) = run(&[
        "--crate-name".as_ref(),
        "app".as_ref(),
        "--edition=2024".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        "-o".as_ref(),
        binary.as_os_str(),
        "-L".as_ref(),
        format!("dependency={}", out.display()).as_ref(),
        "--extern".as_ref(),
        format!("dep={}", out.join("libdep.rlib").display()).as_ref(),
        dir.join("app.rs").as_os_str(),
    ]);
    if code != Some(0) {
        return (code, stdout, stderr);
    }
    let ran = Command::new(&binary).output().expect("the program runs");
    (ran.status.code(), String::from_utf8_lossy(&ran.stdout).into_owned(), stderr)
}

/// The side file is written beside the image, and it names the carried items and
/// the withheld one — a dependent reads this file and no other for a body.
#[test]
fn the_side_body_file_carries_what_the_image_withholds() {
    let dir = scratch("side");
    let out = dependency(&dir);
    let side = out.join("libdep.bmeta");
    assert!(side.exists(), "the side body file is written beside the image: {}", side.display());
    let text = std::fs::read_to_string(&side).expect("readable");
    assert!(text.starts_with("BUSTYBODY1\n"), "the file names its own format: {text}");
    assert!(text.contains("body\tident\t1\tparam:0"), "a carried body, with its parameter list: {text}");
    assert!(text.contains("body\ttake\t2\tparam:0"), "and one with two value parameters: {text}");
    let withheld = text
        .lines()
        .find(|line| line.starts_with("withheld\tmake_pair\t"))
        .unwrap_or_else(|| panic!("the body this format cannot spell is withheld by name: {text}"));
    assert!(withheld.contains("cannot spell"), "and by reason: {withheld}");
    // The image publishes the carried items as functions, and withholds the other.
    let image = std::fs::read_to_string(out.join("libdep.rmeta")).expect("the image");
    assert!(image.lines().any(|line| line.starts_with("fn\tident\t\t-\tparam:0")), "a carried fn is published: {image}");
    assert!(image.lines().any(|line| line.starts_with("fn\ttake\t\t-\tparam:0,param:0")), "and so is its neighbour: {image}");
    assert!(image.lines().any(|line| line == "withheld\tmake_pair\tgeneric"), "the unspelled body stays withheld: {image}");
    assert!(!image.lines().any(|line| line.starts_with("fn\tmake_pair\t")), "and is not published: {image}");
}

/// The acceptance: a program that **calls** a dependency's generic items prints what
/// rustc prints for the same program.
#[test]
fn a_program_calls_a_dependencys_generic_function() {
    let dir = scratch("call");
    let out = dependency(&dir);
    let (code, stdout, stderr) = program(
        &dir,
        &out,
        "fn main() {\n\
             println!(\"{} {}\", dep::ident(3u64), dep::take(7u64, 9u64));\n\
             dep::keep(5i32);\n\
             println!(\"{}\", dep::ident(\"hello\"));\n\
         }\n",
    );
    assert_eq!(code, Some(0), "the program builds and runs:\n{stderr}");
    assert_eq!(stdout, "3 7\nhello\n", "which is what rustc prints for it");
}

/// The neighbour: a body this format does not spell is refused **by name** at the
/// call, not compiled from part of itself.
#[test]
fn a_body_the_format_cannot_spell_is_refused_by_name() {
    let dir = scratch("withheld");
    let out = dependency(&dir);
    let (code, stdout, stderr) = program(&dir, &out, "fn main() {\n    println!(\"{:?}\", dep::make_pair(2u64));\n}\n");
    assert_ne!(code, Some(0), "the call is refused, not answered: {stdout}");
    assert!(
        stderr.contains("`dep::make_pair` is a generic function `dep` declares"),
        "the refusal names the item and the crate:\n{stderr}"
    );
}

/// A carried body instantiated at a type that owns storage the body does not return
/// is refused **at the instantiation**: this format carries no release, and the
/// alternative is a frame that leaks the library's buffer.
#[test]
fn an_instantiation_that_would_leak_is_refused() {
    let dir = scratch("leak");
    let out = dependency(&dir);
    let (code, stdout, stderr) = program(&dir, &out, "fn main() {\n    dep::keep(String::from(\"held\"));\n}\n");
    assert_ne!(code, Some(0), "the instantiation is refused, not compiled: {stdout}");
    assert!(
        stderr.contains("carried body leaves a value behind that this build cannot release"),
        "the refusal says which fact stopped it:\n{stderr}"
    );
}

/// The same item at a type that owns nothing is the case that **does** run, so the
/// refusal above is about the type and not about the item.
#[test]
fn the_same_item_at_an_inert_type_runs() {
    let dir = scratch("inert");
    let out = dependency(&dir);
    let (code, stdout, stderr) = program(&dir, &out, "fn main() {\n    dep::keep(5u64);\n    println!(\"kept\");\n}\n");
    assert_eq!(code, Some(0), "it builds and runs:\n{stderr}");
    assert_eq!(stdout, "kept\n");
}

/// The side file is read **when an instantiation needs it**, and not before: a
/// dependent that never calls a generic item of the dependency compiles with that
/// dependency's body file replaced by garbage, which is the instrument — a read that
/// happened would have to notice.
///
/// This is the representation's whole reason. An image is read by every dependent
/// that links the crate; a body may not be, or a crate's generic code would be paid
/// for in the peak of every program that links it.
#[test]
fn the_side_file_is_read_only_when_an_instantiation_needs_it() {
    let dir = scratch("lazy");
    let out = dependency(&dir);
    let side = out.join("libdep.bmeta");
    assert!(side.exists(), "the dependency wrote one");
    std::fs::write(&side, "not a body file at all\n").expect("overwrite the side file");

    // A program that calls nothing generic: the dependency's body file is never opened.
    let (code, stdout, stderr) = program(&dir, &out, "fn main() {\n    println!(\"concrete\");\n}\n");
    assert_eq!(code, Some(0), "a dependent that calls no generic item does not read the file:\n{stderr}");
    assert_eq!(stdout, "concrete\n");

    // The same tree, one call later: the file is opened, and an unreadable one is a
    // refusal by name rather than a body compiled from nothing.
    let (code, stdout, stderr) = program(&dir, &out, "fn main() {\n    println!(\"{}\", dep::ident(3u64));\n}\n");
    assert_ne!(code, Some(0), "the call needs the file and says so: {stdout}");
    assert!(
        stderr.contains("carries no body for it"),
        "the refusal names the item and the file that did not carry it:\n{stderr}"
    );
}
