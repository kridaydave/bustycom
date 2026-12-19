//! A carried signature that names a type this build ships, by the path a program
//! writes.
//!
//! `dep` answers `std::cmp::Ordering` from an inherent method, and implements its
//! own trait for `proc_macro::Literal` — the shape `proc-macro2` writes. Both are
//! types the **dependent** did not ask for: `app` never writes `cmp`, `Ord` or
//! `proc_macro`, so its surface was spliced without the fragment `Ordering` lives
//! in, and the reader bound neither signature. It reported `S::cmp_with` as a
//! signature this build cannot represent and withheld `proc_macro::Literal::valid`
//! by name, for a program that calls neither of them wrongly.
//!
//! The `Ordering` half is compared with rustc on the two binaries' stdout, exit
//! status and first stderr line. The `proc_macro` half cannot be: `proc_macro` is
//! a crate rustc offers only to a procedural-macro build, so rustc refuses the
//! dependency itself, and this compiler's surface — spliced into a crate that
//! names it — is the only instrument that can answer. That half is asserted on the
//! build succeeding and on the old refusal being absent, which is the claim.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// A workspace `name` holds, written from the files given. The directory is named
/// for the test rather than for the process: CI runs one test at a time, and a
/// name keyed on the pid alone collides with a concurrent run of the same test.
struct Staged {
    workspace: PathBuf,
    tmp: PathBuf,
}

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.workspace);
    }
}

fn staged(name: &str, files: &[(&str, &str)]) -> Staged {
    let dir = std::env::temp_dir().join(format!("bustc-carried-shipped-path-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    let tmp = dir.join("tmp");
    std::fs::create_dir_all(&tmp).expect("a temp root");
    for (at, body) in files {
        let target = dir.join(at);
        std::fs::create_dir_all(target.parent().expect("a parent directory")).expect("a directory");
        std::fs::write(&target, body).unwrap_or_else(|e| panic!("write {at}: {e}"));
    }
    Staged { workspace: dir, tmp }
}

fn cargo_build(staged: &Staged, rustc: &Path) -> Output {
    Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()))
        .arg("build")
        .arg("--offline")
        .current_dir(&staged.workspace)
        .env("RUSTC", rustc)
        .env("TMPDIR", &staged.tmp)
        .env("CARGO_TARGET_DIR", staged.workspace.join("target"))
        .env_remove("RUSTC_WRAPPER")
        .env_remove("RUSTC_WORKSPACE_WRAPPER")
        .env_remove("RUSTC_BOOTSTRAP")
        .output()
        .expect("cargo runs")
}

fn first_stderr_line(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).lines().find(|line| !line.trim().is_empty()).unwrap_or("").to_owned()
}

const ORDERING_FILES: &[(&str, &str)] = &[
    ("Cargo.toml", "[workspace]\nmembers = [\"dep\", \"app\"]\nresolver = \"2\"\n"),
    ("dep/Cargo.toml", "[package]\nname = \"dep\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"),
    (
        "dep/src/lib.rs",
        r#"pub struct S(pub u8);

pub struct Tagged(pub u8);

impl S {
    pub fn cmp_with(&self, other: &S) -> std::cmp::Ordering {
        self.0.cmp(&other.0)
    }

    pub fn tagged(&self) -> Tagged {
        Tagged(self.0 + 1)
    }
}
"#,
    ),
    (
        "app/Cargo.toml",
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\ndep = { path = \"../dep\" }\n",
    ),
    (
        "app/src/main.rs",
        r#"fn main() {
    let a = dep::S(1);
    let b = dep::S(7);
    if a.cmp_with(&b) == a.cmp_with(&b) {
        println!("cmp eq");
    } else {
        println!("cmp ne");
    }
    println!("tagged {}", a.tagged().0);
}
"#,
    ),
];

