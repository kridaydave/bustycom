//! `core::any::type_name` across a crate boundary: the type's crate, not the caller's.
//!
//! rustc names a type by the path of its *definition*, so a dependent that prints
//! `type_name::<dep::My>()` prints `dep::My` — the defining crate's name — while a
//! type the dependent declares itself keeps the dependent's own path (`probe::Local`).
//! A prefix read off the current compilation unit would print `probe::My` here, which
//! is the one failure this file exists to catch: a string that reads plausibly and is
//! not what rustc prints.
//!
//! Both crates are built with this compiler; the expected bytes are rustc 1.100.1's
//! stdout for the same two sources, row for row. The shapes are the ones a path's
//! spelling can go wrong in: a dependency's struct, module, enum and generic instance,
//! a nested generic, a reference, a slice, an array and a tuple over a dependency's
//! type, a projection onto a dependency's associated type, a primitive, and a locally
//! declared type through no alias, a local alias and a dependency alias — an alias is
//! transparent, so its own name never appears.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// A scratch directory of this test's own, emptied first.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-type-name-across-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Compile `source` into `dir` under `crate_name`, answering the compile output.
fn compile(dir: &Path, source: &str, args: &[&str], crate_name: &str) -> std::process::Output {
    let file = dir.join(format!("{crate_name}.rs"));
    std::fs::write(&file, source).expect("the source");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    Command::new(bustc())
        .args(["--crate-name", crate_name, "--edition=2024"])
        .args(args)
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs")
}

const DEP: &str = "\
pub struct My;
pub mod deep {
    pub struct Deep;
}
pub enum En {
    A,
    B(u8),
}
pub struct Wrap<T>(pub T);
pub trait Tr {
    type Out;
    fn out(&self) -> u8 {
        7
    }
}
impl Tr for My {
    type Out = My;
}
";

const APP: &str = "\
struct Local;
type AliasOfLocal = Local;
type AliasOfPrim = u8;
type AliasOfDep = dep::My;

fn tn<T>() -> &'static str {
    core::any::type_name::<T>()
}

fn main() {
    println!(\"{}\", tn::<dep::My>());
    println!(\"{}\", tn::<dep::deep::Deep>());
    println!(\"{}\", tn::<dep::En>());
    println!(\"{}\", tn::<dep::Wrap<u8>>());
    println!(\"{}\", tn::<dep::Wrap<dep::My>>());
    println!(\"{}\", tn::<Vec<dep::My>>());
    println!(\"{}\", tn::<Option<dep::Wrap<dep::My>>>());
    println!(\"{}\", tn::<&dep::My>());
    println!(\"{}\", tn::<&mut dep::Wrap<u8>>());
    println!(\"{}\", tn::<&[dep::My]>());
    println!(\"{}\", tn::<[dep::My; 3]>());
    println!(\"{}\", tn::<(dep::My, u8, ())>());
    println!(\"{}\", tn::<u8>());
    println!(\"{}\", tn::<Local>());
    println!(\"{}\", tn::<AliasOfLocal>());
    println!(\"{}\", tn::<AliasOfPrim>());
    println!(\"{}\", tn::<AliasOfDep>());
    let projection = tn::<<dep::My as dep::Tr>::Out>();
    println!(\"{}\", projection);
}
";

/// rustc 1.100.1's bytes for [`APP`] against [`DEP`], one row per call.
const EXPECTED: &str = "\
dep::My
dep::deep::Deep
dep::En
dep::Wrap<u8>
dep::Wrap<dep::My>
alloc::vec::Vec<dep::My>
core::option::Option<dep::Wrap<dep::My>>
&dep::My
&mut dep::Wrap<u8>
&[dep::My]
[dep::My; 3]
(dep::My, u8, ())
u8
probe::Local
probe::Local
u8
dep::My
dep::My
";

/// Every shape, printed once: the dependency's crate on its types, the dependent's
/// own on its own, and a primitive spelled as rustc spells it.
#[test]
fn a_dependent_prints_the_defining_crates_name() {
    let dir = scratch("shapes");
    let dep = compile(&dir, DEP, &["--crate-type", "lib", "--emit=link,metadata"], "dep");
    assert_eq!(dep.status.code(), Some(0), "the dependency compiles: {}", String::from_utf8_lossy(&dep.stderr));
    let lib = dir.join("out").join("libdep.rlib");
    assert!(lib.is_file(), "the dependency wrote an archive");
    let app = compile(&dir, APP, &["--crate-type", "bin", "--emit=link", "--extern", &format!("dep={}", lib.display())], "probe");
    assert_eq!(app.status.code(), Some(0), "the dependent compiles: {}", String::from_utf8_lossy(&app.stderr));
    let ran = Command::new(dir.join("out").join("probe")).output().expect("the program runs");
    assert_eq!(ran.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&ran.stdout), EXPECTED);
}

/// The same type through a dependency the dependent names under another name:
/// `--extern other=libdep.rlib` renames the crate in this one's scope, and rustc's
/// `type_name` writes the crate's own name and not the name it is addressed by.
#[test]
fn a_renamed_extern_still_prints_the_crates_own_name() {
    let dir = scratch("renamed");
    let dep = compile(&dir, DEP, &["--crate-type", "lib", "--emit=link,metadata"], "dep");
    assert_eq!(dep.status.code(), Some(0), "the dependency compiles: {}", String::from_utf8_lossy(&dep.stderr));
    let lib = dir.join("out").join("libdep.rlib");
    let app = "\
fn main() {
    println!(\"{}\", core::any::type_name::<other::deep::Deep>());
}
";
    let compiled = compile(&dir, app, &["--crate-type", "bin", "--emit=link", "--extern", &format!("other={}", lib.display())], "probe");
    assert_eq!(compiled.status.code(), Some(0), "the dependent compiles: {}", String::from_utf8_lossy(&compiled.stderr));
    let ran = Command::new(dir.join("out").join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "dep::deep::Deep\n");
}

/// A function the dependency declares with its own type parameters is a name this
/// image cannot carry — the `fn` record has no field for generics — so the call is
/// refused **by name**. It used to be published as a function of no type parameters,
/// which refused this spelling `E0107` and accepted a bare `name_of()` into a link
/// error against a template symbol no object holds.
#[test]
fn a_dependencys_generic_function_is_withheld_by_name() {
    let dir = scratch("generic");
    let dep = "\
pub struct My;
pub fn name_of<T>() -> &'static str {
    core::any::type_name::<T>()
}
";
    let built = compile(&dir, dep, &["--crate-type", "lib", "--emit=link,metadata"], "helper");
    assert_eq!(built.status.code(), Some(0), "the dependency compiles: {}", String::from_utf8_lossy(&built.stderr));
    let lib = dir.join("out").join("libhelper.rlib");
    let app = "\
fn main() {
    println!(\"{}\", helper::name_of::<helper::My>());
}
";
    let refused = compile(&dir, app, &["--crate-type", "bin", "--emit=link", "--extern", &format!("helper={}", lib.display())], "probe");
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert_ne!(refused.status.code(), Some(0), "the call is refused");
    assert!(
        stderr.contains("`helper::name_of` is a generic function `helper` declares")
            && stderr.contains("carries no body for a dependency's generic item"),
        "the refusal names the shape that withheld it, not an arity the function does not have: {stderr}"
    );
}
