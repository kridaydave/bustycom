//! Two compiles in one directory are two compiles, not one.
//!
//! `rustc` writes nothing where it was started, and this compiler is meant to stand
//! where `rustc` stands: cargo runs the compilers of a crate's dependencies at once,
//! from one directory, and so does every test harness. A per-item object keyed only
//! by the crate's artifact stem — which is `busty_out` for an invocation that names
//! no `--crate-name` — is a file two processes both own, and what a caller saw was
//! `ld` failing on `file truncated` or a missing `SHT_SYMTAB_SHNDX`, and, when the
//! race fell the other way and nothing failed at all, a binary linked out of another
//! compile's objects that exits 0 and runs the wrong program.
//!
//! So this test measures the caller's boundary, not the scratch: several processes
//! started in one directory, each over its own source, must each print their own
//! program — and that directory must hold nothing but the sources and the binaries
//! asked for.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-one-directory-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// One unit: the source it writes, what it must print, and its own binary's name.
fn units(dir: &Path, count: usize) -> Vec<(PathBuf, PathBuf, String)> {
    (0..count)
        .map(|n| {
            let source = dir.join(format!("unit{n}.rs"));
            // Each unit's program is its own: a binary linked out of another unit's
            // object cannot print this line.
            let text = format!(
                "fn scale(x: u64) -> u64 {{ x * {n} + 1 }}\n\
                 fn main() {{ let mut t = 0u64; let mut i = 1u64; while i < 5u64 {{ t += scale(i); i += 1; }} \
                 println!(\"unit {n} sums {{}}\", t); }}\n"
            );
            std::fs::write(&source, text).expect("a source file");
            let expect = format!("unit {n} sums {}\n", (1u64..5).map(|i| i * n as u64 + 1).sum::<u64>());
            (source, dir.join(format!("unit{n}.bin")), expect)
        })
        .collect()
}

fn compiled(source: &Path, binary: &Path, cwd: &Path) -> Child {
    Command::new(bustc())
        .args(["--edition", "2021"])
        .arg(source)
        .arg("-o")
        .arg(binary)
        .current_dir(cwd)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("this compiler runs")
}

#[test]
fn several_compiles_in_one_directory_do_not_corrupt_each_other() {
    let dir = scratch("units");
    let work = units(&dir, 8);
    // All of them running before the first is waited on: a compile that finished
    // before its siblings started would share nothing, which is the bug hidden.
    let running: Vec<(Child, &(PathBuf, PathBuf, String))> = work
        .iter()
        .map(|unit| (compiled(&unit.0, &unit.1, &dir), unit))
        .collect();
    for (mut child, (_, binary, expect)) in running {
        let out = child.wait_with_output().expect("this compiler exits");
        assert!(
            out.status.success(),
            "{} failed while its siblings ran in the same directory: {}",
            binary.display(),
            String::from_utf8_lossy(&out.stderr)
        );
        let ran = Command::new(binary).output().expect("the binary runs");
        assert_eq!(
            String::from_utf8_lossy(&ran.stdout),
            expect.as_str(),
            "{} printed another unit's program: {}",
            binary.display(),
            String::from_utf8_lossy(&ran.stderr)
        );
    }
    // A directory a caller handed the compiler comes back holding what the caller
    // put there and what it asked for, and nothing else: no object store, no
    // scratch directory under any name.
    let mut found: Vec<String> = std::fs::read_dir(&dir)
        .expect("the directory reads")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| !name.starts_with("unit") || !(name.ends_with(".rs") || name.ends_with(".bin")))
        .collect();
    found.sort();
    assert_eq!(found, Vec::<String>::new(), "the compile left scratch in the caller's directory");
}

/// The one-object shape (`--emit=obj -o <path>`) writes its objects through a
/// scratch directory too, and two of those in one directory used to write the same
/// names. Each artifact must be the whole crate's object: a file another process
/// truncated, or one holding a single item, is what this shape lost — so each must
/// hold exactly the bytes the same compile writes when it runs alone.
#[test]
fn object_only_compiles_in_one_directory_keep_their_own_objects() {
    let dir = scratch("objects");
    let source = dir.join("parts.rs");
    std::fs::write(
        &source,
        "pub fn add(a: i32, b: i32) -> i32 { a + b }\n\
         pub fn sub(a: i32, b: i32) -> i32 { a - b }\n\
         pub fn mul(a: i32, b: i32) -> i32 { a * b }\n",
    )
    .expect("a source file");
    let object = |n: usize| dir.join(format!("parts{n}.o"));
    let alone = Command::new(bustc())
        .args(["--edition", "2021", "--crate-name", "parts", "--crate-type", "lib", "--emit=obj"])
        .arg("-o")
        .arg(object(9))
        .arg(&source)
        .current_dir(&dir)
        .output()
        .expect("this compiler runs");
    assert!(alone.status.success(), "one compile alone: {}", String::from_utf8_lossy(&alone.stderr));
    let whole = std::fs::read(object(9)).expect("the object alone was written");
    assert!(whole.len() > 512, "one compile alone wrote {} bytes", whole.len());
    let running: Vec<(Child, PathBuf)> = (0..4)
        .map(|n| {
            let child = Command::new(bustc())
                .args(["--edition", "2021", "--crate-name", "parts", "--crate-type", "lib", "--emit=obj"])
                .arg("-o")
                .arg(object(n))
                .arg(&source)
                .current_dir(&dir)
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn()
                .expect("this compiler runs");
            (child, object(n))
        })
        .collect();
    for (child, written) in running {
        let out = child.wait_with_output().expect("this compiler exits");
        assert!(
            out.status.success(),
            "{} failed while its siblings ran: {}",
            written.display(),
            String::from_utf8_lossy(&out.stderr)
        );
        let bytes = std::fs::read(&written).expect("the object was written");
        assert_eq!(bytes, whole, "{} is not the object its own compile writes", written.display());
    }
}

#[test]
fn a_refused_compile_leaves_nothing_in_the_caller_directory() {
    let dir = scratch("refused");
    let source = dir.join("bad.rs");
    std::fs::write(&source, "fn main() { let x: i32 = \"not an int\"; println!(\"{}\", x); }\n").expect("a source file");
    let out = Command::new(bustc())
        .args(["--edition", "2021"])
        .arg(&source)
        .arg("-o")
        .arg(dir.join("bad.bin"))
        .current_dir(&dir)
        .output()
        .expect("this compiler runs");
    assert!(!out.status.success(), "the program is invalid, so the compile fails");
    let mut found: Vec<String> = std::fs::read_dir(&dir)
        .expect("the directory reads")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name != "bad.rs")
        .collect();
    found.sort();
    assert_eq!(found, Vec::<String>::new(), "a refused compile left a file behind");
}
