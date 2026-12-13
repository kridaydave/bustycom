//! The `LinkedList` model's own test, as a gate.
//!
//! The model's nodes are `std_runtime.c`'s and no Rust test compiles them. The
//! differential corpus asserts what a program sees — order, length, the pops — and
//! it is not the whole check on the chain under it: a corpus program that walks a
//! list it pushed to in one order cannot see a `clear` that leaves a node
//! unreachable, and the 100-element case reads a walk whose stride the corpus never
//! varies. This test builds the runtime with its own `-DBUSTY_LIST_TEST` and runs it
//! under `-Wall -Wextra`: push order at both ends, the length at every step, `clear`
//! and reuse, a pop of an empty list, a value three words wide and a value one byte
//! wide — the two strides a node layout written by hand goes wrong on.
//!
//! It needs a C compiler, which the shipped build already requires: the link step is
//! `cc`, and `tests/hashmap_runtime.rs` next door is the same shape.

use std::process::Command;

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("busty-list-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

#[test]
fn the_list_passes_its_own_test() {
    let dir = scratch("own");
    let source = dir.join("std_runtime.c");
    std::fs::write(&source, include_str!("../src/std_runtime.c")).expect("the runtime is written out");
    let binary = dir.join("list_test");
    // The same reading of `CC` the driver uses: a command line, so `ccache cc`
    // stands where `cc` does here too.
    let named = std::env::var("CC").unwrap_or_else(|_| "cc".to_owned());
    let mut words: Vec<String> = named.split_whitespace().map(str::to_owned).collect();
    let cc = match words.is_empty() {
        true => "cc".to_owned(),
        false => words.remove(0),
    };
    let built = Command::new(&cc)
        .args(&words)
        .arg("-O1")
        .arg("-Wall")
        .arg("-Wextra")
        .arg("-DBUSTY_LIST_TEST")
        .arg("-o")
        .arg(&binary)
        .arg(&source)
        .output()
        .expect("the C compiler runs");
    assert!(
        built.status.success(),
        "{cc} refused the runtime: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(&binary).output().expect("the list's own test runs");
    let stdout = String::from_utf8_lossy(&ran.stdout).trim().to_owned();
    assert!(ran.status.success(), "the list's own test failed:\n{stdout}");
    assert_eq!(stdout, "ok", "the list's own test printed `{stdout}`");
    // Last, so a host `cc` that starts warning cannot take the model's check red
    // with it: the assertions run first, and this one says the file is warning-free
    // under the flags the body claims.
    assert!(
        built.stderr.is_empty(),
        "{cc} warned about the runtime: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}
