//! A carried default trait method instantiated for the unsized `str` receiver
//! borrows `self` as the `&str` view the compiler already models.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-str-receiver-borrow-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn build_dep(compiler: &Path, dir: &Path) -> (bool, String) {
    let file = dir.join("dep.rs");
    std::fs::write(
        &file,
        r#"
pub trait Tok {
    fn to_stream(&self) -> usize;
    fn into_stream(self) -> usize
    where
        Self: Sized,
    {
        self.to_stream()
    }
}

impl Tok for str {
    fn to_stream(&self) -> usize {
        7
    }
}
"#,
    )
    .expect("the dependency");
    let out = Command::new(compiler)
        .args(["--edition=2021", "--crate-name", "dep", "--crate-type", "lib", "--emit=metadata,link"])
        .arg("-o")
        .arg(dir.join("libdep.rlib"))
        .arg(&file)
        .output()
        .expect("the compiler runs");
    (out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn a_str_receiver_borrows_as_the_text_view() {
    let dir = scratch();
    let (built, stderr) = build_dep(&bustc(), &dir);
    assert!(built, "the dependency did not build:\n{stderr}");
    let file = dir.join("probe.rs");
    std::fs::write(
        &file,
        r#"
use dep::Tok;

fn main() {
    let s: &str = "hi";
    println!("{}", s.into_stream());
}
"#,
    )
    .expect("the program");
    let out = Command::new(bustc())
        .args(["--edition=2021", "--extern"])
        .arg(format!("dep={}", dir.join("libdep.rlib").display()))
        .arg("-L")
        .arg(&dir)
        .arg("-o")
        .arg(dir.join("probe"))
        .arg(&file)
        .output()
        .expect("the compiler runs");
    assert!(
        out.status.success(),
        "the str receiver borrows; stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let ran = Command::new(dir.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "7\n");
}
