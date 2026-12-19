//! The sentence a `BufRead` provided method gets, on every receiver a program writes.
//!
//! rustc's `BufRead` *provides* `read_until`, `read_line`, `lines` and `split` on top
//! of `fill_buf` and `consume`; this build declares the two required methods and
//! writes no provided body. The call answered `E0599 no method named … found`, which
//! tells a reader the method does not exist — the one thing that is not true — and
//! nothing pinned it. Both receiver spellings (a concrete or bounded reader, and a
//! `dyn BufRead` one) now name the gap, and a name the trait really does not have
//! still answers `E0599`, which is what keeps the rule narrowed rather than deleted.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("bustc-bufread-{}-{name}-{nanos}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Compile one program and answer `(succeeded, stderr)`.
fn build(name: &str, source: &str) -> (bool, String) {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("the compiler runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    (built.status.success(), stderr)
}

/// The gap named, and **not** the sentence that says the method is absent.
fn names_the_gap(label: &str, source: &str, method: &str) {
    let (ok, stderr) = build(label, source);
    assert!(!ok, "{label}: the build stops:\n{stderr}");
    assert!(stderr.contains("BUSTY002"), "{label}: refused by name:\n{stderr}");
    assert!(
        stderr.contains(&format!("`{method}`, which rustc's `BufRead` provides")),
        "{label}: the sentence names the gap:\n{stderr}"
    );
    assert!(
        !stderr.contains("no method named"),
        "{label}: and not the sentence that says the method does not exist:\n{stderr}"
    );
}

const PLAIN: &str = "use std::io::{BufRead, BufReader, Read};\n\
struct Once;\n\
impl Read for Once {\n\
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {\n\
        let _ = buf;\n\
        Ok(0)\n\
    }\n\
}\n";

#[test]
fn a_concrete_reader_names_the_gap_thrice() {
    names_the_gap(
        "concrete-read_line",
        &format!(
            "{PLAIN}fn main() {{\n    let mut reader = BufReader::with_capacity(4, Once);\n    let mut line = String::new();\n    let _ = reader.read_line(&mut line);\n}}\n"
        ),
        "read_line",
    );
    names_the_gap(
        "concrete-lines",
        &format!(
            "{PLAIN}fn main() {{\n    let reader = BufReader::with_capacity(4, Once);\n    for line in reader.lines() {{\n        let _ = line;\n    }}\n}}\n"
        ),
        "lines",
    );
    names_the_gap(
        "concrete-read_until",
        &format!(
            "{PLAIN}fn main() {{\n    let mut reader = BufReader::with_capacity(4, Once);\n    let mut buf: Vec<u8> = Vec::new();\n    let _ = reader.read_until(b'\\n', &mut buf);\n}}\n"
        ),
        "read_until",
    );
}

#[test]
fn a_bound_names_the_gap() {
    names_the_gap(
        "bounded",
        &format!(
            "{PLAIN}fn first<T: BufRead>(reader: &mut T) -> usize {{\n    let mut line = String::new();\n    match reader.read_line(&mut line) {{\n        Ok(n) => n,\n        Err(_) => 0,\n    }}\n}}\n\nfn main() {{\n    let mut reader = BufReader::with_capacity(4, Once);\n    let _ = first(&mut reader);\n}}\n"
        ),
        "read_line",
    );
}

#[test]
fn a_trait_object_names_the_gap() {
    names_the_gap(
        "dyn",
        &format!(
            "{PLAIN}fn first(reader: &mut dyn BufRead) -> usize {{\n    let mut line = String::new();\n    match reader.read_line(&mut line) {{\n        Ok(n) => n,\n        Err(_) => 0,\n    }}\n}}\n\nfn main() {{\n    let mut reader = BufReader::with_capacity(4, Once);\n    let _ = first(&mut reader);\n}}\n"
        ),
        "read_line",
    );
}

/// A name `BufRead` does not have is still `E0599`: the rule above is a narrowing of
/// the sentence, not a blanket that hides a method the program mistyped.
#[test]
fn a_name_the_trait_does_not_have_is_still_e0599() {
    let (ok, stderr) = build(
        "absent-name",
        &format!(
            "{PLAIN}fn main() {{\n    let mut reader = BufReader::with_capacity(4, Once);\n    let _ = reader.read_line_buttypo();\n}}\n"
        ),
    );
    assert!(!ok, "the build stops:\n{stderr}");
    assert!(stderr.contains("E0599"), "the absent name keeps rustc's code:\n{stderr}");
    assert!(
        stderr.contains("no method named `read_line_buttypo`"),
        "and its sentence:\n{stderr}"
    );
}
