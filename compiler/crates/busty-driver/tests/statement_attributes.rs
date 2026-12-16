//! A lint level written on a statement is inert: `allow`, `warn`, `deny`, `forbid`
//! and `expect` decide how loudly a diagnostic is reported, so rustc builds the
//! statement and runs it as though the attribute were not written there. `zmij`
//! 1.0.23 writes `#[cfg_attr(not(target_feature = "sse4.1"), allow(unused_mut))]` on
//! a `let` at `src/lib.rs:1209` and the same family behind an `all(...)`/`neon`
//! predicate at `:1318`, which is where that crate stopped before this rule.
//!
//! Both directions are here because either one alone is passable by a wrong build: a
//! compiler that dropped every statement attribute would agree with rustc on the five
//! inert names and also silently accept `#[repr(C)] let y = 1;`, which rustc refuses;
//! a compiler that refused them all could never compile the crate.
//!
//! Expected output is rustc's, from the toolchain on this host: the `same_as_rustc`
//! arm builds the same source with `rustc` and compares stdout byte for byte.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-stmt-attr-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Build one program with `compiler` and run it: `(stdout, stderr)`.
fn build_and_run(compiler: &Path, source: &str, name: &str) -> (String, String) {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(compiler)
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("the compiler runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(built.status.success(), "{} refused the program:\n{stderr}", compiler.display());
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        ran.status.success(),
        "the program exited {:?}:\n{}",
        ran.status.code(),
        String::from_utf8_lossy(&ran.stderr)
    );
    (String::from_utf8_lossy(&ran.stdout).into_owned(), stderr)
}

/// The stdout both compilers must produce from one program.
fn same_as_rustc(source: &str, name: &str) -> String {
    let (ours, _) = build_and_run(&bustc(), source, name);
    let (theirs, _) = build_and_run(Path::new("rustc"), source, name);
    assert_eq!(ours, theirs, "`{name}` printed differently than under rustc");
    ours
}

/// What `compiler` says when it refuses one program.
fn refused(compiler: &Path, source: &str, name: &str) -> String {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(compiler)
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("the compiler runs");
    let _ = std::fs::remove_dir_all(&dir);
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(!built.status.success(), "{} accepted a program it has no rule for:\n{source}", compiler.display());
    stderr
}

/// Every lint level rustc accepts on a statement is dropped and the program runs.
///
/// Each of the five names is written on its own `let`, and the values are read back
/// afterwards, so a build that dropped the *statement* instead of the attribute
/// fails on the binding rather than quietly printing something shorter.
#[test]
fn a_lint_level_on_a_statement_runs_the_same_under_both_compilers() {
    let out = same_as_rustc(
        r#"
fn main() {
    #[allow(unused_mut)]
    let mut p = 1u32;
    #[warn(unused)]
    let w = 2u32;
    #[deny(unused)]
    let d = 3u32;
    #[forbid(unused)]
    let f = 4u32;
    #[expect(unused)]
    let e = 5u32;
    println!("{} {} {} {} {}", p, w, d, f, e);
}
"#,
        "levels",
    );
    assert_eq!(out, "1 2 3 4 5\n");
}

/// `zmij`'s own two shapes: the lint level reaches the statement through a
/// `cfg_attr`, once on a `let mut` whose mutability is unused on this target and
/// once through a multi-line `not(any(all(..), all(..)))` predicate.
#[test]
fn a_lint_level_a_cfg_attr_writes_on_a_statement_runs_the_same_under_both_compilers() {
    let out = same_as_rustc(
        r#"
fn main() {
    #[cfg_attr(not(target_feature = "sse4.1"), allow(unused_mut))]
    let mut p: u32 = 1;
    p += 2;
    #[cfg_attr(
        not(any(
            all(target_arch = "x86_64", target_feature = "sse4.1", not(miri)),
            all(target_arch = "aarch64", target_feature = "neon", not(miri)),
        )),
        allow(unused_variables)
    )]
    let tail = 4u32;
    println!("{} {}", p, tail);
}
"#,
        "cfg-attr",
    );
    assert_eq!(out, "3 4\n");
}

/// The names the table does not carry still refuse, by their own name.
///
/// `repr`, `inline` and `track_caller` change layout or selection elsewhere and rustc
/// refuses all three on a statement; `mystery` is a name no build has classified. The
/// refusal may not say `cfg_attr` for the last two rows — what is refused is what the
/// predicate wrote.
#[test]
fn an_effectful_or_unknown_attribute_on_a_statement_is_refused_by_name() {
    for (name, source) in [
        ("repr(C)", "fn main() { #[repr(C)] let y = 1; println!(\"{}\", y); }"),
        ("inline", "fn main() { #[inline] let y = 1; println!(\"{}\", y); }"),
        ("track_caller", "fn main() { #[track_caller] let y = 1; println!(\"{}\", y); }"),
        ("mystery", "fn main() { #[mystery] let y = 1; println!(\"{}\", y); }"),
        ("inline", "fn main() { #[cfg_attr(all(), allow(unused), inline)] let y = 1; println!(\"{}\", y); }"),
    ] {
        let stderr = refused(&bustc(), source, "refused");
        assert!(
            stderr.contains(&format!("the attribute `{name}` on a statement")),
            "`{name}` was not the name the refusal carried:\n{stderr}"
        );
        assert!(!stderr.contains("`cfg_attr`"), "the refusal named the meta-attribute:\n{stderr}");
    }
}