#[test]
fn a_carried_signature_naming_a_shipped_type_binds() {
    let rustc = match std::env::var("RUSTC") {
        Ok(named) if Path::new(&named) != bustc() => named,
        _ => "rustc".to_owned(),
    };

    // The `Ordering` half: `app` names no `cmp`, no `Ord` and no `Ordering`, so the
    // only thing that can keep the fragment the answer type lives in is the
    // dependency's image.
    let ours = staged("ordering-bustc", ORDERING_FILES);
    let theirs = staged("ordering-rustc", ORDERING_FILES);
    let built = cargo_build(&ours, &bustc());
    assert!(
        built.status.success(),
        "this compiler did not build the cross-crate workspace:\n{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let reference = cargo_build(&theirs, Path::new(&rustc));
    assert!(
        reference.status.success(),
        "rustc did not build the cross-crate workspace:\n{}",
        String::from_utf8_lossy(&reference.stderr)
    );
    let from_ours = Command::new(ours.workspace.join("target/debug/app")).output().expect("this compiler's binary runs");
    let from_theirs =
        Command::new(theirs.workspace.join("target/debug/app")).output().expect("rustc's binary runs");
    assert_eq!(from_ours.status.code(), from_theirs.status.code(), "the two binaries disagree on the exit status");
    assert_eq!(
        String::from_utf8_lossy(&from_ours.stdout),
        String::from_utf8_lossy(&from_theirs.stdout),
        "the two binaries print different stdout"
    );
    assert_eq!(
        first_stderr_line(&from_ours),
        first_stderr_line(&from_theirs),
        "the two binaries disagree on the first stderr line"
    );

    // The `proc_macro` half: the self type of a carried trait impl, spelled the way
    // `proc-macro2` spells it. rustc refuses this dependency by name — the crate is
    // offered only to a procedural-macro build — so the reference here is the
    // sentence this compiler used to print, and the call that used to be refused.
    let pm_ours = staged("proc-macro-bustc", PROC_MACRO_FILES);
    let pm_built = cargo_build(&pm_ours, &bustc());
    let pm_stderr = String::from_utf8_lossy(&pm_built.stderr);
    assert!(pm_built.status.success(), "this compiler did not build the proc_macro workspace:\n{pm_stderr}");
    for old in [
        "a signature this build cannot represent",
        "a type this build cannot spell here",
        "the item is withheld",
    ] {
        assert!(!pm_stderr.contains(old), "the old refusal is still printed ({old}):\n{pm_stderr}");
    }

    // And the same carried path in a crate that never writes `proc_macro` itself:
    // `proc-macro2`'s dependants are mostly this shape, and a signature that crossed
    // the surface used to be refused outright because the surface was spliced only
    // for a crate whose own text named it.
    let unasked = staged("proc-macro-unasked", PROC_MACRO_UNASKED_FILES);
    let unasked_built = cargo_build(&unasked, &bustc());
    let unasked_stderr = String::from_utf8_lossy(&unasked_built.stderr);
    assert!(
        unasked_built.status.success(),
        "this compiler did not build a dependent that never names `proc_macro`:\n{unasked_stderr}"
    );
    for old in ["a signature this build cannot represent", "a type this build cannot spell here"] {
        assert!(!unasked_stderr.contains(old), "the old refusal is still printed ({old}):\n{unasked_stderr}");
    }
    let ran = Command::new(unasked.workspace.join("target/debug/app")).output().expect("the binary runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "3\n", "the carried signature bound to the wrong thing");
}

const PROC_MACRO_UNASKED_FILES: &[(&str, &str)] = &[
    ("Cargo.toml", "[workspace]\nmembers = [\"dep\", \"app\"]\nresolver = \"2\"\n"),
    ("dep/Cargo.toml", "[package]\nname = \"dep\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"),
    (
        "dep/src/lib.rs",
        r#"extern crate proc_macro;

pub struct Span(pub u8);

impl Span {
    pub fn unwrap(&self) -> proc_macro::Span {
        proc_macro::Span::call_site()
    }

    pub fn from(other: proc_macro::Span) -> Span {
        let _ = other;
        Span(0)
    }
}
"#,
    ),
    (
        "app/Cargo.toml",
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\ndep = { path = \"../dep\" }\n",
    ),
    (
        "app/src/main.rs",
        r#"fn main() {
    let s = dep::Span(3);
    println!("{}", s.0);
}
"#,
    ),
];

const PROC_MACRO_FILES: &[(&str, &str)] = &[
    ("Cargo.toml", "[workspace]\nmembers = [\"dep\", \"app\"]\nresolver = \"2\"\n"),
    ("dep/Cargo.toml", "[package]\nname = \"dep\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"),
    (
        "dep/src/lib.rs",
        r#"extern crate proc_macro;

pub trait Valid {
    fn valid(&self) -> bool;
}

impl Valid for proc_macro::Literal {
    fn valid(&self) -> bool {
        true
    }
}
"#,
    ),
    (
        "app/Cargo.toml",
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\ndep = { path = \"../dep\" }\n",
    ),
    (
        "app/src/main.rs",
        r#"extern crate proc_macro;

use dep::Valid;

fn valid_of(literal: proc_macro::Literal) -> bool {
    literal.valid()
}

fn main() {
    let check: fn(proc_macro::Literal) -> bool = valid_of;
    let _ = check;
    println!("ok");
}
"#,
    ),
];
