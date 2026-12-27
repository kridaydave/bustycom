//! A foreign trait's associated function whose answer names `Self` in a
//! generic position — `Deserialize::deserialize(d) -> Result<Self, D::Error>` —
//! is dispatched at the type the expected answer settles, and the method's
//! carried generic body crosses the crate boundary.
//!
//! The dependent never calls it at a concrete type; it compiles the call inside
//! a generic function, which is where `serde_json`'s
//! `Deserialize::deserialize(value)` in `unit_variant` sits.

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
    let dir = std::env::temp_dir().join(format!("bustc-trait-assoc-{}-{name}-{nanos}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn run_on(args: &[&std::ffi::OsStr]) -> (Option<i32>, String, String) {
    let output = Command::new(bustc()).args(args).output().expect("bustc runs");
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

const DEP: &str = "\
pub trait Visitor<'de> {
    type Value;
}

pub struct UnitVisitor;

impl<'de> Visitor<'de> for UnitVisitor {
    type Value = ();
}

pub trait Deserializer<'de>: Sized {
    type Error;
    fn deserialize_unit<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>;
}

pub trait Deserialize<'de>: Sized {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>;
}

impl<'de> Deserialize<'de> for () {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_unit(UnitVisitor)
    }
}
";

const APP: &str = "\
extern crate dep;
use dep::{Deserialize, Deserializer};

fn run<D>(d: D) -> Result<(), ()>
where
    D: Deserializer<'static, Error = ()>,
{
    Deserialize::deserialize(d)
}

fn main() {
    println!(\"ok\");
}
";

fn dependency(dir: &PathBuf) -> PathBuf {
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(dir.join("dep.rs"), DEP).expect("the dependency");
    let (code, _, stderr) = run_on(&[
        "--crate-name".as_ref(),
        "dep".as_ref(),
        "--edition=2024".as_ref(),
        "--crate-type".as_ref(),
        "lib".as_ref(),
        "--emit=dep-info,metadata,link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        dir.join("dep.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the dependency compiles:\n{stderr}");
    out
}

fn program_on(dir: &PathBuf, out: &PathBuf, source: &str) -> (Option<i32>, String, String) {
    std::fs::write(dir.join("app.rs"), source).expect("the program");
    let binary = dir.join("app");
    let (code, stdout, stderr) = run_on(&[
        "--crate-name".as_ref(),
        "app".as_ref(),
        "--edition=2024".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        "-o".as_ref(),
        binary.as_os_str(),
        "-L".as_ref(),
        format!("dependency={}", out.display()).as_ref(),
        "--extern".as_ref(),
        format!("dep={}", out.join("libdep.rlib").display()).as_ref(),
        dir.join("app.rs").as_os_str(),
    ]);
    if code != Some(0) {
        return (code, stdout, stderr);
    }
    let ran = Command::new(&binary).output().expect("the program runs");
    (ran.status.code(), String::from_utf8_lossy(&ran.stdout).into_owned(), stderr)
}

fn rustc_program(dir: &PathBuf, source: &str) -> String {
    let out = dir.join("rustc-out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(rustc())
        .args(["--crate-name", "dep", "--edition", "2024", "--crate-type", "lib", "--out-dir"])
        .arg(&out)
        .arg(dir.join("dep.rs"))
        .output()
        .expect("rustc runs");
    assert!(built.status.success(), "the dependency builds under rustc:\n{}", String::from_utf8_lossy(&built.stderr));
    std::fs::write(dir.join("app.rs"), source).expect("the program");
    let binary = dir.join("rustc-app");
    let built = Command::new(rustc())
        .args(["--edition", "2024", "--out-dir"])
        .arg(&out)
        .arg("-o")
        .arg(&binary)
        .arg("--extern")
        .arg(format!("dep={}", out.join("libdep.rlib").display()))
        .arg(dir.join("app.rs"))
        .output()
        .expect("rustc runs");
    assert!(built.status.success(), "the program builds under rustc:\n{}", String::from_utf8_lossy(&built.stderr));
    let ran = Command::new(&binary).output().expect("the program runs");
    String::from_utf8_lossy(&ran.stdout).into_owned()
}

#[test]
fn a_foreign_trait_assoc_fn_inferred_from_its_return_type_is_called() {
    let dir = scratch("assoc-inference");
    let out = dependency(&dir);
    let (code, stdout, stderr) = program_on(&dir, &out, APP);
    assert_eq!(code, Some(0), "the program builds and runs:\n{stderr}");
    assert_eq!(stdout, rustc_program(&dir, APP), "and prints what rustc prints for it");
}
