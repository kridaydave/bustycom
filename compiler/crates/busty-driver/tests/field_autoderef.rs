//! A field read through *two* reference layers, and the `filter` parameter that
//! needs it.
//!
//! rustc's field access autoderefs: it peels a layer and asks again until the type
//! declares the field. This build peeled exactly one, so `pp.b` where `pp: &&Pair`
//! was `E0609 no field `b` on type `&Pair`` — legal code refused. That gap is what
//! held `filter`'s predicate parameter down: rustc declares `FnMut(&Self::Item)`,
//! which over an `iter()` item is `&&T`, and a `&&T` parameter whose field cannot
//! be read is worse than a `&T` one — so the declaration had to keep the item.
//!
//! Both are pinned here. The first test is the autoderef at two, three and four
//! layers and through a slice's element; the second is `filter` over a borrowed
//! sequence, whose predicate reads a field through the double reference rustc
//! gives it, and whose ordinary `**x` arithmetic is `probe/filter_reference_param`.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-field-autoderef-{}-{name}", std::process::id()));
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
    assert!(built.status.success(), "{} refused the program:\n{stderr}", compiler.display());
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

/// A field is reached however many reference layers stand in front of it, and a
/// name no layer declares keeps its `E0609`.
#[test]
fn a_field_is_read_through_every_reference_layer() {
    let out = same_as_rustc(
        r#"
struct Pair { a: u8, b: u16 }
fn main() {
    let p = Pair { a: 1, b: 2 };
    let r = &p;
    let rr = &r;
    let rrr = &rr;
    println!("{} {} {}", r.a, rr.b, rrr.a);
    println!("{}", (***rrr).b);
    let pairs = vec![Pair { a: 3, b: 4 }];
    let borrow = &pairs;
    println!("{}", borrow[0].b);
}
"#,
        "layers",
    );
    assert_eq!(out, "1 2 1\n2\n4\n");
}

/// `filter`'s predicate reads a field through the `&&Item` rustc declares, and its
/// `**x` arithmetic is the same shape over a scalar item.
#[test]
fn filters_predicate_takes_the_item_through_two_references() {
    let out = same_as_rustc(
        r#"
struct Arg { required: bool, name: &'static str }
fn main() {
    let args = vec![Arg { required: true, name: "in" }, Arg { required: false, name: "out" }];
    let needful = args.iter().filter(|a| a.required).count();
    println!("{}", needful);
    let odd = vec![1, 2, 3, 4].iter().filter(|x| **x % 2 == 1).count();
    println!("{}", odd);
    let kept: Vec<&Arg> = args.iter().filter(|a| a.required).collect();
    println!("{}", kept[0].name);
}
"#,
        "filter",
    );
    assert_eq!(out, "1\n2\nin\n");
}

/// The name that no layer declares is still rustc's `E0609`, so the autoderef
/// peels for a field that exists rather than answering everything.
#[test]
fn a_missing_field_is_still_an_e0609() {
    let source = "struct Pair { a: u8 }\nfn main() {\n    let p = Pair { a: 1 };\n    let r = &p;\n    let rr = &r;\n    println!(\"{}\", rr.missing);\n}\n";
    let dir = scratch("missing");
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&dir)
        .arg(&file)
        .output()
        .expect("the compiler runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!built.status.success(), "accepted a field no layer declares:\n{stderr}");
    assert!(stderr.contains("E0609"), "the refusal is not a missing field:\n{stderr}");
}

/// A two-layer read of a **non-zero** field offset, in **parameter** position, on
/// both backends — the shape that shipped a silent wrong answer.
///
/// Every read in this file's other tests goes through a local, and
/// `filter_reference_item_deref` reads a field at offset 0: a place whose walk
/// lost its projections still prints the right bytes in both of those. In
/// parameter position at `&&T` the item's own module names the struct *only*
/// through the reference's pointee row, so a module that does not declare `%adtN`
/// emits a `getelementptr` whose stride the native encoder reads as zero — `pp.b`
/// and `pp.c` both answered `a` — while the LLVM arm's clang refused the module
/// outright. The two arms are therefore run one after the other: the text arm is
/// the loud one, and the native arm is the one that was quiet.
#[test]
fn a_parameter_reads_a_non_zero_field_through_two_layers() {
    let source = r#"
struct Trip { a: i64, b: i64, c: i64 }

fn b_of(pp: &&Trip) -> i64 { pp.b }
fn c_of(pp: &&Trip) -> i64 { pp.c }
fn explicit(pp: &&Trip) -> i64 { let p: &Trip = *pp; p.c }

fn main() {
    let t = Trip { a: 11, b: 22, c: 33 };
    let q: &Trip = &t;
    println!("{} {} {}", b_of(&q), c_of(&q), explicit(&q));
    println!("{}", b_of(&q) + c_of(&q));
}
"#;
    let expected = "22 33 33\n55\n";
    assert_eq!(same_as_rustc(source, "parameter-layers"), expected);
    assert_eq!(with_backend(source, "llvm", "parameter-layers-llvm"), expected, "the LLVM arm's module names the struct too");
    assert_eq!(with_direct_off(source, "parameter-layers-direct-off"), expected, "the text path beside the direct builder");
}

/// One program built with `BUSTY_BACKEND` set, run, and its stdout answered.
fn with_backend(source: &str, backend: &str, name: &str) -> String {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(bustc())
        .env("BUSTY_BACKEND", backend)
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("the compiler runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(built.status.success(), "the {backend} arm refused the program:\n{stderr}");
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    let _ = std::fs::remove_dir_all(&dir);
    String::from_utf8_lossy(&ran.stdout).into_owned()
}

/// The same program with the direct builder switched off, so the text path beside
/// it is measured rather than the one arm that happens to answer.
fn with_direct_off(source: &str, name: &str) -> String {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(bustc())
        .env("BUSTY_DIRECT", "off")
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("the compiler runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(built.status.success(), "the text path refused the program:\n{stderr}");
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    let _ = std::fs::remove_dir_all(&dir);
    String::from_utf8_lossy(&ran.stdout).into_owned()
}
