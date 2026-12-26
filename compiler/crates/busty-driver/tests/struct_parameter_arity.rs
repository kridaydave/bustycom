//! A dependency's generic struct declares its parameters, and a dependent naming
//! them is held to rustc's arity — and to its *shape*.
//!
//! The metadata image carried a foreign struct's path, symbol and members and
//! **not its parameters**, so every foreign generic type read as taking none:
//! `fn probe(_: &dep::Impossible<u8, u8>)` was `E0107: expected 0, found 2`.
//! `serde::ser::Impossible<T, E>` is the shape that found it, through
//! `impl Serialize for Impossible<T, E>`.
//!
//! The members were the second half of the same defect: a field whose type is a
//! parameter arrived as `opaque:8/8`, so the type was nameable but *sixteen* bytes
//! wide where rustc says two. A parameter is therefore carried by its position
//! (`param:0`) and the dependent substitutes the arguments it wrote, which is what
//! makes `size_of` agree rather than "a foreign generic's shape is its size".
//!
//! Each test builds the dependency and the dependent with the same compiler, and
//! the two compilers' programs are compared byte for byte.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn rustc() -> PathBuf {
    std::env::var_os("RUSTC_REAL").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("rustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-struct-params-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// The dependency: a struct taking two parameters, one whose fields are those
/// parameters, and one whose second parameter declares a default.
const DEP: &str = r#"
pub struct Impossible<T, E> {
    t: T,
    e: E,
}

pub struct Buffer<T = u8> {
    bytes: T,
}
"#;

fn build_dep(compiler: &Path, dir: &Path, src: &str) -> (bool, String) {
    let file = dir.join("dep.rs");
    std::fs::write(&file, src).expect("the dependency");
    let out = Command::new(compiler)
        .args(["--edition=2021", "--crate-name", "dep", "--crate-type", "lib", "--emit=metadata,link"])
        .arg("-o")
        .arg(dir.join("libdep.rlib"))
        .arg(&file)
        .output()
        .expect("the compiler runs");
    (out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned())
}

fn build_user(compiler: &Path, dir: &Path, src: &str) -> std::process::Output {
    let file = dir.join("probe.rs");
    std::fs::write(&file, src).expect("the program");
    Command::new(compiler)
        .args(["--edition=2021", "--extern"])
        .arg(format!("dep={}", dir.join("libdep.rlib").display()))
        .arg("-L")
        .arg(dir)
        .arg("-o")
        .arg(dir.join("probe"))
        .arg(&file)
        .output()
        .expect("the compiler runs")
}

/// The dependent's stdout and exit code under both compilers, which must agree.
fn agrees_with_rustc(dep: &str, user: &str, name: &str) {
    let build = |compiler: &Path, dir: &Path| {
        let (ok, stderr) = build_dep(compiler, dir, dep);
        assert!(ok, "{name}: the dependency did not build:\n{stderr}");
        let out = build_user(compiler, dir, user);
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(out.status.success(), "{name}: `{}` refused the dependent:\n{stderr}", compiler.display());
        let ran = Command::new(dir.join("probe")).output().expect("the program runs");
        (String::from_utf8_lossy(&ran.stdout).into_owned(), ran.status.code())
    };
    let theirs = build(&rustc(), &scratch(&format!("{name}-rustc")));
    let dir = scratch(name);
    let ours = build(&bustc(), &dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(ours.0, theirs.0, "{name}: this build's bytes differ from rustc's");
    assert_eq!(ours.1, theirs.1, "{name}: exit codes differ");
}

/// `Impossible<u8, u8>` is two arguments because the library declared two, and it
/// is two **bytes** because its fields are those parameters.
#[test]
fn a_foreign_structs_two_parameters_are_written() {
    agrees_with_rustc(
        DEP,
        r#"
extern crate dep;

fn probe(_p: &dep::Impossible<u8, u8>) -> u64 {
    0
}

fn main() {
    let n: usize = std::mem::size_of::<dep::Impossible<u8, u8>>();
    println!("{}", n);
}
"#,
        "both-arguments",
    );
}

/// The shape follows the arguments: one parameter position used twice is one
/// width, not the width of the parameter's own default.
#[test]
fn a_parameter_is_its_instantiation_not_its_default() {
    agrees_with_rustc(
        DEP,
        r#"
extern crate dep;

fn main() {
    println!("{}", std::mem::size_of::<dep::Impossible<u16, u16>>());
    println!("{}", std::mem::size_of::<dep::Impossible<u64, u8>>());
}
"#,
        "instantiations",
    );
}

/// The default is the argument a use that omits it gets, and writing the
/// argument overrides it.
#[test]
fn a_defaulted_parameter_may_be_left_out() {
    agrees_with_rustc(
        DEP,
        r#"
extern crate dep;

fn probe(_p: &dep::Buffer, _q: &dep::Buffer<u32>) {}

fn main() {
    println!("{} {}", std::mem::size_of::<dep::Buffer>(), std::mem::size_of::<dep::Buffer<u32>>());
}
"#,
        "default-used",
    );
}

/// One argument too few is the refusal rustc makes, with the count the
/// declaration actually declares.
#[test]
fn one_argument_too_few_is_refused() {
    let dir = scratch("too-few");
    let (ok, stderr) = build_dep(&bustc(), &dir, DEP);
    assert!(ok, "the dependency did not build:\n{stderr}");
    let out = build_user(
        &bustc(),
        &dir,
        r#"
extern crate dep;

fn probe(_p: &dep::Impossible<u8>) {}

fn main() {
    println!("{}", 1);
}
"#,
    );
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!out.status.success(), "a program rustc refuses compiled");
    assert!(
        stderr.contains("E0107") && stderr.contains("expected 2, found 1"),
        "the arity refusal is rustc's own code and this declaration's count:\n{stderr}"
    );
}

/// A type named above the declaration it names: `syn`'s `punctuated.rs` writes
/// `Pair<T, P>` in a `where` bound 450 lines above `enum Pair`, and pass 2 reads
/// the bound before the declaration's turn registers its parameter row — so the
/// type read as taking none (`expected 0, found 2`). The arity is the list the
/// declaration wrote; the row answers when it lands, and the wrong count is
/// still `E0107`.
#[test]
fn a_type_above_its_declaration_reads_the_arity_it_declared() {
    let dir = scratch("above-declaration");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
trait Feed {
    type Item;
}

fn count<I>(_it: I) -> usize
where
    I: Feed<Item = Pair<u8, u16>>,
{
    1
}

enum Pair<T, P> {
    Both(T, P),
    Neither,
}

fn main() {
    let x: Pair<u8, u16> = Pair::Both(1, 2);
    match x {
        Pair::Both(a, b) => println!("{} {}", a, b),
        Pair::Neither => {}
    }
}
"#,
    )
    .expect("the program");
    let built = Command::new(bustc())
        .args(["--edition=2021", "--crate-name", "probe", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&dir)
        .arg(&file)
        .output()
        .expect("bustc runs");
    assert!(
        built.status.success(),
        "a program rustc accepts was refused: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(dir.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "1 2\n");
    let _ = std::fs::remove_dir_all(&dir);
    let bad = scratch("above-declaration-short");
    let file = bad.join("main.rs");
    std::fs::write(
        &file,
        r#"
trait Feed {
    type Item;
}

fn count<I>(_it: I) -> usize
where
    I: Feed<Item = Pair<u8>>,
{
    1
}

enum Pair<T, P> {
    Both(T, P),
    Neither,
}

fn main() {}
"#,
    )
    .expect("the program");
    let built = Command::new(bustc())
        .args(["--edition=2021", "--crate-name", "probe", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&bad)
        .arg(&file)
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(!built.status.success(), "a program rustc refuses compiled");
    assert!(
        stderr.contains("E0107") && stderr.contains("expected 2, found 1"),
        "the arity refusal is rustc's own code and this declaration's count:\n{stderr}"
    );
    let _ = std::fs::remove_dir_all(&bad);
}
