//! What each `--crate-type` writes, at the process boundary.
//!
//! `--print file-names` promises cargo one name per crate type, and cargo builds
//! that name from the probe and looks for exactly it. So the file written has to be
//! *that* name and *that* kind: a `dylib`, a `cdylib` and a `proc-macro` crate are
//! shared objects a loader can `dlopen`, and a library, an `rlib` and a `staticlib`
//! are `ar` archives a link line reads. A shared object written as an archive — or
//! an archive under a `.so` name — is a file nothing can use, and neither the type
//! checker nor the code generator can see it: it only exists once the linker has
//! run.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-artifacts-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// The names `--print file-names` promised for one crate type, in order.
fn promised(dir: &Path, crate_type: &str) -> Vec<String> {
    let output = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", crate_type, "--print=file-names"])
        .arg(dir.join("lib.rs"))
        .output()
        .expect("bustc runs");
    assert!(output.status.success(), "`--print file-names` failed for {crate_type}");
    String::from_utf8_lossy(&output.stdout).lines().map(str::to_owned).filter(|line| !line.is_empty()).collect()
}

/// Build one crate type and give back the artifact the probe promised.
fn build(dir: &Path, crate_type: &str) -> PathBuf {
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let output = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", crate_type, "--emit=metadata,link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(dir.join("lib.rs"))
        .output()
        .expect("bustc runs");
    assert!(
        output.status.success(),
        "a {crate_type} build: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let promised = promised(dir, crate_type);
    let artifact = promised
        .iter()
        .find(|name| name.ends_with(".so") || name.ends_with(".rlib") || name.ends_with(".a"))
        .unwrap_or_else(|| panic!("a {crate_type} build promises no artifact: {promised:?}"));
    let path = out.join(artifact);
    assert!(path.is_file(), "the probe promised {artifact} and the build wrote {:?}", std::fs::read_dir(&out).map(|d| d.filter_map(|e| e.ok()).map(|e| e.file_name()).collect::<Vec<_>>()));
    path
}

/// The first bytes of a file, which is all the kind is read from.
fn magic(path: &Path) -> Vec<u8> {
    let bytes = std::fs::read(path).expect("the artifact is readable");
    bytes[..4.min(bytes.len())].to_vec()
}

/// `ELF … ET_DYN`: a shared object, which is what a loader reads.
fn is_shared_object(path: &Path) -> bool {
    let bytes = std::fs::read(path).expect("the artifact is readable");
    bytes.len() > 18 && &bytes[..4] == b"\x7fELF" && u16::from_le_bytes([bytes[16], bytes[17]]) == 3
}

#[test]
fn a_shared_crate_type_writes_a_loadable_shared_object() {
    // The three crate types whose artifact a loader opens. `proc-macro` is the one
    // that matters to a dependency tree: a proc macro is a dylib the compiler
    // `dlopen`s, and an archive under that name is not one.
    for crate_type in ["dylib", "cdylib", "proc-macro"] {
        let dir = scratch(&format!("shared-{crate_type}"));
        std::fs::write(dir.join("lib.rs"), "pub fn add(a: i64, b: i64) -> i64 { a + b }\n").expect("the crate");
        let artifact = build(&dir, crate_type);
        assert_eq!(artifact.extension().and_then(|e| e.to_str()), Some("so"), "{crate_type} promised {:?}", artifact);
        assert!(
            is_shared_object(&artifact),
            "a {crate_type} artifact is a shared object; {} begins {:?}",
            artifact.display(),
            magic(&artifact)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn an_archived_crate_type_writes_an_ar_archive() {
    for crate_type in ["lib", "rlib", "staticlib"] {
        let dir = scratch(&format!("archived-{crate_type}"));
        std::fs::write(dir.join("lib.rs"), "pub fn add(a: i64, b: i64) -> i64 { a + b }\n").expect("the crate");
        let artifact = build(&dir, crate_type);
        assert_eq!(magic(&artifact), b"!<ar", "a {crate_type} artifact is an `ar` archive; {} begins {:?}", artifact.display(), magic(&artifact));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
