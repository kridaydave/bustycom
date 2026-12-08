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
    let dir = std::env::temp_dir().join(format!("bustc-cargo-{}-{name}", std::process::id()));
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
        "struct Helper { x: i64 }\n\
         pub struct Pub { helper: Helper, pub x: i64 }\n\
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
        stderr.contains("the public type `Pub` is not in this crate's metadata image"),
        "the withheld type is said out loud in the crate's own build:\n{stderr}"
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
    assert_eq!(code, Some(0), "a private field type does not make the image unreadable:\n{stderr}");
    let output = Command::new(out.join("app")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "5\n");
    let _ = std::fs::remove_dir_all(&dir);
}
