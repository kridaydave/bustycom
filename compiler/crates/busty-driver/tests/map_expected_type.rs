//! `Option::map` and `Result::map` carry the enclosing return type into the
//! mapper, so `Box::new` settles the type it allocates from that expected answer.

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
    let dir = std::env::temp_dir().join(format!("bustc-map-expected-{}-{name}-{nanos}", std::process::id()));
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
fn map_carries_the_expected_box_type_into_box_new() {
    let source = "\
fn parse_option<T>() -> Option<T> { None }
fn parse_result<T>() -> Result<T, ()> { Err(()) }
fn opt<T>() -> Option<Box<T>> { parse_option().map(Box::new) }
fn opt_closure<T>() -> Option<Box<T>> { parse_option().map(|x| Box::new(x)) }
fn res<T>() -> Result<Box<T>, ()> { parse_result().map(Box::new) }
fn res_closure<T>() -> Result<Box<T>, ()> { parse_result().map(|x| Box::new(x)) }
fn main() {
    let _: Option<Box<u32>> = opt::<u32>();
    let _: Option<Box<u32>> = opt_closure::<u32>();
    let _: Result<Box<u32>, ()> = res::<u32>();
    let _: Result<Box<u32>, ()> = res_closure::<u32>();
    println!(\"ok\");
}
";
    let (ours, theirs) = run_both("box-new", source);
    assert_eq!(ours, theirs, "the bytes differ from rustc's");
    assert_eq!(ours, "ok\n");
}
