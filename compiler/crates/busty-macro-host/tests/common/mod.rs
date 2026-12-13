//! Build the fixture proc-macro crate with the real rustc, once per test binary.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// The repository root, from this crate's manifest directory.
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").canonicalize().expect("the repository root")
}

pub fn rustc() -> String {
    std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned())
}

/// A dylib built by `rustc --crate-type <kind>` from `source`, under a directory
/// named for the caller so two tests never share an artifact.
pub fn build_dylib(name: &str, kind: &str, crate_name: &str, source: &Path) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("busty-macro-host-tests-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let out = dir.join(format!("lib{name}.so"));
    let mut command = Command::new(rustc());
    // Build from `compiler/`, where `rust-toolchain.toml` pins the release whose
    // `proc_macro` bridge the host speaks: a dylib from another release does not
    // share the bridge protocol, and the test must not depend on the caller's cwd.
    command.current_dir(repo_root().join("compiler"));
    command
        .arg("--edition=2024")
        .arg(format!("--crate-type={kind}"))
        .arg(format!("--crate-name={crate_name}"))
        .arg(source)
        .arg("-o")
        .arg(&out);
    if kind == "proc-macro" {
        command.arg("--extern").arg("proc_macro");
        // The fixture's diagnostic derive uses `proc_macro::Diagnostic`, one
        // unstable API, so the hatch is opened for this rustc invocation and only
        // for a crate of this name.
        command.env("RUSTC_BOOTSTRAP", crate_name);
    }
    let output = command.output().expect("rustc runs");
    assert!(
        output.status.success(),
        "building {name} failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    out
}

/// The release of the `rustc` that builds the fixture, read from the same directory
/// the fixture is built in so rustup resolves the workspace's pin.
pub fn rustc_release() -> String {
    let output = Command::new(rustc())
        .arg("-vV")
        .current_dir(repo_root().join("compiler"))
        .output()
        .expect("rustc runs");
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines()
        .find_map(|line| line.strip_prefix("release: "))
        .expect("rustc -vV prints a release")
        .trim()
        .to_owned()
}

/// The fixture crate, built once per test process.
pub fn fixture() -> &'static Path {
    static FIXTURE: OnceLock<PathBuf> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        build_dylib("hello_derive", "proc-macro", "hello_derive", &repo_root().join("compiler/slice/derive/src/lib.rs"))
    })
}

/// The derive that refuses an API and then completes, as its own crate root: the
/// hosting artifact pins `src/lib.rs`'s bytes, so this one cannot be a derive in it.
pub fn completes_fixture() -> &'static Path {
    static COMPLETES: OnceLock<PathBuf> = OnceLock::new();
    COMPLETES.get_or_init(|| {
        build_dylib("completes_derive", "proc-macro", "completes_derive", &repo_root().join("compiler/slice/derive/completes.rs"))
    })
}

/// A cdylib that is not a proc-macro crate, for the not-a-proc-macro refusal.
pub fn not_a_proc_macro_crate() -> &'static Path {
    static OTHER: OnceLock<PathBuf> = OnceLock::new();
    OTHER.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("busty-macro-host-tests-cdylib-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        let source = dir.join("lib.rs");
        std::fs::write(&source, "pub fn plain() {}\n").expect("a source file");
        build_dylib("plain", "cdylib", "plain", &source)
    })
}
