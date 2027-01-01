//! Cargo's plumbing, at the process boundary: `--extern`, an `.rlib`, a
//! `--test` build.
//!
//! These are the invocations cargo makes when a crate has a dependency or a test
//! target, run the way cargo runs them: the dependency first as a library with
//! `--emit=metadata,link`, then the dependent with the artifact handed back as
//! `--extern`. A test build is the third: `--test` and nothing else, which is
//! what makes the compiler, not the crate, write `main`.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    // A directory of this *invocation's* own. The process id alone is not unique: CI
    // runs this binary in more than one container at once, each with pid 1-shaped
    // numbering and a shared `/tmp`, so two lanes computed the same path and the
    // second's `remove_dir_all` took the first's archive away mid-build — the failure
    // was `cannot find <scratch>/lib/libdep.rlib` in a test that passes on its own.
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("bustc-cargo-{}-{name}-{nanos}", std::process::id()));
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

/// A dependency compiled by this compiler, and a binary that calls into it.
#[test]
fn a_crate_calls_a_function_of_an_rlib_it_compiled() {
    let dir = scratch("rlib");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(
        dir.join("dep.rs"),
        "pub struct Point { pub x: i64, pub y: i64 }\n\
         pub fn add(a: i64, b: i64) -> i64 { a + b }\n\
         pub fn origin() -> Point { Point { x: 3, y: 4 } }\n\
         pub fn sum(p: Point) -> i64 { p.x + p.y }\n\
         pub fn greet() -> &'static str { \"from dep\" }\n",
    )
    .expect("the dependency");
    let dep_rlib = out.join("libdep.rlib");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "dep".as_ref(),
        "--edition=2024".as_ref(),
        "--crate-type".as_ref(),
        "lib".as_ref(),
        // The order and the set cargo passes for a dependency.
        "--emit=dep-info,metadata,link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        dir.join("dep.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the dependency compiles:\n{stderr}");
    assert!(dep_rlib.exists(), "the rlib cargo hands back is written: {}", dep_rlib.display());
    assert!(out.join("libdep.rmeta").exists(), "and the image beside it");

    std::fs::write(
        dir.join("app.rs"),
        "fn main() {\n\
             let p = dep::origin();\n\
             println!(\"{}\", dep::add(2, 3));\n\
             println!(\"{}\", dep::sum(p));\n\
             println!(\"{}\", dep::greet());\n\
         }\n",
    )
    .expect("the dependent");
    let extern_arg = format!("dep={}", dep_rlib.display());
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "app".as_ref(),
        "--edition=2024".as_ref(),
        "--emit=dep-info,metadata,link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        "--extern".as_ref(),
        extern_arg.as_ref(),
        dir.join("app.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the dependent compiles against the rlib:\n{stderr}");
    let output = Command::new(out.join("app")).output().expect("the program runs");
    assert!(output.status.success(), "the program exits 0");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "5\n7\nfrom dep\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A `.rmeta` this compiler did not write is refused by name: reading rustc's
/// image is a different job, and compiling against nothing would be worse.
#[test]
fn a_dependency_image_in_rustcs_format_is_refused_by_name() {
    let dir = scratch("foreign");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(out.join("libx.rmeta"), b"rustc 1.99.0 metadata").expect("a foreign image");
    std::fs::write(dir.join("libx.rlib"), b"!<arch>\n").expect("a foreign archive");
    std::fs::write(dir.join("app.rs"), "fn main() { println!(\"{}\", x::f()); }\n").expect("the crate");
    let extern_arg = format!("x={}", out.join("libx.rlib").display());
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "app".as_ref(),
        "--edition=2024".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        "--extern".as_ref(),
        extern_arg.as_ref(),
        dir.join("app.rs").as_os_str(),
    ]);
    assert_ne!(code, Some(0), "the build stops");
    assert!(stderr.contains("rustc's metadata format"), "the refusal names the format:\n{stderr}");
    assert!(stderr.contains("libx.rlib"), "and the artifact it was handed:\n{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `--test`: the compiler writes the `main`, runs every `#[test]` in the tree
/// (modules included), and the binary reports libtest's own summary line.
#[test]
fn a_test_build_runs_every_test_in_the_tree() {
    let dir = scratch("test");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(
        dir.join("tt.rs"),
        "pub fn add(a: i64, b: i64) -> i64 { a + b }\n\
         #[cfg(test)]\n\
         mod tests {\n\
             #[test]\n\
             fn adds() { assert_eq!(super::add(1, 2), 3); }\n\
             mod deeper {\n\
                 #[test]\n\
                 fn compares() { assert!(1 < 2); }\n\
             }\n\
         }\n",
    )
    .expect("the crate");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "tt".as_ref(),
        "--edition=2024".as_ref(),
        "--test".as_ref(),
        "--emit=dep-info,link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        dir.join("tt.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the test build compiles:\n{stderr}");
    let binary = out.join("tt");
    assert!(binary.exists(), "the test binary is written: {}", binary.display());
    let output = Command::new(&binary).output().expect("the test binary runs");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "every test passes:\n{stdout}");
    assert!(stdout.contains("running 2 tests"), "the harness reports its own count:\n{stdout}");
    assert!(stdout.contains("test adds ... ok"), "a root module's test runs:\n{stdout}");
    assert!(stdout.contains("test compares ... ok"), "a nested module's test runs:\n{stdout}");
    assert!(stdout.contains("test result: ok. 2 passed; 0 failed"), "libtest's summary line:\n{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A failing test must not report success: the process exits non-zero, which is
/// what `cargo test` reads.
#[test]
fn a_failing_test_exits_non_zero() {
    let dir = scratch("failing");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(
        dir.join("tf.rs"),
        "#[test]\nfn wrong() { assert_eq!(1, 2); }\n",
    )
    .expect("the crate");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "tf".as_ref(),
        "--edition=2024".as_ref(),
        "--test".as_ref(),
        "--emit=link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        dir.join("tf.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the crate compiles; the test fails at run time:\n{stderr}");
    let output = Command::new(out.join("tf")).output().expect("the test binary runs");
    assert!(!output.status.success(), "a failed assertion is a failed test binary");
    let _ = std::fs::remove_dir_all(&dir);
}
/// A binary's own `main` is not the test build's entry point: rustc replaces it
/// with the harness, and so does this.
#[test]
fn a_test_build_of_a_binary_replaces_its_main() {
    let dir = scratch("bin-test");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(
        dir.join("bt.rs"),
        "fn double(x: i64) -> i64 { x * 2 }\n\
         fn main() { println!(\"{}\", double(2)); }\n\
         #[cfg(test)]\n\
         mod tests {\n\
             #[test]\n\
             fn doubles() { assert_eq!(super::double(3), 6); }\n\
         }\n",
    )
    .expect("the crate");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "bt".as_ref(),
        "--edition=2024".as_ref(),
        "--test".as_ref(),
        "--emit=link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        dir.join("bt.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the binary's test build compiles:\n{stderr}");
    let output = Command::new(out.join("bt")).output().expect("the test binary runs");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "the test passes:\n{stdout}");
    assert!(stdout.contains("test result: ok. 1 passed"), "the harness is the entry point:\n{stdout}");
    assert!(!stdout.contains("4"), "the crate's own main did not run:\n{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}
/// A field whose type is an array or a path into a submodule: both contain the
/// separators a field record used to split on, and both must survive the image.
#[test]
fn a_struct_field_of_an_array_or_a_nested_type_round_trips() {
    let dir = scratch("field-types");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(
        dir.join("dep.rs"),
        "pub mod geo {\n    pub struct Point { pub v: i64 }\n}\n\
         pub struct Holder { pub xs: [i64; 4], pub p: geo::Point }\n\
         pub fn make() -> Holder { Holder { xs: [1, 2, 3, 4], p: geo::Point { v: 9 } } }\n",
    )
    .expect("the dependency");
    let dep_rlib = out.join("libdep.rlib");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "dep".as_ref(),
        "--edition=2024".as_ref(),
        "--crate-type".as_ref(),
        "lib".as_ref(),
        "--emit=metadata,link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        dir.join("dep.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the dependency compiles:\n{stderr}");
    std::fs::write(
        dir.join("app.rs"),
        "fn main() {\n    let h = dep::make();\n    println!(\"{}\", h.xs[2]);\n    println!(\"{}\", h.p.v);\n}\n",
    )
    .expect("the dependent");
    let extern_arg = format!("dep={}", dep_rlib.display());
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "app".as_ref(),
        "--edition=2024".as_ref(),
        "--emit=link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        "--extern".as_ref(),
        extern_arg.as_ref(),
        dir.join("app.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "an array field and a nested-type field cross the image:\n{stderr}");
    let output = Command::new(out.join("app")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "3\n9\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A `pub fn` inside a private module is not part of the dependency's surface.
#[test]
fn a_function_in_a_private_module_is_not_published() {
    let dir = scratch("private-module");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(
        dir.join("dep.rs"),
        "mod hidden {\n    pub fn secret() -> i64 { 7 }\n}\n",
    )
    .expect("the dependency");
    let dep_rlib = out.join("libdep.rlib");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "dep".as_ref(),
        "--edition=2024".as_ref(),
        "--crate-type".as_ref(),
        "lib".as_ref(),
        "--emit=metadata,link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        dir.join("dep.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the dependency compiles:\n{stderr}");
    std::fs::write(dir.join("app.rs"), "fn main() { println!(\"{}\", dep::hidden::secret()); }\n")
        .expect("the dependent");
    let extern_arg = format!("dep={}", dep_rlib.display());
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "app".as_ref(),
        "--edition=2024".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        "--extern".as_ref(),
        extern_arg.as_ref(),
        dir.join("app.rs").as_os_str(),
    ]);
    assert_ne!(code, Some(0), "a private module's function is not reachable:\n{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A `#[test]` a macro writes is a test: the harness runs it, and a failure in it
/// fails the run.
#[test]
fn a_macro_generated_test_runs() {
    let dir = scratch("macro-test");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(
        dir.join("mt.rs"),
        "macro_rules! make_test {\n    () => {\n        #[test]\n        fn generated() { assert_eq!(1, 2); }\n    };\n}\n\
         make_test!();\n",
    )
    .expect("the crate");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "mt".as_ref(),
        "--edition=2024".as_ref(),
        "--test".as_ref(),
        "--emit=link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        dir.join("mt.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the crate compiles:\n{stderr}");
    let output = Command::new(out.join("mt")).output().expect("the test binary runs");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("test generated ..."), "the generated test ran:\n{stdout}");
    assert!(!output.status.success(), "its failing assertion failed the run:\n{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// An `#[ignore]`d test is reported and not run.
#[test]
fn an_ignored_test_is_not_run() {
    let dir = scratch("ignored");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(
        dir.join("ig.rs"),
        "#[test]\nfn passes() { assert!(true); }\n#[test]\n#[ignore]\nfn skipped() { assert!(false); }\n",
    )
    .expect("the crate");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "ig".as_ref(),
        "--edition=2024".as_ref(),
        "--test".as_ref(),
        "--emit=link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        dir.join("ig.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the crate compiles:\n{stderr}");
    let output = Command::new(out.join("ig")).output().expect("the test binary runs");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "the ignored test's assertion never ran:\n{stdout}");
    assert!(stdout.contains("test skipped ... ignored"), "it is reported as ignored:\n{stdout}");
    assert!(stdout.contains("1 passed; 0 failed; 1 ignored"), "and counted in the summary:\n{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A three-crate graph: `app` depends on `mid`, which depends on `leaf`. Cargo
/// passes only `mid` as `--extern`; `leaf` reaches the link line through `mid`'s
/// image.
#[test]
fn a_transitive_dependency_reaches_the_link_line() {
    let dir = scratch("transitive");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(dir.join("leaf.rs"), "pub fn leaf() -> i64 { 11 }\n").expect("the leaf");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "leaf".as_ref(),
        "--edition=2024".as_ref(),
        "--crate-type".as_ref(),
        "lib".as_ref(),
        "--emit=metadata,link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        dir.join("leaf.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the leaf compiles:\n{stderr}");
    std::fs::write(dir.join("mid.rs"), "pub fn mid() -> i64 { leaf::leaf() + 1 }\n").expect("the middle");
    // Cargo hands a *library* target its dependency's `.rmeta`, not the archive;
    // that shape is what the link records have to survive.
    let leaf_extern = format!("leaf={}", out.join("libleaf.rmeta").display());
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "mid".as_ref(),
        "--edition=2024".as_ref(),
        "--crate-type".as_ref(),
        "lib".as_ref(),
        "--emit=metadata,link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        "--extern".as_ref(),
        leaf_extern.as_ref(),
        dir.join("mid.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the middle crate compiles:\n{stderr}");
    std::fs::write(dir.join("app.rs"), "fn main() { println!(\"{}\", mid::mid()); }\n").expect("the app");
    let mid_extern = format!("mid={}", out.join("libmid.rlib").display());
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "app".as_ref(),
        "--edition=2024".as_ref(),
        "--emit=link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        "-L".as_ref(),
        format!("dependency={}", out.display()).as_ref(),
        "--extern".as_ref(),
        mid_extern.as_ref(),
        dir.join("app.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the app links without being handed the leaf:\n{stderr}");
    let output = Command::new(out.join("app")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "12\n");
    let _ = std::fs::remove_dir_all(&dir);
}
/// A three-crate graph whose middle signature names a type the leaf declares:
/// `app` is handed only `mid`, so the leaf image has to travel through the link
/// records for the dependent to spell `leaf::Leaf`.
#[test]
fn a_type_of_a_transitive_dependency_crosses_the_image() {
    let dir = scratch("transitive-type");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(
        dir.join("leaf.rs"),
        "pub struct Leaf { pub value: i64 }\n\npub fn make() -> Leaf { Leaf { value: 41 } }\n",
    )
    .expect("the leaf");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "leaf".as_ref(),
        "--edition=2024".as_ref(),
        "--crate-type".as_ref(),
        "lib".as_ref(),
        "--emit=metadata,link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        dir.join("leaf.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the leaf compiles:\n{stderr}");
    std::fs::write(
        dir.join("mid.rs"),
        "pub fn get() -> leaf::Leaf { leaf::make() }\n",
    )
    .expect("the middle");
    let leaf_extern = format!("leaf={}", out.join("libleaf.rlib").display());
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "mid".as_ref(),
        "--edition=2024".as_ref(),
        "--crate-type".as_ref(),
        "lib".as_ref(),
        "--emit=metadata,link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        "--extern".as_ref(),
        leaf_extern.as_ref(),
        dir.join("mid.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the middle compiles:\n{stderr}");
    std::fs::write(
        dir.join("app.rs"),
        "fn main() { println!(\"{}\", mid::get().value); }\n",
    )
    .expect("the app");
    let mid_extern = format!("mid={}", out.join("libmid.rlib").display());
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "app".as_ref(),
        "--edition=2024".as_ref(),
        "--emit=link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        "-L".as_ref(),
        format!("dependency={}", out.display()).as_ref(),
        "--extern".as_ref(),
        mid_extern.as_ref(),
        dir.join("app.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the app compiles without being handed the leaf:\n{stderr}");
    let output = Command::new(out.join("app")).output().expect("the test binary runs");
    assert!(output.status.success(), "the app exits cleanly");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "41\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A dependency's image spells `core::slice::Iter`, and the dependent never names
/// the slice module: the floor's slice surface still has to carry the record's
/// answer type.
#[test]
fn a_slice_iter_answer_crosses_an_image_the_dependent_never_names() {
    let dir = scratch("slice-iter-answer");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(
        dir.join("dep.rs"),
        "pub struct Parser;\n\nimpl Parser {\n    pub fn new() -> Parser { Parser }\n    pub fn iter<'a>(&'a self, xs: &'a [i64]) -> std::slice::Iter<'a, i64> { xs.iter() }\n    pub fn count(&self, xs: &[i64]) -> i64 { self.iter(xs).len() as i64 }\n}\n",
    )
    .expect("the dependency");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "dep".as_ref(),
        "--edition=2024".as_ref(),
        "--crate-type".as_ref(),
        "lib".as_ref(),
        "--emit=metadata,link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        dir.join("dep.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the dependency compiles:\n{stderr}");
    std::fs::write(
        dir.join("app.rs"),
        "fn main() { let v: Vec<i64> = vec![1, 2, 3]; let parser = dep::Parser::new(); println!(\"{}\", parser.count(&v)); }\n",
    )
    .expect("the app");
    let dep_extern = format!("dep={}", out.join("libdep.rlib").display());
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "app".as_ref(),
        "--edition=2024".as_ref(),
        "--emit=link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        "--extern".as_ref(),
        dep_extern.as_ref(),
        dir.join("app.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the app compiles without naming the slice module:\n{stderr}");
    let output = Command::new(out.join("app")).output().expect("the app runs");
    assert!(output.status.success(), "the app exits cleanly");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "3\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A dependency whose image names `slice::Iter` splices the slice surface into a
/// dependent that never asks for it. A borrowed `Vec<T>` handed to a boxed
/// iterator must still take this build's materialised sequence lowering, not the
/// shipped slice iterator the spliced surface now makes an unconstrained `.iter()`
/// answer.
#[test]
fn a_boxed_borrowed_vec_iter_is_not_the_spliced_slice_iter() {
    let dir = scratch("boxed-slice-iter");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(
        dir.join("dep.rs"),
        "pub struct Parser;\n\nimpl Parser {\n    pub fn new() -> Parser { Parser }\n    pub fn iter<'a>(&'a self, xs: &'a [i64]) -> std::slice::Iter<'a, i64> { xs.iter() }\n    pub fn count(&self, xs: &[i64]) -> i64 { self.iter(xs).len() as i64 }\n}\n",
    )
    .expect("the dependency");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "dep".as_ref(),
        "--edition=2024".as_ref(),
        "--crate-type".as_ref(),
        "lib".as_ref(),
        "--emit=metadata,link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        dir.join("dep.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the dependency compiles:\n{stderr}");
    std::fs::write(
        dir.join("app.rs"),
        "fn borrowed(v: &Vec<i64>) -> Box<dyn Iterator<Item = &i64> + '_> { Box::new(v.iter()) }\n\nfn main() {\n    let _ = dep::Parser::new();\n    let v: Vec<i64> = vec![1, 2, 3];\n    let mut sum = 0i64;\n    for x in borrowed(&v) { sum += *x; }\n    println!(\"{sum}\");\n}\n",
    )
    .expect("the app");
    let dep_extern = format!("dep={}", out.join("libdep.rlib").display());
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "app".as_ref(),
        "--edition=2024".as_ref(),
        "--emit=link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        "--extern".as_ref(),
        dep_extern.as_ref(),
        dir.join("app.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the app compiles:\n{stderr}");
    let output = Command::new(out.join("app")).output().expect("the app runs");
    assert!(output.status.success(), "the app exits cleanly");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "6\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A dependency's image spells `Cow<str>` on a method, and the dependent never
/// writes `Cow`: the floor's alloc surface still has to carry the record's answer
/// type for the image to read.
#[test]
fn a_cow_str_answer_crosses_an_image_the_dependent_never_names() {
    let dir = scratch("cow-str-answer");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(
        dir.join("dep.rs"),
        "pub struct Parser;\n\npub fn new() -> Parser { Parser }\n\nimpl Parser {\n    pub fn display(&self) -> std::borrow::Cow<'static, str> {\n        std::borrow::Cow::Borrowed(\"from dep\")\n    }\n    pub fn len(&self) -> i64 { self.display().len() as i64 }\n}\n",
    )
    .expect("the dependency");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "dep".as_ref(),
        "--edition=2024".as_ref(),
        "--crate-type".as_ref(),
        "lib".as_ref(),
        "--emit=metadata,link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        dir.join("dep.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the dependency compiles:\n{stderr}");
    std::fs::write(
        dir.join("app.rs"),
        "fn main() { let parser = dep::new(); println!(\"{}\", parser.len()); }\n",
    )
    .expect("the app");
    let dep_extern = format!("dep={}", out.join("libdep.rlib").display());
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "app".as_ref(),
        "--edition=2024".as_ref(),
        "--emit=link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        "--extern".as_ref(),
        dep_extern.as_ref(),
        dir.join("app.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the app compiles without naming Cow:\n{stderr}");
    let output = Command::new(out.join("app")).output().expect("the app runs");
    assert!(output.status.success(), "the app exits cleanly");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "8\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A `pub fn` whose signature names a private type is left out of the image; it
/// must not make the whole image unreadable for a dependent that never calls it.
#[test]
fn a_function_returning_a_private_type_does_not_poison_the_image() {
    let dir = scratch("private-type");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(
        dir.join("dep.rs"),
        "struct Helper { v: i64 }\n\
         pub fn make() -> Helper { Helper { v: 1 } }\n\
         pub fn ok() -> i64 { 5 }\n",
    )
    .expect("the dependency");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "dep".as_ref(),
        "--edition=2024".as_ref(),
        "--crate-type".as_ref(),
        "lib".as_ref(),
        "--emit=metadata,link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        dir.join("dep.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the dependency compiles:\n{stderr}");
    assert!(
        stderr.contains("the public function `make` is not in this crate's metadata image"),
        "the withheld function is said out loud in the crate's own build:\n{stderr}"
    );
    std::fs::write(dir.join("app.rs"), "fn main() { println!(\"{}\", dep::ok()); }\n").expect("the dependent");
    let extern_arg = format!("dep={}", out.join("libdep.rlib").display());
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "app".as_ref(),
        "--edition=2024".as_ref(),
        "--emit=link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        "--extern".as_ref(),
        extern_arg.as_ref(),
        dir.join("app.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the image is readable and the representable function resolves:\n{stderr}");
    let output = Command::new(out.join("app")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "5\n");
    // The omitted function is absent, not mis-encoded: calling it fails to resolve.
    std::fs::write(dir.join("app2.rs"), "fn main() { let _ = dep::make(); }\n").expect("the dependent");
    let (code, _, _) = run(&[
        "--crate-name".as_ref(),
        "app2".as_ref(),
        "--edition=2024".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        "--extern".as_ref(),
        extern_arg.as_ref(),
        dir.join("app2.rs").as_os_str(),
    ]);
    assert_ne!(code, Some(0), "a function whose type cannot be represented is not in the image");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A test may call the binary's own `main`: `--test` replaces the entry point,
/// not the function.
#[test]
fn a_test_may_call_the_crates_main() {
    let dir = scratch("call-main");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(
        dir.join("cm.rs"),
        "fn main() { println!(\"hello from main\"); }\n\
         #[cfg(test)]\n\
         mod tests {\n\
             #[test]\n\
             fn smoke() { super::main(); }\n\
         }\n",
    )
    .expect("the crate");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "cm".as_ref(),
        "--edition=2024".as_ref(),
        "--test".as_ref(),
        "--emit=link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        dir.join("cm.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the test build compiles and the crate's main stays callable:\n{stderr}");
    let output = Command::new(out.join("cm")).output().expect("the test binary runs");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "the test passes:\n{stdout}");
    assert!(stdout.contains("hello from main"), "the test called the crate's main:\n{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}
/// A published struct with a field whose type is private is left out of the
/// image, not written with a path the reader cannot resolve: an unrelated
/// function in the same dependency must still be callable.
#[test]
fn a_struct_with_a_private_field_type_does_not_poison_the_image() {
    let dir = scratch("private-field");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(
        dir.join("dep.rs"),
        "use core::mem::MaybeUninit;\n\
         struct Helper { x: i64 }\n\
         pub struct Pub { helper: Helper, pub x: i64, zero: [MaybeUninit<u8>; 0] }\n\
         pub fn ok() -> i64 { 5 }\n",
    )
    .expect("the dependency");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "dep".as_ref(),
        "--edition=2024".as_ref(),
        "--crate-type".as_ref(),
        "lib".as_ref(),
        "--emit=metadata,link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        dir.join("dep.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the dependency compiles:\n{stderr}");
    // The struct crosses: a dependent cannot read the private field or construct
    // one, but it can name the type and place it, which needs the layout and not
    // the field's name. `Helper { x: i64 }` beside a public `x: i64` is 16 bytes.
    assert!(
        !stderr.contains("the public type `Pub` is not in this crate's metadata image"),
        "a private field's type no longer withholds the type that holds it:\n{stderr}"
    );
    std::fs::write(
        dir.join("app.rs"),
        "fn main() {\n    println!(\"{}\", dep::ok());\n    println!(\"{}\", core::mem::size_of::<dep::Pub>());\n}\n",
    )
    .expect("the dependent");
    let extern_arg = format!("dep={}", out.join("libdep.rlib").display());
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "app".as_ref(),
        "--edition=2024".as_ref(),
        "--emit=link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        "--extern".as_ref(),
        extern_arg.as_ref(),
        dir.join("app.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "a private field type does not make the image unreadable:\n{stderr}");
    let output = Command::new(out.join("app")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "5\n16\n", "the dependent lays the type out");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `cargo test`'s doc stage, on the line cargo writes: `rustdoc --test <root>
/// --test-run-directory <dir> --extern dep=<rlib>`. The stage is this compiler's —
/// rustdoc decodes the dependency's image with rustc's encoder and stops at
/// `E0786` — so the same line must read this compiler's image and report one row
/// per fence.
#[test]
fn a_rustdoc_doc_test_line_runs_every_fence() {
    let dir = scratch("doctest-line");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(
        dir.join("dep.rs"),
        "//! ```\n//! assert_eq!(dep::add(2, 3), 5);\n//! ```\n\n\
         /// Adds two numbers.\n\
         ///\n\
         /// ```\n\
         /// assert_eq!(dep::add(1, 1), 2);\n\
         /// ```\n\
         ///\n\
         /// ```no_run\n\
         /// let _path = \"https://example.invalid\";\n\
         /// ```\n\
         pub fn add(a: i64, b: i64) -> i64 { a + b }\n\
         \n\
         /// A panic the documentation describes rather than runs.\n\
         ///\n\
         /// ```no_run\n\
         /// let n: i64 = 1 / 0;\n\
         /// ```\n\
         ///\n\
         /// ```no_run\n\
         /// let wrapped: i8 = 127i8 + 1;\n\
         /// ```\n\
         pub fn panics() -> i64 { 0 }\n",
    )
    .expect("the crate");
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
    let extern_arg = format!("dep={}", out.join("libdep.rlib").display());
    let (code, stdout, stderr) = run(&[
        "--edition=2024".as_ref(),
        "--crate-type".as_ref(),
        "lib".as_ref(),
        "--color".as_ref(),
        "auto".as_ref(),
        "--crate-name".as_ref(),
        "dep".as_ref(),
        "--test".as_ref(),
        dir.join("dep.rs").as_os_str(),
        "--test-run-directory".as_ref(),
        dir.as_os_str(),
        "--extern".as_ref(),
        extern_arg.as_ref(),
        "-C".as_ref(),
        "embed-bitcode=no".as_ref(),
        "--check-cfg".as_ref(),
        "cfg(docsrs,test)".as_ref(),
        "--error-format".as_ref(),
        "human".as_ref(),
    ]);
    assert_eq!(code, Some(0), "the doc stage passes:\n{stderr}");
    assert!(stdout.contains("running 5 tests"), "one row per fence:\n{stdout}");
    // rustdoc names a row by the crate root as the line gave it, so the path here
    // is the absolute one this test passed.
    assert!(stdout.contains(" - (line 1) ... ok"), "the inner `//!` fence runs, named as rustdoc names it:\n{stdout}");
    assert!(stdout.contains(" - add (line 7) ... ok"), "an item's fence runs:\n{stdout}");
    assert!(stdout.contains(" - add (line 11) - compile ... ok"), "a `no_run` fence compiles and carries rustdoc's suffix:\n{stdout}");
    // rustdoc compiles a fence that describes a panic, and these two are the lints
    // it leaves allowed: `1 / 0` and an overflow that wraps.
    assert!(stdout.contains(" - panics (line 18) - compile ... ok"), "a fence holding `1 / 0` compiles:\n{stdout}");
    assert!(stdout.contains(" - panics (line 22) - compile ... ok"), "a fence holding an overflowing add compiles:\n{stdout}");
    assert!(stdout.contains("test result: ok. 5 passed; 0 failed"), "rustdoc's summary line:\n{stdout}");

    // And a fence that asserts something false fails the stage, with cargo's own
    // exit code for a failed doc test.
    std::fs::write(
        dir.join("dep.rs"),
        "/// ```\n/// assert_eq!(dep::add(2, 3), 6);\n/// ```\n\
         pub fn add(a: i64, b: i64) -> i64 { a + b }\n",
    )
    .expect("the crate");
    let (code, stdout, _) = run(&[
        "--edition=2024".as_ref(),
        "--test".as_ref(),
        dir.join("dep.rs").as_os_str(),
        "--test-run-directory".as_ref(),
        dir.as_os_str(),
        "--extern".as_ref(),
        extern_arg.as_ref(),
    ]);
    assert_eq!(code, Some(1), "a wrong doc test exits 1:\n{stdout}");
    assert!(stdout.contains("... FAILED"), "and is reported as a failure:\n{stdout}");
    assert!(stdout.contains("test result: FAILED. 0 passed; 1 failed"), "the count says so:\n{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `--test` on its own is rustc's harness build, not rustdoc's stage: `bustc
/// --test src/lib.rs` must keep reporting the crate's unit tests, because a stage
/// that took them for doc tests would report the wrong tests as passed.
#[test]
fn a_bare_test_build_is_not_the_doc_stage() {
    let dir = scratch("doc-stage-not-harness");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(
        dir.join("tt.rs"),
        "/// ```\n/// assert!(false);\n/// ```\n\
         pub fn t() -> i64 { 1 }\n\
         #[cfg(test)]\n\
         mod tests {\n\
             #[test]\n\
             fn unit() { assert_eq!(super::t(), 1); }\n\
         }\n",
    )
    .expect("the crate");
    let (code, stdout, stderr) = run(&[
        "--crate-name".as_ref(),
        "tt".as_ref(),
        "--edition=2024".as_ref(),
        "--test".as_ref(),
        "--emit=link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        dir.join("tt.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the harness build compiles:\n{stderr}");
    assert!(out.join("tt").exists(), "a test binary, not a doc verdict: {stderr}");
    assert!(stdout.is_empty(), "and nothing on stdout:\n{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A documentation build renders HTML, which this compiler does not do. Answering
/// it by compiling the crate would exit 0 and write no page.
#[test]
fn a_documentation_build_is_refused_by_name() {
    let dir = scratch("doc-build");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let rustdoc = dir.join("rustdoc");
    if std::fs::hard_link(bustc(), &rustdoc).is_err() {
        std::fs::copy(bustc(), &rustdoc).expect("a rustdoc copy");
    }
    std::fs::write(dir.join("dep.rs"), "pub fn f() -> i64 { 1 }\n").expect("the crate");
    let output = Command::new(&rustdoc)
        .args([
            "--crate-name",
            "dep",
            "--edition=2024",
            "--crate-type",
            "lib",
            "--crate-version",
            "0.1.0",
            "-o",
            out.to_str().expect("a utf-8 path"),
        ])
        .arg(dir.join("dep.rs"))
        .output()
        .expect("the compiler runs as rustdoc");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "nothing was rendered, so nothing was measured:\n{stderr}");
    assert!(stderr.contains("does not render documentation"), "the refusal says what it is:\n{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A doc-test line with no crate root has nothing to read, so it must report no
/// verdict rather than a `test result: ok` about no file.
#[test]
fn a_doc_test_line_without_a_source_root_reports_no_verdict() {
    let dir = scratch("doc-no-root");
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let (code, stdout, stderr) =
        run(&["--test".as_ref(), "--test-run-directory".as_ref(), dir.as_os_str()]);
    assert_eq!(code, Some(2), "the stage cannot run:\n{stderr}");
    assert!(stdout.is_empty(), "and reports no verdict:\n{stdout}");
    assert!(stderr.contains("no source root"), "the refusal names what is missing:\n{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A block doc comment (`/** */`) is a document rustdoc reads, so the stage must
/// read it too. Both directions are pinned: the fence runs, and a wrong one fails.
/// A stage that collects nothing here answers `ok` over an empty set, which is the
/// one answer worse than a failure.
#[test]
fn a_block_doc_comment_fence_runs_and_can_fail() {
    let dir = scratch("doctest-block-comment");
    std::fs::create_dir_all(dir.join("out")).expect("an output directory");
    std::fs::write(
        dir.join("b.rs"),
        "/**\n\
         * Adds, in a block doc comment.\n\
         *\n\
         * ```\n\
         * assert_eq!(2 + 2, 4);\n\
         * ```\n\
         */\n\
         pub fn add(a: i64, b: i64) -> i64 { a + b }\n",
    )
    .expect("the crate");
    let (code, stdout, stderr) = run(&[
        "--edition=2024".as_ref(),
        "--test".as_ref(),
        dir.join("b.rs").as_os_str(),
        "--test-run-directory".as_ref(),
        dir.as_os_str(),
    ]);
    assert_eq!(code, Some(0), "a `/** */` fence runs:\n{stderr}{stdout}");
    assert!(stdout.contains("running 1 tests"), "it is collected, not skipped:\n{stdout}");
    // A block comment numbers its lines one lower than their physical line, which
    // is rustdoc's own numbering: this fence is on physical line 4 and is reported at 3.
    assert!(stdout.contains(" - add (line 3) ... ok"), "one row, named as rustdoc names it:\n{stdout}");

    // The same fence, wrong: a stage that never saw it would report zero tests ok.
    std::fs::write(
        dir.join("b.rs"),
        "/**\n\
         * ```\n\
         * assert_eq!(2 + 2, 5);\n\
         * ```\n\
         */\n\
         pub fn add(a: i64, b: i64) -> i64 { a + b }\n",
    )
    .expect("the crate");
    let (code, stdout, _) = run(&[
        "--edition=2024".as_ref(),
        "--test".as_ref(),
        dir.join("b.rs").as_os_str(),
        "--test-run-directory".as_ref(),
        dir.as_os_str(),
    ]);
    assert_eq!(code, Some(1), "a wrong block fence fails the stage:\n{stdout}");
    assert!(
        stdout.contains("test result: FAILED. 0 passed; 1 failed"),
        "and is counted, not answered `ok. 0 passed`:\n{stdout}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// `fn main` in a snippet's prose or in a string is not the snippet's entry point.
/// Skipping the wrapper there leaves ordinary statements at item level, so the
/// stage reports a failure for a snippet rustdoc runs.
#[test]
fn a_fence_whose_prose_mentions_main_is_still_wrapped() {
    let dir = scratch("doctest-main-in-prose");
    std::fs::create_dir_all(dir.join("out")).expect("an output directory");
    std::fs::write(
        dir.join("m.rs"),
        "/// The prose names an entry point this snippet does not have.\n\
         /// ```\n\
         /// // the fn main below is yours, not this snippet's\n\
         /// let s = \"fn main() {}\";\n\
         /// assert_eq!(s.len(), 12);\n\
         /// ```\n\
         pub fn prose() -> i64 { 1 }\n",
    )
    .expect("the crate");
    let (code, stdout, stderr) = run(&[
        "--edition=2024".as_ref(),
        "--test".as_ref(),
        dir.join("m.rs").as_os_str(),
        "--test-run-directory".as_ref(),
        dir.as_os_str(),
    ]);
    assert_eq!(code, Some(0), "statements are wrapped in `main`:\n{stderr}{stdout}");
    assert!(stdout.contains("test result: ok. 1 passed"), "and the row passes:\n{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A flag the stage does not understand is refused, never dropped: a lint level can
/// change what a snippet compiles to, so ignoring it would report a verdict about a
/// program built differently from what the line asked for.
#[test]
fn an_ununderstood_doc_test_flag_is_refused() {
    let dir = scratch("doctest-unknown-flag");
    std::fs::create_dir_all(dir.join("out")).expect("an output directory");
    std::fs::write(dir.join("f.rs"), "/// ```\n/// assert!(true);\n/// ```\npub fn f() -> i64 { 1 }\n")
        .expect("the crate");
    let (code, stdout, stderr) = run(&[
        "--edition=2024".as_ref(),
        "--test".as_ref(),
        dir.join("f.rs").as_os_str(),
        "--test-run-directory".as_ref(),
        dir.as_os_str(),
        "--deny".as_ref(),
        "warnings".as_ref(),
    ]);
    assert_eq!(code, Some(2), "nothing was measured:\n{stderr}");
    assert!(stderr.contains("`--deny` is not a flag this doc-test stage understands"), "the flag is named:\n{stderr}");
    assert!(stdout.is_empty(), "and no verdict is reported:\n{stdout}");

    // The `--name=value` spelling is the one `RUSTDOCFLAGS` usually uses, so it has
    // to be refused the same way as the split form.
    let (code, stdout, stderr) = run(&[
        "--edition=2024".as_ref(),
        "--test".as_ref(),
        dir.join("f.rs").as_os_str(),
        "--test-run-directory".as_ref(),
        dir.as_os_str(),
        "--deny=warnings".as_ref(),
    ]);
    assert_eq!(code, Some(2), "the inline spelling is refused too:\n{stderr}");
    assert!(stderr.contains("`--deny`"), "and named without its value:\n{stderr}");
    assert!(stdout.is_empty(), "with no verdict:\n{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `--cfg feature="…"`, which cargo derives from a crate's features, reaches every
/// snippet the stage compiles — rustdoc's own rule. The fence below compiles only
/// when the flag is there, so a stage that read the flag and dropped it fails a
/// fence the line asked to be built with it, and one that refused the flag reports
/// no verdict at all instead of rustdoc's `ok`.
#[test]
fn a_cfg_on_the_doc_test_line_reaches_the_snippet() {
    let dir = scratch("doctest-cfg-forwarded");
    std::fs::create_dir_all(dir.join("out")).expect("an output directory");
    std::fs::write(
        dir.join("f.rs"),
        "/// ```\n/// #[cfg(feature = \"extra\")]\n/// fn f() -> i64 { 1 }\n/// #[cfg(not(feature = \"extra\"))]\n/// fn f() -> i64 { 2 }\n/// fn main() { assert_eq!(f(), 1); }\n/// ```\npub fn f() -> i64 { 1 }\n",
    )
    .expect("the crate");
    let (code, stdout, stderr) = run(&[
        "--edition=2024".as_ref(),
        "--test".as_ref(),
        dir.join("f.rs").as_os_str(),
        "--test-run-directory".as_ref(),
        dir.as_os_str(),
        "--cfg".as_ref(),
        "feature=\"extra\"".as_ref(),
    ]);
    assert_eq!(code, Some(0), "the fence saw the flag:\n{stderr}{stdout}");
    assert!(stdout.contains("test result: ok. 1 passed"), "and passed:\n{stdout}");

    // Without the flag the same fence takes the other branch and fails, which is
    // what makes the first run evidence the flag was forwarded rather than ignored.
    let (code, stdout, stderr) = run(&[
        "--edition=2024".as_ref(),
        "--test".as_ref(),
        dir.join("f.rs").as_os_str(),
        "--test-run-directory".as_ref(),
        dir.as_os_str(),
    ]);
    assert_eq!(code, Some(1), "the other branch fails:\n{stderr}");
    assert!(stdout.contains("test result: FAILED"), "as rustdoc reports it:\n{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A block comment's line numbers are rustdoc's in both geometries: `/**` alone on
/// its line excludes that line from the count, and `/** Summary.` does not. The row
/// name is the item's either way, across a `///` block and a `/** */` block that
/// document the same item.
#[test]
fn a_block_comment_is_numbered_and_named_like_rustdoc() {
    let dir = scratch("doctest-block-geometry");
    std::fs::create_dir_all(dir.join("out")).expect("an output directory");
    std::fs::write(
        dir.join("g.rs"),
        "/** A summary on the opener line.\n\
         *\n\
         * ```\n\
         * assert!(true);\n\
         * ```\n\
         */\n\
         pub fn summary() -> i64 { 1 }\n\
         \n\
         /// A line document for the next item.\n\
         ///\n\
         /// ```\n\
         /// assert!(true);\n\
         /// ```\n\
         /** A second document for the same item. */\n\
         pub fn both() -> i64 { 2 }\n",
    )
    .expect("the crate");
    let (code, stdout, stderr) = run(&[
        "--edition=2024".as_ref(),
        "--test".as_ref(),
        dir.join("g.rs").as_os_str(),
        "--test-run-directory".as_ref(),
        dir.as_os_str(),
    ]);
    assert_eq!(code, Some(0), "both documents run:\n{stderr}{stdout}");
    assert!(stdout.contains("running 2 tests"), "one row each:\n{stdout}");
    // `/** Summary.` puts the fence on physical line 3 and rustdoc reports 3.
    assert!(stdout.contains(" - summary (line 3) ... ok"), "an opener with content keeps the physical line:\n{stdout}");
    // The `///` block's row names the item, not a `-`: the scan walks past the
    // `/** */` document that follows it.
    assert!(stdout.contains(" - both (line 11) ... ok"), "a following block document does not lose the name:\n{stdout}");

    // The other half of the arithmetic, and the half that regressed once already: a
    // bare `/**` opener excludes its own line, so a fence on physical line 20 is
    // rowed at 19. Both spellings are pinned, because a stage that gets this wrong
    // prints the wrong place for a test it did run.
    std::fs::write(
        dir.join("h.rs"),
        "/** A summary on the opener line.\n\
         *\n\
         * ```\n\
         * assert!(true);\n\
         * ```\n\
         */\n\
         pub fn summary() -> i64 { 1 }\n\
         \n\
         /// A line document for the next item.\n\
         ///\n\
         /// ```\n\
         /// assert!(true);\n\
         /// ```\n\
         /** A second document for the same item. */\n\
         pub fn both() -> i64 { 2 }\n\
         \n\
         /**\n\
         * A bare opener.\n\
         *\n\
         * ```\n\
         * assert!(true);\n\
         * ```\n\
         */\n\
         pub fn bare() -> i64 { 3 }\n",
    )
    .expect("the crate");
    let (code, stdout, stderr) = run(&[
        "--edition=2024".as_ref(),
        "--test".as_ref(),
        dir.join("h.rs").as_os_str(),
        "--test-run-directory".as_ref(),
        dir.as_os_str(),
    ]);
    assert_eq!(code, Some(0), "three documents run:\n{stderr}{stdout}");
    assert!(stdout.contains(" - bare (line 19) ... ok"), "a bare opener subtracts its own line:\n{stdout}");

    // `/*! */` is the inner spelling and numbers the same way; it has to sit at the
    // top of the crate, which is why it is a file of its own.
    std::fs::write(
        dir.join("i.rs"),
        "/*!\n\
         * The inner spelling, bare opener.\n\
         *\n\
         * ```\n\
         * assert!(true);\n\
         * ```\n\
         */\n\
         pub fn inner_bare() -> i64 { 4 }\n",
    )
    .expect("the crate");
    let (code, stdout, stderr) = run(&[
        "--edition=2024".as_ref(),
        "--test".as_ref(),
        dir.join("i.rs").as_os_str(),
        "--test-run-directory".as_ref(),
        dir.as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the inner spelling runs:\n{stderr}{stdout}");
    assert!(stdout.contains(" - (line 3) ... ok"), "`/*! */` subtracts its opener line too, and has no item name:\n{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A row is named after the item rustdoc names it after, which is not always the
/// keyword's following word: `impl` names its self type (`P<A,B>`, tight), `use`
/// names its last segment or alias, and an `extern` block names nothing. Each form
/// was measured against rustdoc 1.100 rather than guessed.
#[test]
fn item_rows_are_named_the_way_rustdoc_names_them() {
    let dir = scratch("doctest-item-names");
    std::fs::create_dir_all(dir.join("out")).expect("an output directory");
    std::fs::write(
        dir.join("n.rs"),
        "pub struct P<A, B>(A, B);\n\
         /// ```\n\
         /// assert!(true);\n\
         /// ```\n\
         impl<A, B> P<A, B> { pub fn m(&self) {} }\n\
         \n\
         pub mod m { pub fn f() {} }\n\
         /// ```\n\
         /// assert!(true);\n\
         /// ```\n\
         pub use m::f as g;\n\
         \n\
         /// ```\n\
         /// assert!(true);\n\
         /// ```\n\
         extern \"C\" { pub fn ext(); }\n",
    )
    .expect("the crate");
    let (code, stdout, stderr) = run(&[
        "--edition=2024".as_ref(),
        "--test".as_ref(),
        dir.join("n.rs").as_os_str(),
        "--test-run-directory".as_ref(),
        dir.as_os_str(),
    ]);
    assert_eq!(code, Some(0), "every item's fence runs:\n{stderr}{stdout}");
    assert!(stdout.contains(" - P<A,B> (line 2) ... ok"), "`impl` names its self type, spaced like rustdoc:\n{stdout}");
    assert!(stdout.contains(" - g (line 8) ... ok"), "`use` names its alias:\n{stdout}");
    assert!(stdout.contains(" - (line 13) ... ok"), "an `extern` block names nothing:\n{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A fence's leading `#![…]` lines are the *crate's* attributes: rustdoc hoists
/// them above the program it generates, so `#![allow(unused_variables)]` at the top
/// of a fence applies to the wrapper and is not a statement the parser has to read.
/// Measured on rustdoc 1.99: the fence runs and reports `ok`. An inner attribute
/// *after* a statement is rustc's error in both stages — rustdoc says "an inner
/// attribute is not permitted in this context" and this build's parser says the
/// attribute's brackets are unexpected, one sentence apart on the same refusal.
#[test]
fn a_crate_attribute_at_the_top_of_a_fence_is_hoisted() {
    let dir = scratch("doctest-inner-attribute");
    std::fs::create_dir_all(dir.join("out")).expect("an output directory");
    std::fs::write(
        dir.join("a.rs"),
        "/// ```\n\
         /// #![allow(unused_variables)]\n\
         /// fn ignored(v: i64, w: i64) -> i64 { v }\n\
         /// assert_eq!(ignored(1, 2), 1);\n\
         /// ```\n\
         pub fn leading() {}\n\
         \n\
         /// ```\n\
         /// let x = 1;\n\
         /// #![allow(unused_variables)]\n\
         /// assert_eq!(x, 1);\n\
         /// ```\n\
         pub fn trailing() {}\n",
    )
    .expect("the crate");
    let (code, stdout, stderr) = run(&[
        "--edition=2024".as_ref(),
        "--test".as_ref(),
        dir.join("a.rs").as_os_str(),
        "--test-run-directory".as_ref(),
        dir.as_os_str(),
    ]);
    assert_eq!(code, Some(1), "the trailing attribute is a refusal, so the stage fails:\n{stdout}{stderr}");
    assert!(stdout.contains(" - leading (line 1) ... ok"), "a hoisted crate attribute leaves the fence passing:\n{stdout}");
    assert!(stdout.contains(" - trailing (line 8) ... FAILED"), "and one written after a statement is refused:\n{stdout}");
    assert!(stdout.contains("test result: FAILED. 1 passed; 1 failed"), "the summary counts both:\n{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Compile one dependency exactly as cargo does, and answer the archive a
/// dependent is handed.
fn compile_dependency(dir: &std::path::Path, source: &str) -> PathBuf {
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(dir.join("dep.rs"), source).expect("the dependency");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "dep".as_ref(),
        "--edition=2024".as_ref(),
        "--crate-type".as_ref(),
        "lib".as_ref(),
        "--emit=metadata,link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        dir.join("dep.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the dependency compiles:\n{stderr}");
    out.join("libdep.rlib")
}

/// Compile a dependent against that archive, answering its exit status and
/// diagnostics.
fn compile_dependent(dir: &std::path::Path, source: &str) -> (Option<i32>, String) {
    std::fs::write(dir.join("app.rs"), source).expect("the dependent");
    let extern_arg = format!("dep={}", dir.join("out").join("libdep.rlib").display());
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "app".as_ref(),
        "--edition=2024".as_ref(),
        "--out-dir".as_ref(),
        dir.join("out").as_os_str(),
        "--extern".as_ref(),
        extern_arg.as_ref(),
        dir.join("app.rs").as_os_str(),
    ]);
    (code, stderr)
}

/// Compile one dependency and one dependent **the way cargo does**: each unit has an
/// output directory of its own, `lib/` for the archive and `bin/` for the program. A
/// dependent that shares its `--out-dir` with the dependency it links is a shape cargo
/// never produces, and under `cargo test`'s default threading two builds sharing one
/// output directory can reclaim each other's artifacts — which is a fixture being
/// unfaithful, not a compiler defect.
fn compile_pair(name: &str, dep: &str, app: &str) -> (Option<i32>, String, PathBuf) {
    let dir = scratch(name);
    let lib = dir.join("lib");
    let bin = dir.join("bin");
    std::fs::create_dir_all(&lib).expect("a library out-dir");
    std::fs::create_dir_all(&bin).expect("a binary out-dir");
    std::fs::write(dir.join("dep.rs"), dep).expect("the dependency");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "dep".as_ref(),
        "--edition=2024".as_ref(),
        "--crate-type".as_ref(),
        "lib".as_ref(),
        "--emit=metadata,link".as_ref(),
        "--out-dir".as_ref(),
        lib.as_os_str(),
        dir.join("dep.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the dependency compiles:\n{stderr}");
    std::fs::write(dir.join("app.rs"), app).expect("the dependent");
    let extern_arg = format!("dep={}", lib.join("libdep.rlib").display());
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "app".as_ref(),
        "--edition=2024".as_ref(),
        "--out-dir".as_ref(),
        bin.as_os_str(),
        "--extern".as_ref(),
        extern_arg.as_ref(),
        dir.join("app.rs").as_os_str(),
    ]);
    (code, stderr, bin.join("app"))
}

/// The shapes `serde` reaches `serde_core` through: a module, a type written in
/// one and re-exported at the root, and a trait named in an import. All three
/// cross the image, and the program runs with the values rustc gives it.
#[test]
fn a_dependency_publishes_its_modules_types_and_traits() {
    let dir = scratch("surface");
    compile_dependency(
        &dir,
        "pub mod ser {\n\
             pub struct Token { pub text: i64 }\n\
             pub fn make(n: i64) -> Token { Token { text: n } }\n\
         }\n\
         pub use ser::Token;\n\
         pub trait Named {\n\
             fn name(&self) -> &'static str;\n\
         }\n",
    );
    let (code, stderr) = compile_dependent(
        &dir,
        "use dep::Token;\n\
         use dep::ser::make;\n\
         fn main() {\n\
             let t: Token = make(5);\n\
             println!(\"{}\", t.text);\n\
             let u = dep::Token { text: 7 };\n\
             println!(\"{}\", u.text);\n\
         }\n",
    );
    assert_eq!(code, Some(0), "a module, a re-exported type and a trait cross the image:\n{stderr}");
    let output = Command::new(dir.join("out").join("app")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "5\n7\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A `#[macro_export]` macro a dependency exports crosses the image with its arms,
/// and a dependent invokes it through a `use` exactly as rustc does: the image
/// carries the matcher and the transcriber, not just the name.
#[test]
fn a_macro_from_a_dependency_crosses_the_image() {
    let dir = scratch("macro");
    compile_dependency(
        &dir,
        "pub fn three() -> i64 { 3 }\n\
         #[macro_export]\n\
         macro_rules! twice {\n\
             () => { $crate::three() * 2 };\n\
             ($e:expr) => { $e * 2 };\n\
         }\n",
    );
    let (code, stderr) = compile_dependent(
        &dir,
        "use dep::twice;\nfn main() { println!(\"{} {}\", twice!(), twice!(3)); }\n",
    );
    assert_eq!(code, Some(0), "a macro crosses the image with its arms:\n{stderr}");
    let output = Command::new(dir.join("out").join("app")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "6 6\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// An `extern crate dep as other;` rename is how a dependent reaches an exported
/// macro under a second name, and the arms of one of the dependency's macros
/// invoking a second of its own by bare name resolve in the crate that wrote them
/// — at item position inside an `impl`, which is `serde_json`'s
/// `forward_to_deserialize_any!` in one shape.
#[test]
fn an_extern_crate_rename_reaches_a_macros_arms_at_impl_item_position() {
    let dir = scratch("macro-alias");
    compile_dependency(
        &dir,
        "pub fn one() -> u32 { 1 }\n\
         #[macro_export(local_inner_macros)]\n\
         macro_rules! forward_methods {\n\
             ($($name:ident)*) => { $( forward_helper!{ $name } )* };\n\
         }\n\
         #[macro_export(local_inner_macros)]\n\
         macro_rules! forward_helper {\n\
             ($name:ident) => { forward_body!{ $name } };\n\
         }\n\
         #[macro_export]\n\
         macro_rules! forward_body {\n\
             ($name:ident) => {\n\
                 fn $name(&self) -> u32 { self.0 + $crate::one() }\n\
             };\n\
         }\n",
    );
    let (code, stderr) = compile_dependent(
        &dir,
        "extern crate dep as voice;\n\
         use voice::forward_methods;\n\
         struct Pair(u32);\n\
         impl Pair { forward_methods! { left right } }\n\
         fn main() { let p = Pair(20); println!(\"{} {}\", p.left(), p.right()); }\n",
    );
    assert_eq!(code, Some(0), "a rename reaches the macro and its arms expand in the `impl`:\n{stderr}");
    let output = Command::new(dir.join("out").join("app")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "21 21\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A function pointer in a signature crosses the image as itself: a dependent
/// calls the returned address rather than the dependency's private body.
#[test]
fn a_function_pointer_return_crosses_the_image() {
    let dir = scratch("function-pointer");
    compile_dependency(&dir, "fn one() -> i64 { 1 }\npub fn pair() -> fn() -> i64 { one }\n");
    let (code, stderr) = compile_dependent(&dir, "fn main() { let f = dep::pair(); println!(\"{}\", f()); }\n");
    assert_eq!(code, Some(0), "a function-pointer return is a shape the image spells:\n{stderr}");
    let output = Command::new(dir.join("out").join("app")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "1\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `Wrap::<i64>::get` writes the qualifier's arguments before the last path
/// segment. The parser keeps that list on the qualifier, and the associated item
/// is read from the instantiated type.
#[test]
fn qualifier_type_arguments_reach_an_associated_method() {
    let dir = scratch("qualifier-args");
    compile_dependency(
        &dir,
        "pub struct Wrap<T>(pub T);\n\
         impl<T> Wrap<T> {\n\
             pub fn get(&self) -> T { self.0 }\n\
         }\n",
    );
    let (code, stderr) = compile_dependent(
        &dir,
        "fn main() {\n\
             let w = dep::Wrap(7i64);\n\
             println!(\"{}\", dep::Wrap::<i64>::get(&w));\n\
         }\n",
    );
    assert_eq!(code, Some(0), "a qualified generic associated method compiles:\n{stderr}");
    let output = Command::new(dir.join("out").join("app")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "7\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A `Result` return defers a method's signature until the floor is installed;
/// its own type parameters have to survive that wait. The qualifier's type
/// argument can also be a `macro_rules!` type, as syn's `Token![,]` is.
#[test]
fn a_type_macro_and_a_deferred_generic_method_cross() {
    let dir = scratch("type-macro-deferred");
    compile_dependency(
        &dir,
        "pub struct W(pub u64);\n\
         impl W {\n\
             pub fn take<F>(&self, _f: F) -> Result<i64, i64> { Ok(self.0 as i64) }\n\
         }\n",
    );
    let (code, stderr) = compile_dependent(
        &dir,
        "macro_rules! unit { [] => { u8 }; }\n\
         struct P<T>(T);\n\
         impl<T> P<T> { fn get(&self) -> i64 { 4 } }\n\
         fn main() {\n\
             let w = dep::W(2);\n\
             let r = match w.take(1u8) { Ok(v) => v, Err(_) => 0 };\n\
             let p = P(1u8);\n\
             println!(\"{} {}\", r, P::<unit![]>::get(&p));\n\
         }\n",
    );
    assert_eq!(code, Some(0), "the deferred method's parameter and the type macro both resolve:\n{stderr}");
    let output = Command::new(dir.join("out").join("app")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "2 4\n");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_tuple_return_crosses_the_image() {
    let dir = scratch("tuple-return");
    compile_dependency(&dir, "pub fn pair() -> (i64, i64) { (1, 2) }\n");
    let (code, stderr) = compile_dependent(&dir, "fn main() { println!(\"{:?}\", dep::pair()); }\n");
    assert_eq!(code, Some(0), "a tuple return is a shape the image spells:\n{stderr}");
    let output = Command::new(dir.join("out").join("app")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "(1, 2)\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A signature naming a type the *dependent's* floor has not demanded — `core::cmp::
/// Ordering`, because nothing in the dependent writes `cmp` — is a shape the reader
/// cannot spell, and it used to be a hard `BUSTY002` for the whole dependent: five
/// such names in `proc-macro2` stopped `quote` at its import line. The item is
/// withheld instead, the writer's own policy, so a dependent that never names it
/// builds — and since a carried record's path keeps the floor module it names, a
/// dependent that *does* name it now binds the type and builds too, answering rustc's
/// bytes.
///
/// **The dependent's own words are no longer the whole demand.** A crate that only
/// *calls* a dependency's method never writes the type its signature names —
/// `anyhow::Error::backtrace` answers `&std::backtrace::Backtrace` and a caller
/// writes neither word — and the reader used to refuse such a record for a method
/// the program never spelled. The demand set now includes the shipped modules an
/// image spells, so naming the item builds, and the third half below (the dependent
/// writing the type itself) reaches the same answer by the other route. A record the
/// image cannot spell *at all* — a tuple return — is still withheld and still
/// refused by its shape: `an_item_the_image_withholds_is_refused_by_its_shape`.
#[test]
fn a_signature_an_image_spells_demands_the_module_that_carries_it() {
    let dir = scratch("withheld-unspellable");
    compile_dependency(
        &dir,
        "pub fn order() -> core::cmp::Ordering {\n\
         \x20   core::cmp::Ordering::Less\n\
         }\n\
         pub fn plain() -> i64 { 3 }\n",
    );
    let (code, stderr) = compile_dependent(&dir, "fn main() { println!(\"{}\", dep::plain()); }\n");
    assert_eq!(code, Some(0), "a dependent that never names the item builds:\n{stderr}");
    let output = Command::new(dir.join("out").join("app")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "3\n");

    // A dependent that names it now builds too: a carried record's path keeps the floor
    // module it names, so `core::cmp::Ordering` is spellable in a crate that writes no
    // `cmp` of its own — which is rustc's answer, and the bytes are the assertion rather
    // than the exit code. A shape no crumb of the image can spell is still withheld by
    // name; `an_item_the_image_withholds_is_refused_by_its_shape` pins that.
    let (code, stderr) = compile_dependent(
        &dir,
        "fn main() { let a = dep::order(); println!(\"{:?} {}\", a, a == core::cmp::Ordering::Less); }\n",
    );
    assert_eq!(code, Some(0), "the answer's own type is spellable and the call builds:\n{stderr}");
    let output = Command::new(dir.join("out").join("app")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "Less true\n", "rustc's bytes");

    let (code, stderr) = compile_dependent(
        &dir,
        "fn main() { let a: core::cmp::Ordering = dep::order(); println!(\"{:?}\", a); }\n",
    );
    assert_eq!(code, Some(0), "the type is spellable once the dependent writes it:\n{stderr}");
    let output = Command::new(dir.join("out").join("app")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "Less\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A signature that names a type the **compiler ships** (`core::any::TypeId`) crosses
/// the image: the writer spells the shipped type by the path a program writes and
/// carries the type's own symbol, and the dependent resolves both through its own
/// floor. The rows that matter are the *values*, not that it compiles: an identity
/// folded from anything local to one crate answers `false` for the same imported
/// type, and that is the silent wrong answer `anyhow`'s `Error::is::<E>()` must not
/// get.
#[test]
fn a_shipped_type_in_a_signature_crosses_the_image() {
    let dir = scratch("shipped-signature");
    compile_dependency(
        &dir,
        "use core::any::TypeId;\n\
         pub struct E;\n\
         pub fn e_id() -> TypeId { TypeId::of::<E>() }\n\
         pub fn is_e(id: TypeId) -> bool { id == TypeId::of::<E>() }\n\
         pub fn u8_id() -> TypeId { TypeId::of::<u8>() }\n",
    );
    let (code, stderr) = compile_dependent(
        &dir,
        "use core::any::TypeId;\n\
         fn main() {\n\
             println!(\n\
                 \"{} {} {}\",\n\
                 dep::e_id() == TypeId::of::<dep::E>(),\n\
                 dep::is_e(TypeId::of::<dep::E>()),\n\
                 dep::u8_id() == TypeId::of::<u8>()\n\
             );\n\
         }\n",
    );
    assert_eq!(code, Some(0), "a shipped type crosses the image in a signature:\n{stderr}");
    let output = Command::new(dir.join("out").join("app")).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "true true true\n",
        "one type's identity is one number in both crates"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A call to a method of a trait the dependency declares: the impl the call runs is
/// that crate's own body, which the image carries as a `trait-method` record, so the
/// call resolves through the trait the dependent imported and prints what rustc
/// prints.
#[test]
fn a_trait_method_of_a_dependency_runs_through_its_impl() {
    let dir = scratch("trait-method");
    compile_dependency(
        &dir,
        "pub struct Point { pub x: i64 }\n\
         pub trait Named {\n\
             fn name(&self) -> &'static str;\n\
             fn tag() -> i64;\n\
         }\n\
         impl Named for Point {\n\
             fn name(&self) -> &'static str { \"point\" }\n\
             fn tag() -> i64 { 7 }\n\
         }\n",
    );
    let (code, stderr) = compile_dependent(
        &dir,
        "use dep::{Named, Point};\nfn main() { let p = Point { x: 1 }; println!(\"{} {}\", p.name(), Point::tag()); }\n",
    );
    assert_eq!(code, Some(0), "a trait impl crosses the image:\n{stderr}");
    let output = Command::new(dir.join("out").join("app")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "point 7\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A **blanket** `impl<T>` whose parameter has no bounds crosses with its
/// parameter list: the metadata keeps one empty bounds slot rather than reading
/// back as an impl with no parameters.
#[test]
fn a_blanket_trait_impl_of_a_dependency_crosses() {
    let dir = scratch("trait-method-generic");
    compile_dependency(
        &dir,
        "pub trait Named {\n\
             fn name(&self) -> i64;\n\
         }\n\
         impl<T> Named for T {\n\
             fn name(&self) -> i64 { 1 }\n\
         }\n\
         pub struct Point { pub x: i64 }\n",
    );
    let (code, stderr) = compile_dependent(
        &dir,
        "use dep::{Named, Point};\nfn main() { let p = Point { x: 1 }; println!(\"{}\", p.name()); }\n",
    );
    assert_eq!(code, Some(0), "a blanket impl crosses the image:\n{stderr}");
    let output = Command::new(dir.join("out").join("app")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "1\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A method the image **withholds** is a name the dependency exports and this
/// dependent cannot reach: one whose signature names a type only its own crate can
/// spell (`Holder::peek`). It is refused in the shape that withheld it, at both
/// positions a call is written — a method call and a path call — because `E0599`
/// would say the method does not exist, which is false about a program rustc compiles.
///
/// The other shape this used to pin — a generic method's own type parameters
/// (`Buffer::format<F>`) — is **carried**: its body is `{ let _ = f; self.n }`, one
/// `read` of a field and a return, so a dependent runs it and prints `7`. Both
/// positions are checked for that reason too: the format reaching one shape must not
/// take the other with it.
#[test]
fn a_withheld_method_of_a_dependency_is_refused_by_name() {
    let dir = scratch("withheld-method");
    compile_dependency(
        &dir,
        "pub struct Buffer { n: i64 }\n\
         struct Hidden { v: i64 }\n\
         pub struct Holder { pub v: i64 }\n\
         impl Buffer {\n\
             pub fn new() -> Buffer { Buffer { n: 7 } }\n\
             pub fn count(&self) -> i64 { self.n }\n\
             pub fn format<F: Copy>(&mut self, f: F) -> i64 { let _ = f; self.n }\n\
         }\n\
         impl Holder {\n\
             pub fn peek(&self) -> Hidden { Hidden { v: self.v } }\n\
         }\n",
    );
    // The generic method's body crosses in the side file: `{ let _ = f; self.n }` is
    // one `read` of a field and a return, so both spellings of the call run and the
    // answer is the field the library's own body reads.
    for (what, source) in [
        ("a method call to a generic method", "fn main() { let mut b = dep::Buffer::new(); println!(\"{}\", b.format(1.0f64)); }\n"),
        (
            "a path call to a generic method",
            "fn main() { let mut b = dep::Buffer::new(); println!(\"{}\", dep::Buffer::format(&mut b, 1.0f64)); }\n",
        ),
    ] {
        let (code, stderr) = compile_dependent(&dir, source);
        assert_eq!(code, Some(0), "{what} runs its carried body:\n{stderr}");
        let output = Command::new(dir.join("out").join("app")).output().expect("the program runs");
        assert_eq!(String::from_utf8_lossy(&output.stdout), "7\n", "{what} prints the field the body reads");
    }
    // The method whose return type no image can spell is still withheld, and the
    // refusal names the shape rather than the method.
    for (what, source) in [
        (
            "a method call to a method whose return type is unspellable",
            "fn main() { let h = dep::Holder { v: 3 }; let _ = h.peek(); }\n",
        ),
        (
            "a path call to a method whose return type is unspellable",
            "fn main() { let h = dep::Holder { v: 3 }; let _ = dep::Holder::peek(&h); }\n",
        ),
    ] {
        let (code, stderr) = compile_dependent(&dir, source);
        assert_ne!(code, Some(0), "{what} is not in the image:\n{stderr}");
        assert!(
            stderr.contains("`dep` exports `") && stderr.contains("which is of a shape this build's metadata image has no spelling for"),
            "{what} is refused by the shape that withheld it:\n{stderr}"
        );
        assert!(
            !stderr.contains("no method named") && !stderr.contains("no function or associated item named"),
            "{what} does not claim the method is missing:\n{stderr}"
        );
    }
    let (code, stderr) = compile_dependent(&dir, "fn main() { let b = dep::Buffer::new(); println!(\"{}\", b.count()); }\n");
    assert_eq!(code, Some(0), "a method the image carries still resolves:\n{stderr}");
    let output = Command::new(dir.join("out").join("app")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "7\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A **generic method of a carried trait impl**: `impl Extend<u8> for S` writes
/// `extend<I: IntoIterator<Item = u8>>`. The impl crosses as a `trait-impl`
/// record and the generic body crosses too, so both spellings instantiate it
/// and print what rustc prints.
///
/// The control keeps the sentence honest: a name `Extend` does not declare is
/// still rustc's `E0599`, because the trait is what the refusal names and
/// `extnd` is not one of its methods.
#[test]
fn a_generic_trait_method_of_a_dependency_carries_its_body() {
    let dir = scratch("generic-trait-method");
    compile_dependency(
        &dir,
        "pub struct S(pub u8);\n\
         impl core::iter::Extend<u8> for S {\n\
             fn extend<I: IntoIterator<Item = u8>>(&mut self, it: I) { self.0 += it.into_iter().count() as u8; }\n\
         }\n\
         impl S { pub fn count(&self) -> u8 { self.0 } }\n",
    );
    for (what, source) in [
        ("a method call", "fn main() { let mut s = dep::S(1); s.extend(vec![1u8, 2u8]); println!(\"{}\", s.count()); }\n"),
        (
            "a path call",
            "fn main() { let mut s = dep::S(1); dep::S::extend(&mut s, vec![1u8, 2u8]); println!(\"{}\", s.count()); }\n",
        ),
    ] {
        let (code, stderr) = compile_dependent(&dir, source);
        assert_eq!(code, Some(0), "{what} runs its carried body:\n{stderr}");
        let output = Command::new(dir.join("out").join("app")).output().expect("the program runs");
        assert_eq!(String::from_utf8_lossy(&output.stdout), "3\n", "{what} prints what rustc prints");
    }
    let (code, stderr) = compile_dependent(&dir, "fn main() { let mut s = dep::S(1); s.extnd(vec![1u8]); }\n");
    assert_ne!(code, Some(0), "a name `Extend` does not declare is still a refusal:\n{stderr}");
    assert!(
        stderr.contains("no method named `extnd` found for struct `S` in the current scope"),
        "and it is rustc's own sentence, because the trait does not declare the name:\n{stderr}"
    );
    assert!(!stderr.contains("BUSTY002"), "with no mechanism named for it:\n{stderr}");
    let (code, stderr) = compile_dependent(&dir, "fn main() { let s = dep::S(1); println!(\"{}\", s.count()); }\n");
    assert_eq!(code, Some(0), "a method the image carries still resolves:\n{stderr}");
    let output = Command::new(dir.join("out").join("app")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "1\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A **generic free function**: `pub fn id<T>(x: T) -> T`. The image carried its
/// signature with the parameter spelled `param:0`, which the reader rebuilt as a type
/// variable, so `dep::id(3u8)` answered `E0308 mismatched types: expected {type
/// parameter}, found u8` — a wrong sentence about a program rustc runs and prints `3`
/// from, and one that names a type nobody wrote.
///
/// The function is `withheld` instead: this build emits no body for an instantiation
/// it never made, so a call to one across the boundary is refused by the shape that
/// stops it. The old sentence must stay gone, both halves of it.
#[test]
fn a_generic_free_function_of_a_dependency_is_refused_by_name() {
    let dir = scratch("generic-free-fn");
    // The body is one this build's body format does not spell — a tuple, whose
    // local type no image carries — so what this test pins is the withheld refusal.
    // A generic body the format spells crosses and is *called*: `tests/carried_body.rs`
    // is that acceptance, and its program prints rustc's bytes. The fixture used to
    // be `let _at: u8 = 0;`, a literal assigned to a local, until the format learned
    // to carry a constant.
    compile_dependency(&dir, "pub fn id<T>(x: T) -> T { let _p: *const T = &x; x }\npub fn three() -> u8 { 3 }\n");
    let (code, stderr) = compile_dependent(&dir, "fn main() { println!(\"{}\", dep::id(3u8)); }\n");
    assert_ne!(code, Some(0), "an uninstantiated generic has no body to link:\n{stderr}");
    assert!(stderr.contains("error[BUSTY002]"), "it is a named refusal:\n{stderr}");
    // The name binds and the value is refused, so the sentence is about the *body*
    // the image does not carry — not about the name being unavailable, which was
    // read as "this crate exports nothing here" and refused `use dep::id;` too.
    assert!(
        stderr.contains("`dep::id` is a generic function `dep` declares, and this build's metadata carries no body"),
        "the refusal names the function, the crate and the shape:\n{stderr}"
    );
    assert!(!stderr.contains("mismatched types"), "not a type error about a program rustc runs:\n{stderr}");
    assert!(!stderr.contains("{type parameter}"), "and no type parameter named as a type:\n{stderr}");
    assert!(!stderr.contains("cannot name it yet"), "and not a claim that the name is unavailable:\n{stderr}");
    let (code, stderr) = compile_dependent(&dir, "use dep::id;\nfn main() { println!(\"{}\", dep::three()); }\n");
    assert_eq!(code, Some(0), "importing a generic function is not calling it:\n{stderr}");
    let (code, stderr) = compile_dependent(&dir, "fn main() { println!(\"{}\", dep::three()); }\n");
    assert_eq!(code, Some(0), "the function beside it still crosses:\n{stderr}");
    let output = Command::new(dir.join("out").join("app")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "3\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// An `impl` of a **shipped** trait crosses: the derive's own body and symbol are in
/// the dependency, the image carries it as a `trait-method` row under the name a
/// program writes (`Clone`), and a dependent's `s.clone()` runs it. Both shapes —
/// a `#[derive(Clone)]` and a hand-written `impl Clone` — print what rustc prints.
#[test]
fn a_derived_impl_of_a_shipped_trait_crosses() {
    let dir = scratch("shipped-trait");
    compile_dependency(&dir, "#[derive(Clone)]\npub struct S { pub x: i64 }\npub struct H { pub y: i64 }\nimpl Clone for H { fn clone(&self) -> Self { H { y: self.y } } }\n");
    for (what, source, expected) in [
        ("a `#[derive(Clone)]` impl", "use dep::S;\nfn main() { let s = S { x: 1 }; let t = s.clone(); println!(\"{}\", t.x); }\n", "1\n"),
        ("a hand-written `impl Clone`", "use dep::H;\nfn main() { let h = H { y: 2 }; let g = h.clone(); println!(\"{}\", g.y); }\n", "2\n"),
    ] {
        let (code, stderr) = compile_dependent(&dir, source);
        assert_eq!(code, Some(0), "{what} crosses the image:\n{stderr}");
        let output = Command::new(dir.join("out").join("app")).output().expect("the program runs");
        assert_eq!(String::from_utf8_lossy(&output.stdout), expected, "{what} runs the dependency's body");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A signature that names a **shipped** type crosses: `Debug`'s and `Display`'s
/// `fn fmt(&self, f: &mut Formatter<'_>) -> Result<(), Error>` are the floor's types,
/// not the dependency's, and the image spells them by the path a program writes
/// (`core::fmt::Formatter`, `core::fmt::Result`). So a dependent formats a value
/// whose impl lives in another crate — and the output is rustc's, which is what
/// proves the dependent's formatter and the dependency's compiled `fmt` agree on the
/// layout of the pointer they share.
#[test]
/// An **operator** through a dependency's impl: `a == b` and `a + b` on two values of
/// a type whose impl lives in the other crate. The comparison selects its impl by the
/// right operand, and a carried row wrote only its own self type (`impl Add for Q` is
/// `Add<Q>`), so the rule the row obeys is "both sides are the same type" — which is
/// exactly rustc's rule for those impls.
///
/// One scratch directory per case: a dependent that links a dependency must not share
/// its output directory with another build, and this test compiles two programs.
#[test]
fn an_operator_of_a_dependency_crosses() {
    for (name, dep, program, expected) in [
        (
            "operator-eq",
            "#[derive(PartialEq)]\npub struct P { pub x: i64 }\n",
            "use dep::P;\nfn main() { let a = P { x: 1 }; let b = P { x: 1 }; println!(\"{}\", a == b); }\n",
            "true\n",
        ),
        (
            "operator-add",
            "pub struct Q { pub y: i64 }\n\
             impl std::ops::Add for Q {\n\
                 type Output = Q;\n\
                 fn add(self, other: Q) -> Q { Q { y: self.y + other.y } }\n\
             }\n",
            "use dep::Q;\nfn main() { let a = Q { y: 2 }; let b = Q { y: 3 }; println!(\"{}\", (a + b).y); }\n",
            "5\n",
        ),
    ] {
        let (code, stderr, program_path) = compile_pair(name, dep, program);
        assert_eq!(code, Some(0), "{name} crosses the image:\n{stderr}");
        let output = Command::new(&program_path).output().expect("the program runs");
        assert_eq!(String::from_utf8_lossy(&output.stdout), expected, "{name} runs the dependency's body");
    }
}

/// `.into()` whose **target** is written only on the receiver's bound, across the
/// image: a call that passes `u.into()` into a parameter the callee left open —
/// quote's `append<U: Into<TokenTree>>` called with `append(token.into())` — gives
/// the conversion an inference variable, and the only type that names the target is
/// the `Into` the receiver's own declaration promised. This build read the target
/// from the position alone and answered `E0599 no method named into` for a program
/// rustc builds; it answers the bound now and lowers the call to the dependency's
/// `from`, which is why the printed value is the one the dependency's body computes.
///
/// The annotation-driven and explicit spellings are here beside it, and the control
/// is the same shape with no impl at all: it still refuses, and the sentence names
/// the bound's argument rather than the bare trait.
#[test]
fn an_into_whose_target_is_its_receivers_bound_crosses() {
    let dep = "pub struct A(pub u8);\n\
               pub struct B(pub u8);\n\
               pub struct C(pub u8);\n\
               impl From<A> for B { fn from(a: A) -> B { B(a.0 + 1) } }\n";
    let app = "trait Sink { fn sink<U: Into<dep::B>>(&mut self, u: U) -> dep::B; }\n\
               struct S;\n\
               impl Sink for S { fn sink<U: Into<dep::B>>(&mut self, u: U) -> dep::B { u.into() } }\n\
               impl S { fn add<U: Into<dep::B>>(&mut self, u: U) -> dep::B { self.sink(u.into()) } }\n\
               fn same<X: From<dep::A>>(x: X) -> X { x }\n\
               fn main() {\n\
                   let b: dep::B = dep::A(7).into();\n\
                   let a = dep::A(3);\n\
                   let c = dep::B::from(a);\n\
                   let mut s = S;\n\
                   let d = s.add(dep::A(5));\n\
                   let e = same(dep::B(2));\n\
                   println!(\"{} {} {} {}\", b.0, c.0, d.0, e.0);\n\
               }\n";
    let (code, stderr, program) = compile_pair("into-bound-target", dep, app);
    assert_eq!(code, Some(0), "the conversion's target is read from the bound:\n{stderr}");
    assert!(!stderr.contains("no method named `into`"), "and the boundless refusal is gone:\n{stderr}");
    let output = Command::new(&program).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "8 4 6 2\n", "the dependency's `from` runs at every spelling");

    let (code, stderr, _) = compile_pair(
        "into-bound-target-control",
        dep,
        "trait Sink { fn sink<U: Into<dep::B>>(&mut self, u: U) -> dep::B; }\n\
         struct S;\n\
         impl Sink for S { fn sink<U: Into<dep::B>>(&mut self, u: U) -> dep::B { u.into() } }\n\
         impl S { fn add<U: Into<dep::B>>(&mut self, u: U) -> dep::B { self.sink(u.into()) } }\n\
         fn main() { let mut s = S; let d = s.add(dep::C(5)); println!(\"{}\", d.0); }\n",
    );
    assert_ne!(code, Some(0), "a receiver with no impl is still refused:\n{stderr}");
    assert!(
        stderr.contains("the trait bound `C: Into<B>` is not satisfied"),
        "and the bound is named with its argument:\n{stderr}"
    );
    assert!(
        !stderr.contains("`C: Into` is not satisfied"),
        "the truncated spelling is gone, not merely joined:\n{stderr}"
    );
}

/// The operator boundary, pinned: an impl that wrote a trait argument other than its
/// own self type (`impl PartialEq<i64> for F`) is **not** carried, because a
/// comparison selects its impl by that operand and a row that lost it would run a
/// different body than rustc does. So the comparison refuses — a false refusal, and
/// never a wrong answer.
#[test]
fn an_operator_impl_with_a_written_argument_is_not_carried() {
    let (code, stderr, _) = compile_pair(
        "operator-written-argument",
        "pub struct F { pub a: i64 }\nimpl PartialEq<i64> for F { fn eq(&self, other: &i64) -> bool { self.a == *other } }\n",
        "use dep::F;\nfn main() { let f = F { a: 7 }; println!(\"{}\", f == 7); }\n",
    );
    assert_ne!(code, Some(0), "an impl with a written argument is not carried:\n{stderr}");
    assert!(
        stderr.contains("can't compare") || stderr.contains("no `PartialEq` impl"),
        "the comparison refuses rather than answering wrongly:\n{stderr}"
    );
}

/// A `pub static` is a *place*, not a value: the image has no record that could
/// hand a dependent another crate's storage. It is withheld by name, so the call
/// site is told the shape instead of reading as a name that does not exist.
#[test]
fn a_static_from_a_dependency_is_refused_by_name() {
    let dir = scratch("static");
    compile_dependency(&dir, "pub static LEVEL: i64 = 5;\npub fn ok() -> i64 { 1 }\n");
    for source in [
        "use dep::LEVEL;\nfn main() { let _ = LEVEL; }\n",
        "fn main() { let x = dep::LEVEL; let _ = x; }\n",
    ] {
        let (code, stderr) = compile_dependent(&dir, source);
        assert_ne!(code, Some(0), "a static cannot cross the image:\n{stderr}");
        assert!(
            stderr.contains("`dep` exports `LEVEL`, which is a `static`"),
            "the refusal names the static and the crate ({source:?}):\n{stderr}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A name the dependency does not export at all stays rustc's error, and names the
/// item that is missing rather than the module the path starts with.
#[test]
fn a_missing_name_under_a_dependency_names_the_item() {
    let dir = scratch("missing-name");
    compile_dependency(&dir, "pub fn ok() -> i64 { 1 }\n");
    let (code, stderr) = compile_dependent(&dir, "fn main() { let x = dep::NOPE; let _ = x; }\n");
    assert_ne!(code, Some(0), "the name does not exist:\n{stderr}");
    assert!(
        stderr.contains("cannot find value `NOPE` in crate `dep`"),
        "the message names the missing item, as rustc does:\n{stderr}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A `pub use` is the only public path an item inside a private module has: the
/// image publishes it *under that path*, because a re-export record pointing at a
/// path the image does not carry hands a dependent a name that resolves to nothing.
#[test]
fn a_reexport_out_of_a_private_module_carries_its_item() {
    let dir = scratch("reexport-private");
    compile_dependency(
        &dir,
        "mod internal {\n\
             pub fn hidden() -> i64 { 11 }\n\
             pub struct Hidden { pub v: i64 }\n\
             pub const DEEP: i64 = 13;\n\
         }\n\
         pub use internal::{hidden, Hidden, DEEP};\n",
    );
    let (code, stderr) = compile_dependent(
        &dir,
        "fn main() {\n\
             println!(\"{}\", dep::hidden());\n\
             println!(\"{}\", dep::Hidden { v: 3 }.v);\n\
             println!(\"{}\", dep::DEEP);\n\
         }\n",
    );
    assert_eq!(code, Some(0), "a re-exported function, type and constant are the item's public path:\n{stderr}");
    let output = Command::new(dir.join("out").join("app")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "11\n3\n13\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A module a `pub use` reached through a private module is published under the
/// re-export's path: the declaration's own path is not one a dependent can write,
/// so the re-export is the module's public path, and the items inside it are
/// published under it.
#[test]
fn a_module_reexported_through_a_private_module_is_published() {
    let dir = scratch("module-private");
    compile_dependency(
        &dir,
        "mod internal {\n    pub mod sub {\n        pub fn deep() -> i64 { 17 }\n    }\n}\npub use internal::sub;\n",
    );
    let (code, stderr) = compile_dependent(&dir, "fn main() { println!(\"{}\", dep::sub::deep()); }\n");
    assert_eq!(code, Some(0), "the module is in the image at the re-export's path:\n{stderr}");
    let output = Command::new(dir.join("out").join("app")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "17\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A builtin collection type a dependency re-exports out of a module alias —
/// `pub mod lib { pub use std::vec::Vec; }` — is the same path a dependent spells:
/// `dep::lib::Vec<u32>` and `use dep::lib::Vec;` are both the builtin `Vec`.
#[test]
fn a_builtin_reexported_through_a_module_alias_crosses_the_image() {
    let dir = scratch("builtin-module-alias");
    compile_dependency(&dir, "pub mod lib {\n    pub use std::vec::Vec;\n}\n");
    for source in [
        "fn main() {\n    let mut v: dep::lib::Vec<u32> = dep::lib::Vec::new();\n    v.push(3);\n    println!(\"{}\", v.len());\n}\n",
        "use dep::lib::Vec;\nfn main() {\n    let mut v: Vec<u32> = Vec::new();\n    v.push(4);\n    println!(\"{}\", v.len());\n}\n",
    ] {
        let (code, stderr) = compile_dependent(&dir, source);
        assert_eq!(code, Some(0), "the re-export is the builtin `Vec`:\n{stderr}");
        let output = Command::new(dir.join("out").join("app")).output().expect("the program runs");
        assert_eq!(String::from_utf8_lossy(&output.stdout), "1\n");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A `u128` in a public signature is one the reader resolves: it was written by the
/// writer and refused by the reader, and that refusal failed the **whole image**, so
/// one unrelated item made the crate unusable.
#[test]
fn a_128_bit_integer_crosses_the_image() {
    let dir = scratch("u128");
    compile_dependency(&dir, "pub fn ok() -> i64 { 1 }\npub fn big(x: u128) -> i64 { x as i64 }\n");
    let (code, stderr) = compile_dependent(&dir, "fn main() { println!(\"{}\", dep::ok()); println!(\"{}\", dep::big(7)); }\n");
    assert_eq!(code, Some(0), "a u128 signature does not fail the image:\n{stderr}");
    let output = Command::new(dir.join("out").join("app")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "1\n7\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A `pub use` of **another crate's** item publishes that item through this
/// crate's surface: the metadata carries an absolute path into the owning image,
/// and a dependent resolves it there.
#[test]
fn a_reexport_of_another_crates_item_crosses_the_image() {
    let dir = scratch("reexport-foreign");
    compile_dependency(&dir, "pub struct Thing { pub v: i64 }\npub fn make(n: i64) -> Thing { Thing { v: n } }\n");
    // A second crate that re-exports the first one's items, directly and through
    // a private module, built against the same archive the dependent is handed.
    std::fs::write(
        dir.join("mid.rs"),
        "pub use dep::{make, Thing};\nmod hidden { pub use dep::Thing; }\npub use hidden::Thing as HiddenThing;\n",
    )
    .expect("the middle crate");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "mid".as_ref(),
        "--edition=2024".as_ref(),
        "--crate-type".as_ref(),
        "lib".as_ref(),
        "--emit=metadata,link".as_ref(),
        "--out-dir".as_ref(),
        dir.join("out").as_os_str(),
        "--extern".as_ref(),
        format!("dep={}", dir.join("out").join("libdep.rlib").display()).as_ref(),
        dir.join("mid.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the middle crate compiles:\n{stderr}");
    std::fs::write(
        dir.join("app.rs"),
        "fn main() { let t: mid::Thing = mid::make(4); let h = mid::HiddenThing { v: 9 }; println!(\"{} {}\", t.v, h.v); }\n",
    )
    .expect("the dependent");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "app".as_ref(),
        "--edition=2024".as_ref(),
        "--out-dir".as_ref(),
        dir.join("out").as_os_str(),
        "--extern".as_ref(),
        format!("mid={}", dir.join("out").join("libmid.rlib").display()).as_ref(),
        dir.join("app.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "a re-exported foreign item resolves through its crate's image:\n{stderr}");
    let output = Command::new(dir.join("out").join("app")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "4 9\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A dependency's enum variant is nameable through its type path: `use
/// dep::Kind::Alpha;` is how `clap_derive` names `syn::PathArguments`'s variants.
#[test]
fn a_dependencys_enum_variant_is_importable() {
    let dir = scratch("variant-import");
    compile_dependency(&dir, "pub enum Kind { Alpha, Beta }\n");
    let (code, stderr) = compile_dependent(&dir, "use dep::Kind::Alpha;\nfn main() { let _ = Alpha; println!(\"ok\"); }\n");
    assert_eq!(code, Some(0), "a dependency enum variant is importable:\n{stderr}");
    let output = Command::new(dir.join("out").join("app")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "ok\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A dependency's generic method whose body compares a concrete type against an
/// open parameter through a subject bound (`where Ident: PartialEq<I>`) carries
/// its body and dispatches at the dependent's instantiation.
#[test]
fn a_dependencys_generic_method_with_a_subject_bound_is_carried() {
    let dir = scratch("subject-bound-method");
    compile_dependency(
        &dir,
        "pub struct Ident { pub v: u32 }\n         impl PartialEq<u32> for Ident { fn eq(&self, other: &u32) -> bool { self.v == *other } }\n         pub struct Wrap { pub id: Ident }\n         impl Wrap {\n             pub fn is_ident<I>(&self, other: &I) -> bool\n             where Ident: PartialEq<I>\n             { &self.id == other }\n         }\n",
    );
    let (code, stderr) = compile_dependent(
        &dir,
        "fn main() { let w = dep::Wrap { id: dep::Ident { v: 7 } }; println!(\"{} {}\", w.is_ident(&7u32), w.is_ident(&8u32)); }\n",
    );
    assert_eq!(code, Some(0), "a generic method with a subject bound is nameable:\n{stderr}");
    let output = Command::new(dir.join("out").join("app")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "true false\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A dependency's generic method returning an associated output of its own type
/// parameter stays a projection across the image: a blanket `Parser` impl for
/// `F: FnOnce(..)` must not bind it to `()`.
#[test]
fn a_dependencys_generic_method_keeps_its_parameter_projection() {
    let dir = scratch("parameter-projection");
    compile_dependency(
        &dir,
        "pub trait Parser: Sized { type Output; fn parse2(self) -> Result<Self::Output>; }\n\
         pub type Result<T, E = ()> = std::result::Result<T, E>;\n\
         pub struct ParseStream;\n\
         impl<F, T> Parser for F where F: FnOnce(ParseStream) -> Result<T> {\n\
             type Output = T;\n\
             fn parse2(self) -> Result<T> { let _ = self; Err(()) }\n\
         }\n\
         pub struct Attribute { pub v: u32 }\n\
         impl Attribute {\n\
             pub fn parse_args_with<F: Parser>(&self, parser: F) -> Result<F::Output> {\n\
                 let _ = parser; Err(())\n\
             }\n\
         }\n",
    );
    let image = std::fs::read_to_string(dir.join("out").join("libdep.rmeta")).expect("the image");
    assert!(image.contains("method\tAttribute\tparse_args_with\t"), "the method is carried:\n{image}");
    assert!(
        image.contains("Result<assoc:Parser#Output#param:0,()>"),
        "its return keeps the parameter's projection:\n{image}"
    );
    assert!(!image.contains("withheld\tAttribute::parse_args_with"), "not withheld:\n{image}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A `pub use` of a type the **compiler ships** is one every crate this build
/// compiles already has: the image carries the absolute path rather than the
/// declaration, and the dependent walks it in its own tree. serde_core's
/// `__private::Result` is `pub use crate::lib::result::Result`, re-exported out of
/// `std::result`, and 147 of serde_json's errors were one return type that named it
/// through `::serde_core`.
#[test]
fn a_reexported_shipped_type_crosses_the_image() {
    let dir = scratch("reexport-shipped");
    compile_dependency(
        &dir,
        "pub mod private {\n    pub use ::std::result::Result;\n}\n\
         pub fn half(x: u8) -> u8 { x / 2 }\n",
    );
    let (code, stderr) = compile_dependent(
        &dir,
        "trait Packed<'a> { type E; }\n\
         struct N;\n\
         impl<'a> Packed<'a> for N { type E = u8; }\n\
         fn seven<'a>(_n: &N) -> ::dep::private::Result<u8, <N as Packed<'a>>::E> { Ok(dep::half(14)) }\n\
         fn main() { println!(\"{:?}\", seven(&N)); }\n",
    );
    assert_eq!(code, Some(0), "a re-exported shipped type is nameable:\n{stderr}");
    let output = Command::new(dir.join("out").join("app")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "Ok(7)\n", "the value crosses");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A `main` that returns a `Result`: rustc ends such a program through
/// `impl<E: Debug> Termination for Result<(), E>` — the body runs, and an `Err`
/// is printed as `Error: {e:?}` on stderr with status 1. Both arms are pinned
/// here, at the process boundary and inside a doc fence, because that fence is
/// where the shape is reached first: every `cargo test` whose example opens with
/// `fn main() -> Result<..>` runs it.
#[test]
fn a_result_main_reports_the_way_rustc_ends_one() {
    let dir = scratch("result-main");
    let ok = dir.join("ok.rs");
    std::fs::write(
        &ok,
        "fn main() -> Result<(), String> {\n    println!(\"ran\");\n    Ok(())\n}\n",
    )
    .expect("the crate");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "ok".as_ref(),
        "--edition=2024".as_ref(),
        "--emit=link".as_ref(),
        "--out-dir".as_ref(),
        dir.as_os_str(),
        ok.as_os_str(),
    ]);
    assert_eq!(code, Some(0), "a `Result` main compiles:\n{stderr}");
    let output = Command::new(dir.join("ok")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "ran\n", "the body ran");
    assert_eq!(output.status.code(), Some(0), "`Ok` is status 0");

    let err = dir.join("err.rs");
    std::fs::write(
        &err,
        "fn main() -> Result<(), String> {\n    println!(\"before\");\n    Err(\"boom\".to_string())\n}\n",
    )
    .expect("the crate");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "err".as_ref(),
        "--edition=2024".as_ref(),
        "--emit=link".as_ref(),
        "--out-dir".as_ref(),
        dir.as_os_str(),
        err.as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the `Err` arm compiles too:\n{stderr}");
    let output = Command::new(dir.join("err")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "before\n", "the body's own output comes first");
    // rustc's `Termination` prints the error's `Debug`, quotes included, on stderr.
    assert_eq!(String::from_utf8_lossy(&output.stderr), "Error: \"boom\"\n", "the report is rustc's");
    assert_eq!(output.status.code(), Some(1), "and the status is the report's");

    // Inside a doc fence, where the wall was: rustc runs this fence and reports
    // `ok` for the `Ok` arm, `FAILED` for the `Err` one, with the program's own
    // stderr under the row.
    std::fs::write(
        dir.join("doc.rs"),
        "/// ```\n\
         /// fn main() -> Result<(), String> {\n\
         ///     println!(\"fence\");\n\
         ///     Ok(())\n\
         /// }\n\
         /// ```\n\
         pub fn ok_fence() {}\n\
         \n\
         /// ```\n\
         /// fn main() -> Result<(), String> {\n\
         ///     Err(\"fence boom\".to_string())\n\
         /// }\n\
         /// ```\n\
         pub fn err_fence() {}\n",
    )
    .expect("the crate");
    let (_, stdout, stderr) = run(&[
        "--edition=2024".as_ref(),
        "--test".as_ref(),
        dir.join("doc.rs").as_os_str(),
        "--test-run-directory".as_ref(),
        dir.as_os_str(),
    ]);
    assert!(stdout.contains(" - ok_fence (line 1) ... ok"), "a fence whose `main` succeeds passes:\n{stdout}{stderr}");
    assert!(stdout.contains(" - err_fence (line 9) ... FAILED"), "and one that reports fails, as rustdoc fails it:\n{stdout}");
    assert!(stdout.contains("Error: \"fence boom\""), "with rustc's report as the reason:\n{stdout}");
    assert!(stdout.contains("test result: FAILED. 1 passed; 1 failed"), "the summary counts both:\n{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The two return types this build does not end a program with still carry
/// rustc's code and its sentence: `Error` is E0277 either way, and the wording
/// names what rustc names — `Termination`, and the payload for a `Result` whose
/// `()` arm is missing.
#[test]
fn a_main_return_type_rustc_refuses_is_refused_with_its_sentence() {
    let dir = scratch("result-main-refused");
    let payload = dir.join("payload.rs");
    std::fs::write(&payload, "fn main() -> Result<i64, String> { Ok(1) }\n").expect("the crate");
    let (code, _, stderr) = run(&[
        "--edition=2024".as_ref(),
        "--emit=metadata".as_ref(),
        "--out-dir".as_ref(),
        dir.as_os_str(),
        payload.as_os_str(),
    ]);
    assert_eq!(code, Some(1), "rustc refuses `Result<i64, _>`:\n{stderr}");
    assert!(stderr.contains("E0277"), "as E0277:\n{stderr}");
    assert!(stderr.contains("the trait bound `i64: Termination` is not satisfied"), "naming the payload's bound:\n{stderr}");

    let not_debug = dir.join("not_debug.rs");
    std::fs::write(&not_debug, "struct NoDebug;\nfn main() -> Result<(), NoDebug> { Err(NoDebug) }\n").expect("the crate");
    let (code, _, stderr) = run(&[
        "--edition=2024".as_ref(),
        "--emit=metadata".as_ref(),
        "--out-dir".as_ref(),
        dir.as_os_str(),
        not_debug.as_os_str(),
    ]);
    assert_eq!(code, Some(1), "an error that is not `Debug` cannot be reported:\n{stderr}");
    assert!(stderr.contains("the trait bound `NoDebug: Debug` is not satisfied"), "and the bound is named:\n{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A fence that divides by zero and lets rustdoc **run** it is a *failed* fence, and
/// both stages say so: rustdoc compiles doctests with the deny-by-default
/// `unconditional_panic` lint in force, so `cargo test --doc` prints `error: this
/// operation will panic at runtime` and `Couldn't compile the test` on rustc 1.100,
/// and this stage refuses the fence with the same sentence under `BUSTY003`, its name
/// for that lint (`conformance/corpus/README.md`). Answering `ok` here would be a
/// verdict about a program rustc never built.
///
/// The `no_run` spelling of the same fence is the opposite case, and it is pinned in
/// `a_rustdoc_doc_test_line_runs_every_fence`: rustdoc allows that lint for a fence it
/// will not run, so `let n: i64 = 1 / 0;` under `no_run` is `ok` there, and the stage
/// now compiles it with the same allowance. The line between the two is the `no_run`
/// word, not the division.
///
/// Two neighbouring facts, so the next reader does not take this pin for more than
/// it holds. **The lint is not reachable from a fence's attribute at all**: an inner
/// attribute written in a snippet is a parse refusal here — `#![allow(..)]` alone,
/// with no division in the fence, is `BUSTY002: expected square brackets` — and the
/// stage refuses `-A` on its line outright (`-A` is "not a flag this doc-test stage
/// understands", exit 2), because a flag that can change what a snippet means has
/// to take effect or be named. So the two stages cannot be compared
/// through that path: allowing the lint is a *compiler-level* observation, where
/// rustc downgrades the error to a panic (exit 101, with a message) and this build
/// traps with an illegal instruction (status 132, no message). Both fail, which is
/// what this test holds. A crate-level `#![allow]` is accepted and emits nothing
/// (measured on a file, where `1 / 0` is still `BUSTY003`), so a stage that hoists a
/// fence's attributes — #473 — reaches the same refusal rather than a downgrade.
#[test]
fn a_fence_that_divides_by_zero_fails_in_both_stages() {
    let dir = scratch("doctest-divide-by-zero");
    std::fs::create_dir_all(dir.join("out")).expect("an output directory");
    std::fs::write(
        dir.join("z.rs"),
        "/// ```\n\
         /// let never: i64 = 1 / 0;\n\
         /// let _ = never;\n\
         /// ```\n\
         pub fn zero() {}\n",
    )
    .expect("the crate");
    let (code, stdout, stderr) = run(&[
        "--edition=2024".as_ref(),
        "--test".as_ref(),
        dir.join("z.rs").as_os_str(),
        "--test-run-directory".as_ref(),
        dir.as_os_str(),
    ]);
    assert_eq!(code, Some(1), "the stage fails a fence it could not build:\n{stdout}{stderr}");
    assert!(stdout.contains(" - zero (line 1) ... FAILED"), "a zero divisor is a failure, not a pass:\n{stdout}");
    assert!(
        stdout.contains("this operation will panic at runtime"),
        "the refusal carries rustc's sentence for the lint:\n{stdout}"
    );
    assert!(stdout.contains("test result: FAILED. 0 passed; 1 failed"), "the summary counts it:\n{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// An `impl` of a **dependency's** trait, in a dependent: the block's methods and
/// associated types are judged against the declaration the image carried.
///
/// The image writes a trait's methods as names, the ones it provides a body for,
/// its associated types, and whether the defining crate read the declaration whole.
/// Before that, the dependent's `impl` was judged against an empty member list: an
/// `impl Serializer for Json` over `serde_core` was 51 `E0407`s and 9 `E0437`s for
/// the methods and bindings the declaration does name. The three rulings are pinned
/// here — a member is accepted, a name the declaration never wrote is `E0407`, and a
/// required method the block leaves out is `E0046`, while a *provided* one it leaves
/// out is not.
#[test]
fn an_impl_of_a_dependencys_trait_is_judged_against_its_declaration() {
    let dir = scratch("foreign-trait-impl");
    compile_dependency(
        &dir,
        "pub trait Shape {\n\
             type Unit;\n\
             fn area(&self) -> i64;\n\
             fn scale<X: Copy>(&self, by: X) -> i64;\n\
             fn name(&self) -> i64 { 3 }\n\
         }\n\
         pub struct Square { pub side: i64 }\n",
    );
    let (code, stderr) = compile_dependent(
        &dir,
        "use dep::Shape;\n\
         struct Box2 { w: i64 }\n\
         impl Shape for Box2 {\n\
             type Unit = i64;\n\
             fn area(&self) -> i64 { self.w * self.w }\n\
             fn scale<X: Copy>(&self, _by: X) -> i64 { self.w }\n\
         }\n\
         fn main() { let b = Box2 { w: 4 }; println!(\"{} {}\", b.area(), b.area()); }\n",
    );
    assert_eq!(code, Some(0), "a dependency's declaration judges the block's members:\n{stderr}");
    let output = Command::new(dir.join("out").join("app")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "16 16\n", "the block's own method runs");

    // A name the declaration never wrote is still `E0407`, and one it *requires*
    // but the block left out is `E0046` — the provided method it may leave out.
    let (code, stderr) = compile_dependent(
        &dir,
        "use dep::Shape;\n\
         struct B2 { w: i64 }\n\
         impl Shape for B2 {\n\
             type Unit = i64;\n\
             fn area(&self) -> i64 { self.w }\n\
             fn extra(&self) -> i64 { 1 }\n\
         }\n\
         fn main() { let b = B2 { w: 4 }; println!(\"{}\", b.area()); }\n",
    );
    assert_ne!(code, Some(0), "a name the declaration never wrote:\n{stderr}");
    assert!(stderr.contains("method `extra` is not a member of trait `Shape`"), "E0407 names it:\n{stderr}");
    assert!(stderr.contains("not all trait items implemented, missing: `scale` of trait `Shape`"), "E0046 names the required one:\n{stderr}");
    assert!(!stderr.contains("missing: `name`"), "and not the provided one:\n{stderr}");

    // An associated type the declaration does not name is `E0437`, and one it names
    // is nameable as a projection from the dependent.
    let (code, stderr) = compile_dependent(
        &dir,
        "use dep::Shape;\n\
         struct B3 { w: i64 }\n\
         impl Shape for B3 { type Size = i64; fn area(&self) -> i64 { 1 } fn scale<X: Copy>(&self, _b: X) -> i64 { 1 } }\n\
         fn main() { }\n",
    );
    assert_ne!(code, Some(0), "a type the declaration never named:\n{stderr}");
    assert!(stderr.contains("type `Size` is not a member of trait `Shape`"), "E0437 names it:\n{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The three shapes the serde_core brief named, each as a program.
///
/// 1. `Ref<dyn …>` as a `?Sized` generic argument: an associated function whose
///    return names the impl's own parameter is settled by the caller's expectation
///    before its arguments are checked, and read from the signature again once the
///    arguments have settled it. Before that the call answered `Ref<{generic}>` and
///    `let r: Ref<'_, dyn Debug> = Ref::new(d)` was an `E0308` for a program rustc
///    builds — while the free-function spelling of the same shape landed.
/// 2. `Cow<'a, str>` behind a reference: a method reached through a user `Deref` on
///    a receiver that is *already* a reference is reborrowed (`&*r`), not borrowed
///    (`&r`). `&r` handed `Cow::deref` the address of the reference, so its `match
///    self` read the variant tag out of the pointer's bytes: `c.len()` answered a
///    stack address and the inlined `deref` reached an unreachable block.
/// 3. The `Option<T>` arms: `Option` of a type parameter, as a return type of a
///    generic trait method and as a generic function's parameter.
#[test]
fn the_three_serde_shapes_compile_and_print_what_rustc_prints() {
    let dir = scratch("serde-shapes");
    let program = "\
use std::borrow::Cow;\n\
use std::fmt::Debug;\n\
use std::marker::PhantomData;\n\
use std::ops::Deref;\n\
\n\
struct Ref2<'a, T: ?Sized> { m: PhantomData<&'a T> }\n\
impl<'a, T: ?Sized> Ref2<'a, T> { fn new(v: &'a T) -> Ref2<'a, T> { let _ = v; Ref2 { m: PhantomData } } }\n\
struct W;\n\
impl Debug for W { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, \"W\") } }\n\
fn takes(_r: Ref2<'_, dyn Debug>) -> i64 { 1 }\n\
\n\
struct Wrap { s: String }\n\
impl Deref for Wrap { type Target = str; fn deref(&self) -> &str { self.s.as_str() } }\n\
fn through_ref(w: &Wrap) -> usize { w.len() }\n\
\n\
trait Acc { fn next_element<T>(&mut self) -> Option<T>; }\n\
struct A;\n\
impl Acc for A { fn next_element<T>(&mut self) -> Option<T> { None } }\n\
fn pick<T>(o: Option<T>) -> Option<T> { o }\n\
\n\
fn main() {\n\
    let w = W;\n\
    let d: &dyn Debug = &w;\n\
    let r: Ref2<'_, dyn Debug> = Ref2::new(d);\n\
    println!(\"one {}\", takes(r));\n\
    let cow: Cow<'static, str> = Cow::Borrowed(\"hi\");\n\
    let rc: &Cow<'static, str> = &cow;\n\
    println!(\"two {}\", rc.len());\n\
    let wrap = Wrap { s: \"four\".to_string() };\n\
    println!(\"two-deref {}\", through_ref(&wrap));\n\
    let mut a = A;\n\
    let none: Option<u8> = a.next_element();\n\
    println!(\"three {} {} {}\", pick(Some(5u8)).is_some(), pick::<u8>(None).is_none(), none.is_some());\n\
}\n";
    std::fs::write(dir.join("main.rs"), program).expect("the program");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "app".as_ref(),
        "--edition=2024".as_ref(),
        "--out-dir".as_ref(),
        dir.as_os_str(),
        dir.join("main.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the three shapes compile:\n{stderr}");
    let output = Command::new(dir.join("app")).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "one 1\ntwo 2\ntwo-deref 4\nthree true true false\n",
        "and print what rustc prints"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// An inherent method declared in a generic `impl` crosses the image and infers
/// the impl parameter from the receiver.
#[test]
fn a_generic_inherent_impl_method_is_callable() {
    let (code, stderr, binary) = compile_pair(
        "generic-inherent",
        "pub struct W<T> { pub v: T }\nimpl<T> W<T> { pub fn get(&self) -> &T { &self.v } }\n",
        "fn main() { let w = dep::W { v: 7u64 }; println!(\"{}\", *w.get()); }\n",
    );
    assert_eq!(code, Some(0), "a generic inherent method crosses and runs:\n{stderr}");
    let output = Command::new(&binary).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "7\n");
}

/// An inherent method on a const-generic application in a dependency resolves
/// on the matching instance.
#[test]
fn a_const_generic_inherent_impl_method_is_callable() {
    let (code, stderr, binary) = compile_pair(
        "const-generic-inherent",
        "pub struct HasIterator<const B: bool>(pub ());\n\
         impl HasIterator<true> { pub fn yes(&self) -> u32 { 1 } }\n",
        "fn main() { let h = dep::HasIterator::<true>(()); println!(\"{}\", h.yes()); }\n",
    );
    assert_eq!(code, Some(0), "a const-generic inherent method crosses and runs:\n{stderr}");
    let output = Command::new(&binary).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "1\n");
}

/// A turbofish on a dependency type's associated function resolves against the
/// concrete application, not only the bare template.
#[test]
fn a_dependency_associated_function_accepts_a_type_turbofish() {
    let (code, stderr, binary) = compile_pair(
        "assoc-turbofish",
        "pub struct P<T>(pub T);\n\
         impl<T> P<T> { pub fn new(v: T) -> Self { P(v) } }\n",
        "fn main() { let p = dep::P::<u32>::new(5); println!(\"{}\", p.0); }\n",
    );
    assert_eq!(code, Some(0), "an associated function turbofish crosses and runs:\n{stderr}");
    let output = Command::new(&binary).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "5\n");
}

/// A dependency's const-generic function carries the const parameter kind, so a
/// written value is accepted rather than read as a type argument.
#[test]
fn a_dependency_const_generic_function_accepts_a_value() {
    let (code, stderr, binary) = compile_pair(
        "const-generic-function",
        "pub fn plain<const B: bool>() -> u32 { 7 }\n",
        "fn main() { println!(\"{} {}\", dep::plain::<true>(), dep::plain::<false>()); }\n",
    );
    assert_eq!(code, Some(0), "a const-generic function crosses and runs:\n{stderr}");
    let output = Command::new(&binary).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "7 7\n");
}

/// A carried generic method whose body resolves `Into::into` with a parameter
/// argument must not let the conversion fallback choose an open impl.
#[test]
fn a_dependency_generic_method_with_nested_impl_into_is_callable() {
    let (code, stderr, binary) = compile_pair(
        "generic-nested-into",
        "use std::ffi::OsString;\n\
         pub struct RawArgs { pub items: Vec<OsString> }\n\
         pub struct Cursor { pub cursor: usize }\n\
         impl RawArgs {\n\
             pub fn insert(&mut self, cursor: &Cursor, insert_items: impl IntoIterator<Item = impl Into<OsString>>) {\n\
                 self.items.splice(cursor.cursor..cursor.cursor, insert_items.into_iter().map(Into::into));\n\
             }\n\
         }\n",
        "fn main() {\n\
             if false {\n\
                 let mut raw = dep::RawArgs { items: Vec::new() };\n\
                 let cursor = dep::Cursor { cursor: 0 };\n\
                 let command = \"hi\".to_owned();\n\
                 raw.insert(&cursor, [&command]);\n\
             }\n\
             println!(\"ok\");\n\
         }\n",
    );
    assert_eq!(code, Some(0), "a carried generic conversion method crosses:\n{stderr}");
    let output = Command::new(&binary).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "ok\n");
}

#[test]
fn a_crate_reexports_its_own_enum_variants() {
    let dir = scratch("enum-variant-reexport");
    compile_dependency(
        &dir,
        "pub enum Mine { A(i32), B }\n\
         impl Mine {\n\
             pub fn value(&self) -> i32 { match self { Mine::A(x) => *x, Mine::B => 0 } }\n\
         }\n\
         pub use Mine::{A, B};\n",
    );
    let (code, stderr) = compile_dependent(
        &dir,
        "fn main() {\n\
             let a = dep::A(4);\n\
             let b = dep::B;\n\
             println!(\"{} {}\", a.value(), b.value());\n\
         }\n",
    );
    assert_eq!(code, Some(0), "re-exported enum variants bind in a dependent:\n{stderr}");
    let output = Command::new(dir.join("out").join("app")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "4 0\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A generic impl whose self type is a scalar crosses the image: serde's
/// `impl<'de, E> IntoDeserializer<'de, E> for u64` is what lets a dependent prove
/// `<u64 as IntoDeserializer>::Deserializer: Deserializer`, and a generic impl
/// published only for container self types left the obligation unanswered.
#[test]
fn a_generic_impl_on_a_scalar_crosses_the_image() {
    let (code, stderr, app) = compile_pair(
        "scalar-generic-impl",
        "pub trait Conv<'de, E> {\n\
             type Out: Copy;\n\
             fn get(self) -> u8;\n\
         }\n\
         impl<'de, E> Conv<'de, E> for u64 {\n\
             type Out = u32;\n\
             fn get(self) -> u8 { 1 }\n\
         }\n",
        "trait Ident<'de, E> {\n\
             type Out: Copy;\n\
             fn from(self) -> Self::Out;\n\
         }\n\
         impl<'de, E> Ident<'de, E> for u64 {\n\
             type Out = <u64 as dep::Conv<'de, E>>::Out;\n\
             fn from(self) -> Self::Out { loop {} }\n\
         }\n\
         fn main() { println!(\"ok\"); }\n",
    );
    assert_eq!(code, Some(0), "the scalar's generic impl answers the projection's bound:\n{stderr}");
    let output = Command::new(app).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "ok\n");
}
