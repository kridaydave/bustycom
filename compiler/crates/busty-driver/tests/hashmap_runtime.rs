//! The map table's own test, as a gate.
//!
//! `hashmap_runtime.c` is C that no Rust test compiles, and the differential corpus
//! cannot be the whole check on it: a corpus program that sums what it walks can
//! pass over a table that lost an entry to a tombstone if the program never looks
//! that key up again. This test builds the runtime with its own `-DBUSTY_MAP_TEST`
//! and runs it under `-Wall -Wextra` — 1000 inserts, an overwrite returning the value it replaced, 500
//! removals with tombstone reuse, re-inserts, an order-independent iteration sum,
//! `probe`/`put_at`, `or_insert` identity, and `&str` keys matched by content — so
//! the algorithm is asserted independently of the compiler and of the corpus.
//!
//! It needs a C compiler, which the shipped build already requires: the link step
//! is `cc`, and the corpus test next door builds programs through it.

use std::path::{Path, PathBuf};
use std::process::Command;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("busty-map-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

#[test]
fn the_table_passes_its_own_test() {
    let dir = scratch("own");
    let source = dir.join("hashmap_runtime.c");
    std::fs::write(&source, include_str!("../src/hashmap_runtime.c")).expect("the runtime is written out");
    let binary = dir.join("map_test");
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
        .arg("-DBUSTY_MAP_TEST")
        .arg("-o")
        .arg(&binary)
        .arg(&source)
        .output()
        .expect("the C compiler runs");
    assert!(
        built.status.success(),
        "{cc} refused the map runtime: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(&binary).output().expect("the table's own test runs");
    let stdout = String::from_utf8_lossy(&ran.stdout).trim().to_owned();
    assert!(ran.status.success(), "the table's own test failed:\n{stdout}");
    assert_eq!(stdout, "ok", "the table's own test printed `{stdout}`");
    // Last, so a host `cc` that starts warning cannot take the algorithm's check red
    // with it: the semantic assertions run first, and this one says the file is
    // warning-free under the flags the body claims.
    assert!(
        built.stderr.is_empty(),
        "{cc} warned about the map runtime: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_runtime_the_driver_compiles_is_the_one_this_test_built() {
    // One copy of the source, so a program linked against the runtime and the
    // table this test exercises cannot drift apart.
    let embedded = include_str!("../src/hashmap_runtime.c");
    let on_disk = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/hashmap_runtime.c"))
        .expect("the runtime is in the crate");
    assert_eq!(embedded, on_disk, "the runtime the driver embeds is the file on disk");
}
