//! `iter().last()` on an iterator chain lowered to a temporary `Vec` must not
//! require a named place for the temporary receiver.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn an_iterator_chains_last_reads_a_temporary_sequence() {
    let dir = std::env::temp_dir().join(format!("bustc-iter-last-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
struct Arg { last: bool }
impl Arg { fn is_last_set(&self) -> bool { self.last } }
struct Cmd { positionals: Vec<Arg> }
impl Cmd {
    fn get_positionals(&self) -> impl Iterator<Item = &Arg> { self.positionals.iter() }
}
fn main() {
    let c = Cmd { positionals: vec![Arg { last: false }, Arg { last: true }] };
    let x = c.get_positionals().last().map(|p| !p.is_last_set()).unwrap_or_default();
    println!("{}", x);
}
"#,
    )
    .expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let compiled = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .args(["--error-format=json", "--out-dir"])
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    assert!(
        compiled.status.success(),
        "the temporary iterator-chain last compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "false\n");
}
