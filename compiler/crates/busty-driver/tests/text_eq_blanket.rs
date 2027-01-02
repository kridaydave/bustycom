//! A foreign type whose crate writes a blanket `PartialEq<T: ?Sized + AsRef<str>>`
//! compares against text through its `Display` text, as `proc_macro2::Ident` does
//! in `syn`'s `ident == token` — and the value is not moved by the comparison.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn rustc() -> PathBuf {
    std::env::var_os("RUSTC_REAL").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("rustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-text-eq-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

const DEP: &str = "\
pub struct Word(pub u64);

impl core::fmt::Display for Word {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        write!(f, \"{}\", self.0)
    }
}

impl<T: ?Sized + AsRef<str>> PartialEq<T> for Word {
    fn eq(&self, other: &T) -> bool {
        self.to_string() == other.as_ref()
    }
}
";

const APP: &str = "\
fn main() {
    let w = dep::Word(7);
    let same = w == \"7\";
    let diff = w != \"8\";
    println!(\"{} {} {}\", same, diff, w.0);
}
";

#[test]
fn a_foreign_blanket_partial_eq_compares_through_its_display_text() {
    let dir = scratch("cross");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(dir.join("dep.rs"), DEP).expect("the dependency");
    let built = Command::new(bustc())
        .args(["--crate-name", "dep", "--edition=2024", "--crate-type", "lib", "--emit=dep-info,metadata,link", "--out-dir"])
        .arg(&out)
        .arg(dir.join("dep.rs"))
        .output()
        .expect("bustc runs");
    assert!(built.status.success(), "the dependency compiles:\n{}", String::from_utf8_lossy(&built.stderr));
    let side = std::fs::read_to_string(out.join("libdep.rmeta")).expect("the image");
    assert!(side.lines().any(|line| line == "text-eq\tWord"), "the blanket equality is recorded: {side}");
    std::fs::write(dir.join("app.rs"), APP).expect("the program");
    let binary = dir.join("app");
    let built = Command::new(bustc())
        .args(["--crate-name", "app", "--edition=2024", "--out-dir"])
        .arg(&out)
        .arg("-o")
        .arg(&binary)
        .arg("-L")
        .arg(format!("dependency={}", out.display()))
        .arg("--extern")
        .arg(format!("dep={}", out.join("libdep.rlib").display()))
        .arg(dir.join("app.rs"))
        .output()
        .expect("bustc runs");
    assert!(built.status.success(), "the program builds:\n{}", String::from_utf8_lossy(&built.stderr));
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "true true 7\n");

    let rustc_out = dir.join("rustc-out");
    std::fs::create_dir_all(&rustc_out).expect("an output directory");
    let built = Command::new(rustc())
        .args(["--crate-name", "dep", "--edition", "2024", "--crate-type", "lib", "--out-dir"])
        .arg(&rustc_out)
        .arg(dir.join("dep.rs"))
        .output()
        .expect("rustc runs");
    assert!(built.status.success(), "rustc builds the dependency:\n{}", String::from_utf8_lossy(&built.stderr));
    let rustc_bin = dir.join("rustc-app");
    let built = Command::new(rustc())
        .args(["--edition", "2024", "--out-dir"])
        .arg(&rustc_out)
        .arg("-o")
        .arg(&rustc_bin)
        .arg("-L")
        .arg(format!("dependency={}", rustc_out.display()))
        .arg("--extern")
        .arg(format!("dep={}", rustc_out.join("libdep.rlib").display()))
        .arg(dir.join("app.rs"))
        .output()
        .expect("rustc runs");
    assert!(built.status.success(), "rustc builds the program:\n{}", String::from_utf8_lossy(&built.stderr));
    let ran = Command::new(&rustc_bin).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "true true 7\n");
}

const BOUND_DEP: &str = "\
pub struct Word(pub u64);

impl core::fmt::Display for Word {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        write!(f, \"{}\", self.0)
    }
}

impl PartialEq for Word {
    fn eq(&self, other: &Word) -> bool {
        self.0 == other.0
    }
}

impl<T: ?Sized + AsRef<str>> PartialEq<T> for Word {
    fn eq(&self, other: &T) -> bool {
        self.to_string() == other.as_ref()
    }
}

pub fn word_eq<I>(w: &Word, other: &I) -> bool
where
    Word: PartialEq<I>,
{
    w == other
}
";

const BOUND_APP: &str = "\
fn main() {
    let w = dep::Word(7);
    println!(\"{} {}\", dep::word_eq(&w, &String::from(\"7\")), dep::word_eq(&w, &String::from(\"8\")));
}
";

#[test]
fn a_bound_text_eq_generic_body_compares_through_text() {
    let dir = scratch("bound");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(dir.join("dep.rs"), BOUND_DEP).expect("the dependency");
    let built = Command::new(bustc())
        .args(["--crate-name", "dep", "--edition=2024", "--crate-type", "lib", "--emit=dep-info,metadata,link", "--out-dir"])
        .arg(&out)
        .arg(dir.join("dep.rs"))
        .output()
        .expect("bustc runs");
    assert!(built.status.success(), "the dependency compiles:\n{}", String::from_utf8_lossy(&built.stderr));
    std::fs::write(dir.join("app.rs"), BOUND_APP).expect("the program");
    let binary = dir.join("app");
    let built = Command::new(bustc())
        .args(["--crate-name", "app", "--edition=2024", "--out-dir"])
        .arg(&out)
        .arg("-o")
        .arg(&binary)
        .arg("-L")
        .arg(format!("dependency={}", out.display()))
        .arg("--extern")
        .arg(format!("dep={}", out.join("libdep.rlib").display()))
        .arg(dir.join("app.rs"))
        .output()
        .expect("bustc runs");
    assert!(built.status.success(), "the program builds:\n{}", String::from_utf8_lossy(&built.stderr));
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "true false\n");
}
