//! An `extern crate` item below the crate root binds the crate's name where it is written.
//!
//! rustc accepts `mod m { extern crate std; use std::path::PathBuf; }` in any module: the
//! item introduces the name in its module, and the crate's own paths reach `std` from
//! anywhere. This build refused every one of those shapes with
//! `E0433 can't find crate for 'std'` — the binding pass looked for the name in the
//! declaring module, and on failing that consulted a table of *hidden* module names that
//! held only `alloc` and `proc_macro`. `std` and `core` are spliced beside the crate root
//! under their own names, so an item at the root took the "already a child" exit and only
//! an item in a module ever reached the table, where neither name was in it.
//!
//! The same fall-through refused `mod m { extern crate some_dependency; }`, because a
//! `--extern` crate is a module at the crate root and not one of the two hidden names.
//! Both are covered here, and the refusals say what must still refuse: an alias that
//! leaked out of its module, and a crate nothing passed to the build.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-extern-crate-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Build one program and run it: `(stdout, stderr)`.
fn build_and_run(source: &str, name: &str) -> (String, String) {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("the compiler runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(built.status.success(), "the compiler refused the program:\n{stderr}");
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

/// Build one program and return `(succeeded, stderr)`.
fn build(source: &str, name: &str) -> (bool, String) {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("the compiler runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    (built.status.success(), stderr)
}

/// The three-line reduction from the report, asked for at two depths.
#[test]
fn a_module_scoped_extern_crate_std_resolves() {
    let source = "\
mod holder {
    extern crate std;
    use std::path::PathBuf;
    pub fn f() -> PathBuf { PathBuf::from(\"/a/b\") }
}
mod deep {
    pub mod deeper {
        extern crate std;
        use std::path::PathBuf;
        pub fn g() -> PathBuf { PathBuf::from(\"/x/y\") }
    }
}
fn main() {
    println!(\"{}\", holder::f().display());
    println!(\"{}\", deep::deeper::g().display());
}
";
    let (stdout, stderr) = build_and_run(source, "std");
    assert_eq!(stdout, "/a/b\n/x/y\n", "the program printed rustc's bytes:\n{stderr}");
}

/// The control the wall was measured against: `alloc` in a module already bound.
#[test]
fn the_alloc_extern_crate_still_binds_in_a_module() {
    let source = "\
mod holder {
    extern crate alloc;
    use alloc::vec::Vec;
    pub fn f() -> Vec<u8> { let mut v: Vec<u8> = Vec::new(); v.push(7); v }
}
fn main() { println!(\"{}\", holder::f()[0]); }
";
    let (stdout, stderr) = build_and_run(source, "alloc");
    assert_eq!(stdout, "7\n", "the program printed rustc's bytes:\n{stderr}");
}

/// `extern crate std as s;` binds `s`, so the alias is the name the module may use.
#[test]
fn a_renamed_extern_crate_binds_its_alias() {
    let source = "\
mod holder {
    extern crate std as s;
    use s::path::PathBuf;
    pub fn f() -> PathBuf { PathBuf::from(\"/a/b\") }
}
fn main() { println!(\"{}\", holder::f().display()); }
";
    let (stdout, stderr) = build_and_run(source, "renamed");
    assert_eq!(stdout, "/a/b\n", "the program printed rustc's bytes:\n{stderr}");
}

/// The direction the fix must not take: the alias is the declaring module's name only.
#[test]
fn a_renamed_alias_is_not_visible_outside_its_module() {
    let source = "\
mod holder {
    extern crate std as s;
}
fn main() { println!(\"{}\", s::path::PathBuf::from(\"/a/b\").display()); }
";
    let (ok, stderr) = build(source, "alias-outside");
    assert!(!ok, "a path through an alias outside its module resolved:\n{stderr}");
    assert!(stderr.contains("E0433"), "the refusal is a resolution failure:\n{stderr}");
    assert!(stderr.contains("`s`"), "the refusal names the unresolvable path:\n{stderr}");
}

/// A crate nothing passed to the build is still refused, by name.
#[test]
fn an_extern_crate_outside_the_graph_is_still_refused() {
    let source = "\
mod holder {
    extern crate nosuchcrate;
    use nosuchcrate::Thing;
    pub fn f() -> Thing { Thing }
}
fn main() { let _ = holder::f(); }
";
    let (ok, stderr) = build(source, "outside-graph");
    assert!(!ok, "a crate that is not in the graph resolved:\n{stderr}");
    assert!(stderr.contains("can't find crate for `nosuchcrate`"), "rustc's sentence:\n{stderr}");
}

/// A `--extern` dependency is a module at the crate root, and a module-scoped item for one
/// binds it exactly as the shipped `std` is bound.
#[test]
fn a_module_scoped_extern_crate_of_a_dependency_resolves() {
    let dir = scratch("dependency");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let lib = dir.join("libdep.rs");
    std::fs::write(&lib, "pub fn add(a: u8, b: u8) -> u8 { a + b }\n").expect("the dependency");
    let built = Command::new(bustc())
        .args(["--crate-name", "dep", "--edition=2021", "--crate-type", "lib", "--emit=link,metadata"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&lib)
        .output()
        .expect("the compiler runs");
    assert!(
        built.status.success(),
        "the dependency did not build:\n{}",
        String::from_utf8_lossy(&built.stderr)
    );

    let source = "\
mod holder {
    extern crate dep;
    use dep::add;
    pub fn f() -> u8 { add(1, 2) }
}
fn main() { println!(\"{}\", holder::f()); }
";
    let main = dir.join("main.rs");
    std::fs::write(&main, source).expect("the program");
    let exe = dir.join("out/probe");
    let consumer = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--extern")
        .arg(format!("dep={}", out.join("libdep.rlib").display()))
        .arg("--out-dir")
        .arg(&out)
        .arg(&main)
        .output()
        .expect("the compiler runs");
    let stderr = String::from_utf8_lossy(&consumer.stderr).into_owned();
    assert!(consumer.status.success(), "the consumer did not build:\n{stderr}");
    let ran = Command::new(&exe).output().expect("the program runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "3\n");
}

/// The root's own item keeps working, which is the shape the wall hid behind.
#[test]
fn an_extern_crate_at_the_crate_root_still_binds() {
    let mut source = String::from("extern crate std;\n");
    source.push_str("fn main() { println!(\"{}\", std::path::PathBuf::from(\"/a/b\").display()); }\n");
    let (stdout, stderr) = build_and_run(&source, "root");
    assert_eq!(stdout, "/a/b\n", "the program printed rustc's bytes:\n{stderr}");
}
