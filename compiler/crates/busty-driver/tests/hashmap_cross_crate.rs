//! The map runtime across a crate boundary: a library that uses a map, and a
//! binary that does not.
//!
//! `busty-driver` links `hashmap_runtime.c` — open addressing, FNV-1a, the whole
//! table — into every binary, and this test is why. The runtime is reached through
//! calls the *library's* objects hold, and a link step cannot see an archive's
//! symbol table: the predicate "this program names a map" read false for a binary
//! whose only map use was `tally`'s, and the link failed with `undefined reference
//! to busty_map_insert`. Nothing else in the tree would notice a return to that
//! cheaper rule, which is what makes this test the gate for it.
//!
//! `corpus/crosscrate` is a workspace of two crates — `tally` (a library whose
//! every map call lives in its own objects) and `app` (a binary that names no map
//! at all). It is built twice, once with `RUSTC` naming this compiler and once
//! with rustc, and the two binaries' stdout is compared byte for byte.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn repo_corpus() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus")
}

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// A copy of the fixture, so two builds do not share a target directory or a lock.
fn staged(name: &str) -> PathBuf {
    let source = repo_corpus().join("crosscrate");
    let dir = std::env::temp_dir().join(format!("bustc-crosscrate-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    for (from, to) in [
        ("Cargo.toml", "Cargo.toml"),
        ("tally/Cargo.toml", "tally/Cargo.toml"),
        ("tally/src/lib.rs", "tally/src/lib.rs"),
        ("app/Cargo.toml", "app/Cargo.toml"),
        ("app/src/main.rs", "app/src/main.rs"),
    ] {
        let target = dir.join(to);
        std::fs::create_dir_all(target.parent().expect("a parent directory")).expect("a directory");
        std::fs::copy(source.join(from), &target).unwrap_or_else(|e| panic!("copy {from}: {e}"));
    }
    dir
}

/// `cargo build --offline` in a copy of the workspace, with one compiler standing
/// where rustc stands.
fn cargo_build(workspace: &Path, rustc: &Path) -> Output {
    Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()))
        .arg("build")
        .arg("--offline")
        .current_dir(workspace)
        .env("RUSTC", rustc)
        .env("CARGO_TARGET_DIR", workspace.join("target"))
        .env_remove("RUSTC_WRAPPER")
        .env_remove("RUSTC_WORKSPACE_WRAPPER")
        .env_remove("RUSTC_BOOTSTRAP")
        .output()
        .expect("cargo runs")
}

#[test]
fn a_library_that_uses_a_map_links_into_a_binary_that_does_not() {
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned());
    let ours = staged("bustc");
    let theirs = staged("rustc");

    let built = cargo_build(&ours, &bustc());
    assert!(
        built.status.success(),
        "this compiler did not build the cross-crate workspace:\n{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let reference = cargo_build(&theirs, Path::new(&rustc));
    assert!(
        reference.status.success(),
        "rustc did not build the cross-crate workspace:\n{}",
        String::from_utf8_lossy(&reference.stderr)
    );

    let from_ours = Command::new(ours.join("target/debug/app")).output().expect("this compiler's binary runs");
    let from_theirs = Command::new(theirs.join("target/debug/app")).output().expect("rustc's binary runs");
    assert_eq!(
        from_ours.status.code(),
        from_theirs.status.code(),
        "the two binaries disagree on the exit status"
    );
    assert_eq!(
        String::from_utf8_lossy(&from_ours.stdout),
        String::from_utf8_lossy(&from_theirs.stdout),
        "the two binaries print different stdout"
    );
    assert!(from_ours.status.success(), "this compiler's binary did not exit cleanly");

    let _ = std::fs::remove_dir_all(&ours);
    let _ = std::fs::remove_dir_all(&theirs);
}
