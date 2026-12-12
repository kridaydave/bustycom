//! The C runtimes a binary link carries are built once per host, not once per link.
//!
//! `hashmap_runtime.c` and `std_runtime.c` are embedded in the compiler and compiled
//! by `cc -O2` at every binary link, which was 0.27 s of a 0.33 s `hello` link. The
//! object they compile to cannot vary with the program being linked, so the link
//! keeps it under `$TMPDIR` and reuses it: `hello` linked went from 0.35 s to 0.05 s,
//! with the same bytes in the binary.
//!
//! What this test holds down, in order, is the three things that could go wrong with
//! a cache and be invisible without it: a second link must *reuse* the object rather
//! than quietly rebuild it; a damaged object must be *noticed* and replaced rather
//! than linked; and neither path may leave a scratch directory behind.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// A program and a `TMPDIR` for it, both removed when the test ends.
struct Staged {
    dir: PathBuf,
}

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Staged {
    /// A stage named for the test that owns it: two tests in one process share a pid,
    /// and each one's `Drop` takes its directory back.
    fn new(name: &str) -> Staged {
        let dir = std::env::temp_dir().join(format!("busty-cache-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("tmp")).expect("a temp root");
        std::fs::write(dir.join("hello.rs"), "fn main() { println!(\"hello\"); }\n").expect("a program");
        Staged { dir }
    }

    /// One `bustc` link in this stage's `TMPDIR`, answering the binary's path.
    fn link(&self, name: &str) -> PathBuf {
        let out = self.dir.join(name);
        let status = Command::new(bustc())
            .env("TMPDIR", self.dir.join("tmp"))
            .args(["--crate-name", "hello", "--edition", "2021", "-o"])
            .arg(&out)
            .arg(self.dir.join("hello.rs"))
            .output()
            .expect("this compiler runs");
        assert!(
            status.status.success(),
            "the link failed: {}",
            String::from_utf8_lossy(&status.stderr)
        );
        out
    }

    /// Every cache directory the link left, by name.
    fn caches(&self) -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = std::fs::read_dir(self.dir.join("tmp"))
            .expect("this stage's temp root")
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("busty-runtime-"))
            })
            .collect();
        found.sort();
        found
    }

    /// No scratch survives a link, whichever way it went.
    fn assert_no_scratch(&self) {
        let scratch: Vec<String> = std::fs::read_dir(self.dir.join("tmp"))
            .expect("this stage's temp root")
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| !name.starts_with("busty-runtime-"))
            .collect();
        assert!(scratch.is_empty(), "the link left {scratch:?} in its temp root");
    }
}

/// The object for one runtime, found by stem across the cache directories.
fn object(caches: &[PathBuf], stem: &str) -> PathBuf {
    let path = caches
        .iter()
        .map(|cache| cache.join(format!("{stem}.o")))
        .find(|candidate| candidate.is_file())
        .unwrap_or_else(|| panic!("no {stem}.o under {caches:?}"));
    path
}

fn modified(path: &Path) -> SystemTime {
    std::fs::metadata(path).and_then(|meta| meta.modified()).expect("a modification time")
}

#[test]
fn a_second_link_reuses_the_object_it_found() {
    let staged = Staged::new("reuse");
    let first = staged.link("first.bin");
    let caches = staged.caches();
    assert_eq!(caches.len(), 2, "one cache directory per runtime: {caches:?}");
    staged.assert_no_scratch();

    let std_object = object(&caches, "std_runtime");
    let map_object = object(&caches, "hashmap_runtime");
    let was = (modified(&std_object), modified(&map_object));

    // A rebuild would move the object's write time by the fraction of a second `cc`
    // takes over 1,348 lines at `-O2`; reusing it leaves the file untouched, which
    // is what the timestamps are asked to show.
    let second = staged.link("second.bin");
    assert_eq!(staged.caches(), caches, "the second link built a cache of its own");
    assert_eq!(
        (modified(&std_object), modified(&map_object)),
        was,
        "the second link rebuilt an object it had already built"
    );
    staged.assert_no_scratch();

    assert_eq!(
        std::fs::read(&first).expect("the first binary"),
        std::fs::read(&second).expect("the second binary"),
        "the two links produced different binaries"
    );
}

#[test]
fn a_damaged_object_is_rebuilt_rather_than_linked() {
    let staged = Staged::new("damaged");
    let whole = staged.link("whole.bin");
    let caches = staged.caches();
    let std_object = object(&caches, "std_runtime");
    let intact = std::fs::read(&std_object).expect("the built object");

    // A truncated object is what a full disk or a killed write leaves behind, and it
    // is not a link that fails loudly: `ld` reads what is there and refuses a symbol,
    // which surfaces as somebody else's program not building. The stamp is the check
    // that turns it back into a rebuild.
    std::fs::write(&std_object, &intact[..intact.len() / 2]).expect("a damaged object");

    let repaired = staged.link("repaired.bin");
    staged.assert_no_scratch();
    assert_eq!(
        std::fs::read(&std_object).expect("the repaired object"),
        intact,
        "the damaged object was not rebuilt to the bytes it had"
    );
    assert_eq!(
        std::fs::read(&whole).expect("the first binary"),
        std::fs::read(&repaired).expect("the repaired binary"),
        "the link against a rebuilt object produced a different binary"
    );
}
