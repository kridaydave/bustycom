//! A crate piped in on standard input is a crate like any other.
//!
//! `bustc -` reads the root from stdin and names it `<stdin>`. Three prelude
//! decisions ask what the crate wrote — whether it reaches `Rc`/`Weak`, whether it
//! names a prelude item at all, and which demand-only modules to splice — and a
//! word scan that skipped file names starting with `<` read no text for such a
//! crate. `Rc` was invisible, and every other demand-only module was invisible too:
//! a program that compiled from a file was refused with `an import of std::path is
//! not implemented` when the same bytes arrived on stdin. The answer comes from the
//! crate's files (`crate_files`), not from a name it does not have.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// Compile `source` as a file, answering the error text when it fails.
fn compile_from_file(source: &str, dir: &std::path::Path, out: &PathBuf) -> Result<(), String> {
    let root = dir.join("root.rs");
    std::fs::write(&root, source).expect("the crate's text");
    let done = Command::new(bustc())
        .args(["--crate-name", "stdin_crate", "--edition", "2021", "-o"])
        .arg(out)
        .arg(&root)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("this compiler runs");
    if done.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&done.stderr).into_owned())
    }
}

/// Compile `source` arriving on stdin, answering the error text when it fails.
fn compile_from_stdin(source: &str, out: &PathBuf) -> Result<(), String> {
    let mut child = Command::new(bustc())
        .args(["--crate-name", "stdin_crate", "--edition", "2021", "-o"])
        .arg(out)
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("this compiler runs");
    child.stdin.take().expect("a stdin pipe").write_all(source.as_bytes()).expect("the crate's text");
    let done = child.wait_with_output().expect("this compiler finishes");
    if done.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&done.stderr).into_owned())
    }
}

#[test]
fn a_crate_from_stdin_that_names_rc_compiles_and_runs() {
    let dir = std::env::temp_dir().join(format!("busty-stdin-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let out = dir.join("stdin_rc");
    let source = "use std::rc::Rc;\nfn main() {\n    let r = Rc::new(7u64);\n    println!(\"count={}\", Rc::strong_count(&r));\n}\n";
    let built = compile_from_stdin(source, &out);
    if let Err(stderr) = &built {
        let _ = std::fs::remove_dir_all(&dir);
        panic!("a crate from stdin that names `Rc` was refused:\n{stderr}");
    }
    let ran = Command::new(&out).output().expect("the linked binary runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(ran.status.success(), "the binary did not exit cleanly");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "count=1\n");
}

/// The control: a crate from stdin that names no `Rc` still compiles, so the scan
/// answering `true` for the case above did not become a scan that answers `true`
/// always.
#[test]
fn a_crate_from_stdin_that_names_no_rc_still_compiles() {
    let dir = std::env::temp_dir().join(format!("busty-stdin-plain-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let out = dir.join("stdin_plain");
    let built = compile_from_stdin("fn main() { println!(\"plain\"); }\n", &out);
    if let Err(stderr) = &built {
        let _ = std::fs::remove_dir_all(&dir);
        panic!("a crate from stdin that names no `Rc` was refused:\n{stderr}");
    }
    let ran = Command::new(&out).output().expect("the linked binary runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "plain\n");
}

/// Every demand-only module a crate can name, in one program: the splice keeps the
/// modules the crate's own words name, and which route the crate arrived by is not
/// part of that question. The file arm is the control — it worked before the scan
/// was fixed, so a disagreement between the two arms is the stdin route's defect
/// and not a missing surface.
#[test]
fn a_crate_from_stdin_reaches_every_demand_only_module_a_file_does() {
    const SOURCE: &str = "use std::cell::Cell;\n\
use std::collections::HashMap;\n\
use std::path::Path;\n\
use std::rc::Rc;\n\
use std::time::Duration;\n\
\n\
fn main() {\n\
    let c = Cell::new(3u64);\n\
    c.set(9);\n\
    let mut m: HashMap<u64, u64> = HashMap::new();\n\
    m.insert(1, 2);\n\
    let r = Rc::new(7u64);\n\
    println!(\n\
        \"{} {} {} {} {}\",\n\
        Path::new(\"a/b\").display(),\n\
        c.get(),\n\
        Duration::from_millis(1500).as_secs(),\n\
        m.len(),\n\
        Rc::strong_count(&r)\n\
    );\n\
}\n";
    let dir = std::env::temp_dir().join(format!("busty-stdin-demand-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let from_file = dir.join("from_file");
    let file = compile_from_file(SOURCE, &dir, &from_file);
    let from_stdin = dir.join("from_stdin");
    let stdin = compile_from_stdin(SOURCE, &from_stdin);
    if let Some(stderr) = file.as_ref().err().or(stdin.as_ref().err()) {
        let _ = std::fs::remove_dir_all(&dir);
        panic!("a crate naming the demand-only modules was refused:\n{stderr}");
    }
    let ran_file = Command::new(&from_file).output().expect("the file binary runs");
    let ran_stdin = Command::new(&from_stdin).output().expect("the stdin binary runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(ran_file.status.success() && ran_stdin.status.success(), "a binary did not exit cleanly");
    assert_eq!(String::from_utf8_lossy(&ran_file.stdout), "a/b 9 1 1 1\n");
    assert_eq!(
        String::from_utf8_lossy(&ran_stdin.stdout),
        String::from_utf8_lossy(&ran_file.stdout),
        "the stdin route compiled to a different program than the file route"
    );
}
