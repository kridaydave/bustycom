//! `for x in it` over a mutably borrowed generic iterator: rustc's
//! `impl<I: Iterator + ?Sized> Iterator for &mut I` makes the loop bind the
//! pointee's item, not `&mut Item`.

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
    let dir = std::env::temp_dir().join(format!("bustc-mut-ref-iter-{}-{name}-{nanos}", std::process::id()));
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
fn a_for_loop_over_a_mutably_borrowed_iterator_binds_the_item() {
    let source = "\
fn sum<I: Iterator<Item = u32>>(it: &mut I) -> u32 {
    let mut n = 0u32;
    for x in it { n += x; }
    n
}
fn main() {
    let mut v = vec![1u32, 2, 3].into_iter();
    println!(\"{}\", sum(&mut v));
}
";
    let (ours, theirs) = run_both("direct", source);
    assert_eq!(ours, theirs, "the bytes differ from rustc's");
    assert_eq!(ours, "6\n");
}

#[test]
fn a_for_loop_over_a_borrowed_iterator_value_binds_the_item() {
    let source = "\
fn sum<I: Iterator<Item = u32>>(mut it: I) -> u32 {
    let mut n = 0u32;
    for x in &mut it { n += x; }
    n
}
fn main() {
    let v = vec![1u32, 2, 3].into_iter();
    println!(\"{}\", sum(v));
}
";
    let (ours, theirs) = run_both("borrowed", source);
    assert_eq!(ours, theirs, "the bytes differ from rustc's");
    assert_eq!(ours, "6\n");
}

#[test]
fn a_for_loop_over_a_mutably_borrowed_iterator_destructures_the_item() {
    let source = "\
fn count<I: Iterator<Item = (usize, char)>>(chars: &mut I) -> usize {
    let mut n = 0usize;
    for (_, ch) in chars {
        let _ = ch;
        n += 1;
    }
    n
}
fn main() {
    let text = \"abc\";
    let mut chars = text.char_indices();
    println!(\"{}\", count(&mut chars));
}
";
    let (ours, theirs) = run_both("destructured", source);
    assert_eq!(ours, theirs, "the bytes differ from rustc's");
    assert_eq!(ours, "3\n");
}
