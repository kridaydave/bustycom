//! Build the fixture proc-macro crate with the real rustc, once per test binary.
//!
//! A proc macro is a separate compilation unit: the dylib comes from `rustc
//! --crate-type proc-macro`, which is what makes it a real one and not a stand-in.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// The repository root, from this crate's manifest directory.
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").canonicalize().expect("the repository root")
}

/// The fixture dylib, built once per test process.
pub fn fixture() -> &'static Path {
    static FIXTURE: OnceLock<PathBuf> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("bustc-derive-fixture-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        let out = dir.join("libhello_derive.so");
        let output = Command::new(std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned()))
            .arg("--edition=2024")
            .arg("--crate-type=proc-macro")
            .arg("--crate-name=hello_derive")
            .arg("--extern")
            .arg("proc_macro")
            // The fixture's diagnostic derive calls `Span::call_site().error(…)`,
            // which is `proc_macro_diagnostic`: the hatch is scoped to this one
            // crate's rustc invocation.
            .env("RUSTC_BOOTSTRAP", "hello_derive")
            .arg(repo_root().join("compiler/slice/derive/src/lib.rs"))
            .arg("-o")
            .arg(&out)
            .output()
            .expect("rustc runs");
        assert!(
            output.status.success(),
            "building the fixture derive failed:\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        out
    })
}

/// The derive that asks for a refused API and then answers with a complete
/// expansion. Its own crate root: the hosting artifact pins `src/lib.rs`'s bytes.
pub fn completes_fixture() -> &'static Path {
    static COMPLETES: OnceLock<PathBuf> = OnceLock::new();
    COMPLETES.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("bustc-derive-completes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        let out = dir.join("libcompletes_derive.so");
        let output = Command::new(std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned()))
            .arg("--edition=2024")
            .arg("--crate-type=proc-macro")
            .arg("--crate-name=completes_derive")
            .arg("--extern")
            .arg("proc_macro")
            .arg(repo_root().join("compiler/slice/derive/completes.rs"))
            .arg("-o")
            .arg(&out)
            .output()
            .expect("rustc runs");
        assert!(
            output.status.success(),
            "building the completes derive failed:\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        out
    })
}
