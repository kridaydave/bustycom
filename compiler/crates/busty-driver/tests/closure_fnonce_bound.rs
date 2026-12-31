//! A closure argument gets its parameter and return types from a callee's
//! `FnOnce(..) -> ..` bound, including when the bound's return type is an ADT.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn rustc() -> PathBuf {
    std::env::var_os("RUSTC_REAL").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("rustc"))
}

fn scratch(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("bustc-fnonce-bound-{}-{name}-{nanos}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn run_both(name: &str, source: &str) -> (String, String) {
    let compile = |compiler: &std::path::Path, dir: &PathBuf| {
        let src = dir.join("probe.rs");
        std::fs::write(&src, source).expect("the program");
        let binary = dir.join("probe");
        let out = Command::new(compiler)
            .args(["--edition=2021", "-o"])
            .arg(&binary)
            .arg(&src)
            .output()
            .expect("the compiler runs");
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(out.status.success(), "{name}: `{}` refused the program:\n{stderr}", compiler.display());
        let ran = Command::new(&binary).output().expect("the program runs");
        assert_eq!(ran.status.code(), Some(0), "{name}: the program exited non-zero");
        String::from_utf8_lossy(&ran.stdout).into_owned()
    };
    let theirs = compile(&rustc(), &scratch(&format!("{name}-rustc")));
    let ours = compile(&bustc(), &scratch(&format!("{name}-bustc")));
    (ours, theirs)
}

#[test]
fn a_fnonce_bound_types_the_closure_argument_and_result_payload() {
    let source = "\
enum Res<T, E> { Ok(T), Err(E) }
fn take<F>(f: F) -> Result<u32, ()>
where
    F: FnOnce(&str) -> Result<u32, ()>,
{
    f(\"abc\")
}
fn take_custom<F>(f: F) -> Res<u32, ()>
where
    F: FnOnce(&str) -> Res<u32, ()>,
{
    f(\"abc\")
}
fn main() {
    let a = take(|s| Ok(s.len() as u32)).unwrap();
    let b = take(|s: &str| Ok(s.len() as u32)).unwrap();
    let c = match take_custom(|s| Res::Ok(s.len() as u32)) {
        Res::Ok(v) => v,
        Res::Err(()) => 0,
    };
    println!(\"{a} {b} {c}\");
}
";
    let (ours, theirs) = run_both("fn-once", source);
    assert_eq!(ours, theirs, "the bytes differ from rustc's");
    assert_eq!(ours, "3 3 3\n");
}

/// A closure type argument settles the blanket impl's `T` from its own
/// `FnOnce(..) -> Result<T, ()>` row, exactly as a function item does, so the
/// projection over the generic parameter is `Result<u32, ()>` for both.
#[test]
fn a_closure_type_argument_settles_the_projected_output() {
    let source = "\
trait Call {
    type Out;
    fn call(self, s: &str) -> Result<Self::Out, ()>;
}
impl<F, T> Call for F
where
    F: FnOnce(&str) -> Result<T, ()>,
{
    type Out = T;
    fn call(self, s: &str) -> Result<Self::Out, ()> {
        self(s)
    }
}
fn via<T: Call>(x: T, s: &str) -> Result<T::Out, ()> {
    x.call(s)
}
fn item(s: &str) -> Result<u32, ()> {
    if s.is_empty() { Err(()) } else { Ok(4) }
}
fn main() {
    let c = |s: &str| -> Result<u32, ()> { if s.is_empty() { Err(()) } else { Ok(4) } };
    let a = match via(item, \"x\") { Ok(v) => v, Err(()) => 0 };
    let b = match via(c, \"x\") { Ok(v) => v, Err(()) => 0 };
    println!(\"{a} {b}\");
}
";
    let (ours, theirs) = run_both("fn-once-projection", source);
    assert_eq!(ours, theirs, "the bytes differ from rustc's");
    assert_eq!(ours, "4 4\n");
}
