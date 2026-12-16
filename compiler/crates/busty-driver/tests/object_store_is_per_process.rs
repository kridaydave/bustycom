//! Two compilations sharing a working directory keep their own objects.
//!
//! The object store is `<out-dir>/<crate>.obj<shard>/<crate>.<def>.o` and the
//! out-dir of a bare `bustc a.rs -o a` is the working directory, so a store keyed
//! on the crate name and the item's index alone was one store for every process
//! in that directory: `bustc a.rs -o a` beside `bustc b.rs -o b` wrote the same
//! files and each link could read the other's object. The tell was not a crash —
//! `a.out` printed `B`, because it had been linked from `b.rs`'s object.
//!
//! `assert_message_formats` compiles three programs at once from one directory and
//! is where this surfaced as an intermittent failure in CI; this test is the
//! mechanism itself, in the smallest shape that shows it.

use std::path::PathBuf;
use std::process::Command;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("busty-object-store-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// One program with an item per line, so the store holds objects in many shards:
/// the collision is between stores, and a store with one object in it meets the
/// other only by luck.
fn many(items: usize, printed: &str) -> String {
    let mut source = String::new();
    for index in 0..items {
        source.push_str(&format!("fn f{index}() -> usize {{\n    {index}\n}}\n"));
    }
    source.push_str(&format!(
        "fn main() {{\n    let mut total = 0usize;\n    {}\n    println!(\"{printed} {{}}\", total);\n}}\n",
        (0..items).map(|index| format!("total += f{index}();")).collect::<Vec<_>>().join("\n    ")
    ));
    source
}

#[test]
fn two_compilations_in_one_directory_keep_their_own_objects() {
    let dir = scratch("pair");
    for (name, printed) in [("a", "A"), ("b", "B")] {
        std::fs::write(dir.join(format!("{name}.rs")), many(48, printed)).expect("the program is written out");
    }
    // Both run at once, which is what makes this a race: one after the other
    // reuses a store nobody is writing and reads the right bytes either way.
    let mut children = Vec::new();
    for name in ["a", "b"] {
        children.push((
            name,
            Command::new(env!("CARGO_BIN_EXE_bustc"))
                .current_dir(&dir)
                .arg("--edition")
                .arg("2021")
                .arg(format!("{name}.rs"))
                .arg("-o")
                .arg(format!("{name}.out"))
                .spawn()
                .expect("this compiler runs"),
        ));
    }
    for (name, mut child) in children {
        let status = child.wait().expect("this compiler finishes");
        assert!(status.success(), "`{name}.rs` compiles, and its output is `{name}.out`");
    }
    for (name, printed) in [("a", "A"), ("b", "B")] {
        let ran = Command::new(dir.join(format!("{name}.out"))).current_dir(&dir).output().expect("the program runs");
        assert_eq!(
            String::from_utf8_lossy(&ran.stdout),
            format!("{printed} {}\n", (0..48).sum::<usize>()),
            "`{name}.out` is the program `{name}.rs` wrote, not the other one's: {}",
            String::from_utf8_lossy(&ran.stderr)
        );
    }
}

#[test]
fn a_compilation_takes_its_object_store_back() {
    let dir = scratch("clean");
    std::fs::write(dir.join("solo.rs"), "fn main() {\n    println!(\"solo\");\n}\n").expect("the program is written out");
    let built = Command::new(env!("CARGO_BIN_EXE_bustc"))
        .current_dir(&dir)
        .arg("--edition")
        .arg("2021")
        .arg("solo.rs")
        .arg("-o")
        .arg("solo.out")
        .output()
        .expect("this compiler runs");
    assert!(built.status.success(), "the program compiles: {}", String::from_utf8_lossy(&built.stderr));
    let left: Vec<String> = std::fs::read_dir(&dir)
        .expect("the scratch directory reads")
        .filter_map(|entry| entry.ok().map(|entry| entry.file_name().to_string_lossy().into_owned()))
        .filter(|name| name.starts_with("busty_out"))
        .collect();
    assert!(left.is_empty(), "the store this run wrote is taken back whole, not left beside the source: {left:?}");
}
