//! Matching on `*kind` where `kind` is an owned value with a user `Deref` borrows
//! the pointee through the deref reference; the match does not move it.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn a_match_on_a_user_deref_pointee_reads_without_moving() {
    let dir = std::env::temp_dir().join(format!("bustc-match-deref-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
use std::ops::Deref;

struct Sp<T> {
    val: T,
}

impl<T> Deref for Sp<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.val
    }
}

enum Kind {
    Arg(u32),
    Other,
}

fn main() {
    let arg = Sp { val: Kind::Arg(7) };
    if matches!(*arg, Kind::Arg(_)) {
        println!("arg");
    }
    let other = Sp { val: Kind::Other };
    if matches!(*other, Kind::Arg(_)) {
        println!("arg");
    } else {
        println!("other");
    }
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
        "the deref match compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "arg\nother\n");
}
