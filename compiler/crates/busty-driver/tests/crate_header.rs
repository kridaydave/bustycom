//! A crate's header, at the process boundary: what the operator sees.
//!
//! The unit tests in `pipeline.rs` read the session's diagnostics; this one runs the
//! binary and reads stderr, because the contract is that an accepted-and-ignored
//! attribute is *said out loud to whoever ran the build* — and nothing else checks
//! that `emit` keeps writing warnings. It also covers the module-file header, which
//! had no test while the header was refused as a class.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-header-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// `(exit code, stderr)` for one crate compiled as a library, human-readable
/// diagnostics, no object written.
fn compile(dir: &PathBuf) -> (Option<i32>, String) {
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let output = Command::new(bustc())
        .args(["--crate-name", "header", "--edition=2024", "--crate-type", "lib", "--emit=metadata"])
        .arg("--out-dir")
        .arg(&out)
        .arg(dir.join("lib.rs"))
        .output()
        .expect("bustc runs");
    (output.status.code(), String::from_utf8_lossy(&output.stderr).into_owned())
}

#[test]
fn an_ignored_header_attribute_reaches_the_operator() {
    // `#![no_std]` is the one this build cannot honour — its prelude is present in
    // every crate — so it is the one that must never be silent.
    let dir = scratch("no-std");
    std::fs::write(
        dir.join("lib.rs"),
        "#![doc(html_root_url = \"https://docs.rs/header/1.0.0\")]\n#![no_std]\n#![allow(clippy::must_use_candidate)]\n\npub fn one() -> u8 { 1 }\n",
    )
    .expect("the crate");
    let (code, stderr) = compile(&dir);
    assert_eq!(code, Some(0), "the header is accepted:\n{stderr}");
    for named in ["#![no_std]", "#![allow]"] {
        assert!(
            stderr.contains(named),
            "an ignored attribute is said out loud to the operator; `{named}` is missing from:\n{stderr}"
        );
    }
    assert!(stderr.contains("accepted and not emitted"), "the warning says what it did:\n{stderr}");
    assert!(!stderr.contains("#![doc]"), "a doc attribute decides nothing and is not carried:\n{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_refused_header_attribute_points_at_the_line_it_is_on() {
    let dir = scratch("header");
    // `#![cfg(…)]` is honoured now, so the attribute that still has to be refused
    // by name is one nobody has classified.
    std::fs::write(dir.join("lib.rs"), "#![not_a_real_attribute]\n\npub fn one() -> u8 { 1 }\n").expect("the crate");
    let (code, stderr) = compile(&dir);
    assert_eq!(code, Some(1), "an unknown header attribute is refused:\n{stderr}");
    assert!(stderr.contains("BUSTY002"), "the refusal is coded:\n{stderr}");
    assert!(stderr.contains("`#![not_a_real_attribute]`"), "the refusal names the attribute:\n{stderr}");
    assert!(stderr.contains("lib.rs:1"), "the refusal has a location, not a dummy span:\n{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_module_files_header_is_classified_like_the_roots() {
    let dir = scratch("module");
    std::fs::write(dir.join("lib.rs"), "mod m;\n\npub fn one() -> u8 { m::two() }\n").expect("the root file");
    std::fs::write(dir.join("m.rs"), "#![allow(dead_code)]\n\npub fn two() -> u8 { 2 }\n").expect("the module file");
    let (code, stderr) = compile(&dir);
    assert_eq!(code, Some(0), "a lint attribute in a module file is accepted:\n{stderr}");
    assert!(stderr.contains("in the file of module `m`"), "and said out loud where it was:\n{stderr}");

    // `#![cfg(…)]` in a module file is honoured the same way the root's is: the
    // module exists and has no items, so the call to `m::two` is what fails.
    std::fs::write(dir.join("m.rs"), "#![cfg(any())]\n\npub fn two() -> u8 { 2 }\n").expect("the module file");
    let (code, stderr) = compile(&dir);
    assert_eq!(code, Some(1), "a gated-off module file leaves the module empty:\n{stderr}");
    assert!(stderr.contains("two"), "the call to the missing item is what fails:\n{stderr}");
    assert!(!stderr.contains("BUSTY002"), "the header is decided, not refused:\n{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}
