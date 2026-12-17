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
