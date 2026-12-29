//! `Cow<B>::into_owned` works for a sized owned type beyond `str`.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn cow_into_owned_clones_borrowed_and_moves_owned() {
    let dir = std::env::temp_dir().join(format!("bustc-cow-owned-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
use std::borrow::Cow;
#[derive(Clone)]
struct S(String);
fn main() {
    let s = S(String::from("hi"));
    let c: Cow<'_, S> = Cow::Borrowed(&s);
    println!("{}", c.into_owned().0);
    let c2: Cow<'_, S> = Cow::Owned(S(String::from("yo")));
    println!("{}", c2.into_owned().0);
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
        "Cow<B>::into_owned compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "hi\nyo\n");
}
