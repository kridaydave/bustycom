//! An `Option<&[u8]>` across a crate boundary.
//!
//! `corpus/bytepayload` is a workspace of two crates: `dep` answers
//! `Option<&[u8]>` from a byte walk, and `app` calls it and prints the payload.
//! The payload's element is written into `dep`'s metadata and read back by `app`,
//! so a payload recorded as anything but a byte slice — an `Option<&str>`, which
//! is what this build held before the element existed — shows up here as a wrong
//! answer in a crate boundary rather than in the crate that wrote it.
//!
//! The workspace is built twice, once with `RUSTC` naming this compiler and once
//! with rustc, and the two binaries' stdout and exit status are compared.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn repo_corpus() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus")
}

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

struct Staged {
    workspace: PathBuf,
    tmp: PathBuf,
}

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.workspace);
    }
}

fn staged(name: &str) -> Staged {
    let source = repo_corpus().join("bytepayload");
    let dir = std::env::temp_dir().join(format!("bustc-bytepayload-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let tmp = dir.join("tmp");
    std::fs::create_dir_all(&tmp).expect("a temp root");
    for from in [
        "Cargo.toml",
        "dep/Cargo.toml",
        "dep/src/lib.rs",
        "app/Cargo.toml",
        "app/src/main.rs",
    ] {
        let target = dir.join(from);
        std::fs::create_dir_all(target.parent().expect("a parent directory")).expect("a directory");
        std::fs::copy(source.join(from), &target).unwrap_or_else(|e| panic!("copy {from}: {e}"));
    }
    Staged { workspace: dir, tmp }
}

fn cargo_build(staged: &Staged, rustc: &Path) -> Output {
    let workspace = &staged.workspace;
    Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()))
        .arg("build")
        .arg("--offline")
        .current_dir(workspace)
        .env("RUSTC", rustc)
        .env("TMPDIR", &staged.tmp)
        .env("CARGO_TARGET_DIR", workspace.join("target"))
        .env_remove("RUSTC_WRAPPER")
        .env_remove("RUSTC_WORKSPACE_WRAPPER")
        .env_remove("RUSTC_BOOTSTRAP")
        .output()
        .expect("cargo runs")
}

#[test]
fn a_byte_slice_payload_crosses_the_metadata_boundary() {
    // The reference is rustc, never this compiler standing in for it: a comparison
    // of bustc with itself would pass over the metadata this test exists for.
    let rustc = match std::env::var("RUSTC") {
        Ok(named) if Path::new(&named) != bustc() => named,
        _ => "rustc".to_owned(),
    };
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

    let from_ours = Command::new(ours.workspace.join("target/debug/app")).output().expect("this compiler's binary runs");
    let from_theirs =
        Command::new(theirs.workspace.join("target/debug/app")).output().expect("rustc's binary runs");
    assert_eq!(from_ours.status.code(), from_theirs.status.code(), "the two binaries disagree on the exit status");
    assert_eq!(
        String::from_utf8_lossy(&from_ours.stdout),
        String::from_utf8_lossy(&from_theirs.stdout),
        "the two binaries print different stdout"
    );
    assert!(from_ours.status.success(), "this compiler's binary did not exit cleanly");
}
