//! The C runtimes a binary link carries are built with the compiler, not at the link.
//!
//! `hashmap_runtime.c` and `std_runtime.c` are linked into every binary `bustc`
//! produces. They used to be compiled at the *first* binary link on each host
//! (then cached under `$TMPDIR`), which put a `cc1` over 1,348 lines of C — 37 MB
//! on the host this was measured on — inside that link's process tree: a `hello`
//! build with no cache yet peaked at 44.0 MB of tree RSS against 17.6 MB for the
//! same build once warm, and 6.0 MB of it was the compiler itself.
//!
//! They are embedded now: `build.rs` compiles them when this crate is built and
//! the driver writes the bytes where the linker can read them. What this test
//! holds down is the property that follows — a link never runs a C compiler of its
//! own, so a host whose `CC` is missing or broken can still link — and that the
//! objects it writes are the real runtimes, by running a program whose output goes
//! through both of them.

use std::path::PathBuf;
use std::process::Command;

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
        let dir = std::env::temp_dir().join(format!("busty-embed-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("tmp")).expect("a temp root");
        Staged { dir }
    }

    /// One `bustc` link in this stage's `TMPDIR`, answering the binary's path.
    ///
    /// `cc` is pointed at a program that does not exist. The final link uses the
    /// `-C linker` (`cc` by default, from `PATH`), not `CC`, so this makes the
    /// compiler's *own* C compile — the runtime build — the only thing that could
    /// fail on it.
    fn link(&self, source: &str, name: &str) -> PathBuf {
        let program = self.dir.join(format!("{name}.rs"));
        std::fs::write(&program, source).expect("a program");
        let out = self.dir.join(name);
        let status = Command::new(bustc())
            .env("TMPDIR", self.dir.join("tmp"))
            .env("CC", self.dir.join("no-such-c-compiler"))
            .args(["--crate-name", name, "--edition", "2021", "-o"])
            .arg(&out)
            .arg(&program)
            .output()
            .expect("this compiler runs");
        assert!(
            status.status.success(),
            "the link failed with a missing `CC`: {}",
            String::from_utf8_lossy(&status.stderr)
        );
        out
    }

    /// What the link left in its temp root. The runtime objects are written there
    /// for the linker to read and taken back by a guard, so it must be empty.
    fn left(&self) -> Vec<String> {
        let mut found: Vec<String> = std::fs::read_dir(self.dir.join("tmp"))
            .expect("this stage's temp root")
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        found.sort();
        found
    }
}

#[test]
fn a_link_needs_no_c_compiler_of_its_own() {
    let staged = Staged::new("no-cc");
    let binary = staged.link("fn main() { println!(\"hello\"); }\n", "hello");
    assert!(staged.left().is_empty(), "the link left {:?}", staged.left());

    let ran = Command::new(&binary).output().expect("the linked binary runs");
    assert!(ran.status.success(), "the binary did not exit cleanly");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "hello\n");
}

#[test]
fn the_embedded_objects_are_the_runtimes_the_program_calls() {
    let staged = Staged::new("runtimes");
    // The map reaches the map runtime and a `f64` `Display` reaches the std
    // runtime's float formatting: a link that wrote a stale or empty object fails
    // here as an undefined reference or a wrong number.
    let binary = staged.link(
        r#"use std::collections::HashMap;
fn main() {
    let mut m: HashMap<u64, u64> = HashMap::new();
    m.insert(7, 35);
    let total = match m.get(&7) { Some(v) => *v, None => 0 };
    println!("total={} ratio={}", total, 1.0f64 / 3.0f64);
}
"#,
        "runtimes",
    );
    assert!(staged.left().is_empty(), "the link left {:?}", staged.left());

    let ran = Command::new(&binary).output().expect("the linked binary runs");
    assert!(ran.status.success(), "the binary did not exit cleanly");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "total=35 ratio=0.3333333333333333\n");
}
