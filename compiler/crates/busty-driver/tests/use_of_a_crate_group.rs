//! A `use` that names a crate's own root: `use dep;` and `use dep::{self, item}`.
//!
//! rustc's extern prelude is not an item of the crate root, so importing a
//! dependency under the name it already answers to binds nothing and collides with
//! nothing — at the crate root and below it alike. This build models each
//! `--extern` crate as a module *of* the crate root, which made the two spellings
//! answer as the shapes they are not: at the root, `E0255` against the module the
//! image had just put there; in a submodule — where a dependency's own
//! `src/writer.rs` writes it — `E0432`, because the leaf looked for the crate
//! among the submodule's children.
//!
//! Every accepted program is built and run here, and stdout is compared with the
//! same source compiled by rustc, so the shapes are pinned to a reference and not
//! to this build's own history.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn rustc() -> String {
    match std::env::var("RUSTC") {
        Ok(named) if Path::new(&named) != bustc() => named,
        _ => "rustc".to_owned(),
    }
}

fn scratch(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("bustc-crate-group-{}-{name}-{nanos}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

const DEP: &str = "pub fn seven() -> i32 {\n    7\n}\npub struct Marker;\n";

/// Build `dep` and the program with `compiler`, then run the program.
fn build_and_run(dir: &Path, compiler: &Path, source: &str) -> Output {
    let out = dir.join("out");
    if !out.is_dir() {
        std::fs::create_dir_all(&out).expect("an output directory");
    }
    let dep = dir.join("dep.rs");
    let app = dir.join("app.rs");
    std::fs::write(&dep, DEP).expect("the dependency");
    std::fs::write(&app, source).expect("the program");
    let built = Command::new(compiler)
        .args(["--crate-name", "dep", "--edition=2021", "--crate-type=lib"])
        .arg("--emit=dep-info,metadata,link")
        .arg("--out-dir")
        .arg(&out)
        .arg(&dep)
        .output()
        .expect("the dependency builds");
    assert!(
        built.status.success(),
        "the dependency compiled:\n{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let extern_arg = format!("dep={}", out.join("libdep.rlib").display());
    let built = Command::new(compiler)
        .args(["--crate-name", "app", "--edition=2021", "--crate-type=bin"])
        .arg("--emit=link")
        .arg("--out-dir")
        .arg(&out)
        .arg("--extern")
        .arg(&extern_arg)
        .arg(&app)
        .output()
        .expect("the program builds");
    if !built.status.success() {
        return built;
    }
    Command::new(out.join("app")).output().expect("the program runs")
}

/// Each shape compiles, and its stdout is the reference's to the byte.
fn agrees(name: &str, source: &str) {
    let ours = scratch(name);
    let theirs = scratch(&format!("{name}-rustc"));
    let reference = build_and_run(&theirs, Path::new(&rustc()), source);
    assert!(
        reference.status.success(),
        "{name}: rustc refuses the reference program, so nothing is being compared:\n{}",
        String::from_utf8_lossy(&reference.stderr)
    );
    let built = build_and_run(&ours, &bustc(), source);
    assert!(
        built.status.success(),
        "{name}: this build refused a program rustc accepts:\n{}",
        String::from_utf8_lossy(&built.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&reference.stdout),
        "{name}: stdout differs from rustc's"
    );
    let _ = std::fs::remove_dir_all(&ours);
    let _ = std::fs::remove_dir_all(&theirs);
}

#[test]
fn a_use_group_at_the_crate_root_names_the_crate_and_its_items() {
    agrees(
        "root-group",
        "use dep::{self, seven, Marker};\n\nfn main() {\n    let _m = Marker;\n    println!(\"{} {}\", dep::seven(), seven());\n}\n",
    );
}

#[test]
fn a_use_group_below_the_crate_root_still_reaches_the_crate() {
    agrees(
        "module-group",
        "mod host {\n    use dep::{self, seven};\n    pub fn go() -> i32 {\n        seven() + dep::seven()\n    }\n}\n\nfn main() {\n    println!(\"{}\", host::go());\n}\n",
    );
}

#[test]
fn a_plain_use_of_a_crate_at_and_below_the_root() {
    agrees(
        "plain-root",
        "use dep;\n\nfn main() {\n    println!(\"{}\", dep::seven());\n}\n",
    );
    agrees(
        "plain-module",
        "mod host {\n    use dep;\n    pub fn go() -> i32 {\n        dep::seven()\n    }\n}\n\nfn main() {\n    println!(\"{}\", host::go());\n}\n",
    );
}

/// A module the crate *declares* under the name really is `E0255`: the exemption
/// is for a crate's own root, not for a name the crate holds.
#[test]
fn a_declared_module_named_like_the_crate_is_still_refused() {
    let dir = scratch("declared");
    let built = build_and_run(
        &dir,
        &bustc(),
        "mod dep {\n    pub fn seven() -> i32 {\n        1\n    }\n}\nuse dep::{self};\n\nfn main() {\n    println!(\"{}\", dep::seven());\n}\n",
    );
    assert!(!built.status.success(), "the build stops");
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(stderr.contains("E0255"), "with rustc's code for the collision:\n{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}
