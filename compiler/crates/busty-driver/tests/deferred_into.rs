//! A `.into()` whose target is only named by a later use of the containing local.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn into_target_settles_from_a_later_use() {
    let dir = std::env::temp_dir().join(format!("bustc-deferred-into-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let source = dir.join("into.rs");
    std::fs::write(
        &source,
        r#"struct Ident;
struct PathSegment;
struct Path;
impl<T> From<T> for Path where T: Into<PathSegment> {
    fn from(_segment: T) -> Path { Path }
}
impl<T> From<T> for PathSegment where T: Into<Ident> {
    fn from(_ident: T) -> PathSegment { PathSegment }
}
struct Attr<T>(Option<T>);
impl<T> Attr<T> {
    fn none() -> Self { Attr(None) }
    fn set(&mut self, value: T) { self.0 = Some(value); }
    fn get(self) -> Option<T> { self.0 }
}
fn main() {
    let mut remote = Attr::none();
    remote.set(Ident.into());
    let _: Option<Path> = remote.get();
    println!("ok");
}
"#,
    )
    .expect("the program is written out");
    let binary = dir.join("into");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("-o")
        .arg(&binary)
        .arg(&source)
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "this build deferred the wrong conversion:\n{stderr}");
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "ok\n", "stderr: {}", String::from_utf8_lossy(&ran.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}
