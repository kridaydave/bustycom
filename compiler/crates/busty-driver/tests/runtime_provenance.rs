//! The two C runtime objects this compiler embeds were built from this tree's C.
//!
//! `build.rs` compiles `src/hashmap_runtime.c` and `src/std_runtime.c` and
//! `pipeline.rs` carries the objects inside the binary with `include_bytes!`. Cargo
//! decides whether that build script runs again by *mtime*, so this sequence is a
//! compiler that prints a wrong value from a clean checkout:
//!
//! 1. `std_runtime.c` is edited and `cargo build` embeds the edited object;
//! 2. the file is restored from a copy made earlier — `cp -p`, a tarball, a
//!    `mv` of a save file — so its mtime is older than the last build;
//! 3. every later `cargo build` reports "Finished", re-running neither the script
//!    nor the crate, and `git status` is clean.
//!
//! Measured on the `LinkedList` model: a `push_back` whose copy length is the
//! literal 8 instead of the element size makes `1 2` print `1 0` — three
//! consecutive runs, in every directory, from a binary whose source tree is
//! pristine (BUST-271).
//!
//! `-vV` reports the digest of the source each embedded object was built from, so
//! the mismatch is a fact about the binary rather than something to infer. This
//! test holds that digest against the file in the tree: a stale compiler fails
//! here, and the message names the repair.

use std::path::Path;
use std::process::Command;

fn bustc() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn src(stem: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("src/{stem}.c"))
}

/// The runtime objects inside the binary are the ones these sources compile to.
#[test]
fn the_embedded_runtime_objects_are_this_trees_c() {
    let output = Command::new(bustc()).arg("-vV").output().expect("the compiler runs");
    let text = String::from_utf8_lossy(&output.stdout);
    for stem in ["hashmap_runtime", "std_runtime"] {
        let source = std::fs::read(src(stem)).unwrap_or_else(|e| panic!("could not read src/{stem}.c: {e}"));
        let digest = busty_driver::sha256::hex(&source);
        let line = format!("runtime: {stem}.c sha256={digest}");
        assert!(
            text.contains(&line),
            "the compiler at {} embeds a {stem}.o built from a different {stem}.c than {}.\n\
             `-vV` reports no `{line}`; it says:\n{text}\n\
             Cargo re-runs `build.rs` on mtime, so a tree that was edited and then restored to \
             an older copy keeps the object built from the edit. Rebuild the runtime from this \
             source: `touch {} && cargo build` (in `compiler/`).",
            bustc().display(),
            src(stem).display(),
            src(stem).display(),
        );
    }
}
