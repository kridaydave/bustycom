//! A dependency's trait impl for a **reference** self type.
//!
//! `serde_derive` writes `for field in &mut data.fields` over syn's `Fields`.
//! syn implements `IntoIterator for &Fields` and `for &mut Fields`, and the
//! image dropped both: the writer had no token for a reference self type, and
//! the reader's `extern_self_ty` answered only bare type names. The loop then
//! fell back to the enum's own iterator, binding `field` by value and refusing
//! `&mut field.ty` with E0596.
//!
//! Each test builds the dependency and the dependent with the same compiler and
//! compares the two compilers' programs byte for byte.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn rustc() -> PathBuf {
    std::env::var_os("RUSTC_REAL").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("rustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-ref-self-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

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

const DEP: &str = r#"
pub struct Field {
    pub ty: u32,
}

pub enum Fields {
    Named(Vec<Field>),
}

impl<'a> IntoIterator for &'a Fields {
    type Item = &'a Field;
    type IntoIter = core::slice::Iter<'a, Field>;

    fn into_iter(self) -> Self::IntoIter {
        match self {
            Fields::Named(fields) => fields.iter(),
        }
    }
}

impl<'a> IntoIterator for &'a mut Fields {
    type Item = &'a mut Field;
    type IntoIter = core::slice::IterMut<'a, Field>;

    fn into_iter(self) -> Self::IntoIter {
        match self {
            Fields::Named(fields) => fields.iter_mut(),
        }
    }
}
"#;

const USER: &str = r#"
use dep::{Field, Fields};

struct Data {
    fields: Fields,
}

fn main() {
    let mut data = Data { fields: Fields::Named(vec![Field { ty: 7 }, Field { ty: 8 }]) };
    for field in &mut data.fields {
        field.ty += 1;
    }
    for field in &data.fields {
        println!("{}", field.ty);
    }
}
"#;

/// The image carries both reference impl rows and both method rows.
#[test]
fn a_reference_self_type_impl_reaches_the_image() {
    let dir = scratch("image");
    let (built, stderr) = build_dep(&bustc(), &dir, DEP);
    assert!(built, "the dependency did not build:\n{stderr}");
    let image = std::fs::read_to_string(dir.join("libdep.rmeta")).expect("the image beside the rlib");
    for row in [
        "trait-impl\tcore::iter::IntoIterator\t&Fields",
        "trait-impl\tcore::iter::IntoIterator\t&mut Fields",
        "trait-method\t0\tcore::iter::IntoIterator\t&Fields\tinto_iter",
        "trait-method\t1\tcore::iter::IntoIterator\t&mut Fields\tinto_iter",
    ] {
        assert!(image.contains(row), "the image does not carry `{row}`:\n{image}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `for field in &mut data.fields` binds `&mut Field`, so `field.ty += 1`
/// writes through it instead of failing E0596 on an owned copy.
#[test]
fn a_for_loop_over_a_mutably_borrowed_fields_binds_a_mutable_field() {
    let build = |compiler: &Path, dir: &Path| {
        let (built, stderr) = build_dep(compiler, dir, DEP);
        assert!(built, "the dependency did not build:\n{stderr}");
        let out = build_user(compiler, dir, USER);
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(out.status.success(), "`{}` refused the dependent:\n{stderr}", compiler.display());
        assert!(
            !stderr.contains("a type this build cannot spell here"),
            "the reference self type is still withheld:\n{stderr}"
        );
        let ran = Command::new(dir.join("probe")).output().expect("the program runs");
        (String::from_utf8_lossy(&ran.stdout).into_owned(), ran.status.code())
    };
    let dir = scratch("binds-rustc");
    let theirs = build(&rustc(), &dir);
    let _ = std::fs::remove_dir_all(&dir);
    let dir = scratch("binds");
    let ours = build(&bustc(), &dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(ours.0, theirs.0, "this build's bytes differ from rustc's");
    assert_eq!(ours.1, theirs.1, "exit codes differ");
    assert_eq!(ours.0, "8\n9\n");
}

/// The generic container form: `impl<T> IntoIterator for &mut Bag<T>` must
/// resolve its reference self type against the `Bag` record in the same image,
/// since the self type is stored as `&mut Bag<param:0>` rather than the
/// non-generic spelling.
const DEP_GENERIC: &str = r#"
pub struct Item {
    pub ty: u32,
}

pub struct Bag<T> {
    pub inner: Vec<T>,
}

impl<'a, T> IntoIterator for &'a Bag<T> {
    type Item = &'a T;
    type IntoIter = core::slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner.iter()
    }
}

impl<'a, T> IntoIterator for &'a mut Bag<T> {
    type Item = &'a mut T;
    type IntoIter = core::slice::IterMut<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner.iter_mut()
    }
}
"#;

const USER_GENERIC: &str = r#"
use dep::{Bag, Item};

fn main() {
    let mut bag = Bag { inner: vec![Item { ty: 3 }, Item { ty: 4 }] };
    for item in &mut bag {
        item.ty += 1;
    }
    for item in &bag {
        println!("{}", item.ty);
    }
}
"#;

#[test]
fn a_generic_container_reference_impl_reaches_a_dependent() {
    let build = |compiler: &Path, dir: &Path| {
        let (built, stderr) = build_dep(compiler, dir, DEP_GENERIC);
        assert!(built, "the dependency did not build:\n{stderr}");
        let out = build_user(compiler, dir, USER_GENERIC);
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(out.status.success(), "`{}` refused the dependent:\n{stderr}", compiler.display());
        let ran = Command::new(dir.join("probe")).output().expect("the program runs");
        (String::from_utf8_lossy(&ran.stdout).into_owned(), ran.status.code())
    };
    let dir = scratch("generic-rustc");
    let theirs = build(&rustc(), &dir);
    let _ = std::fs::remove_dir_all(&dir);
    let dir = scratch("generic");
    let image = {
        let (built, stderr) = build_dep(&bustc(), &dir, DEP_GENERIC);
        assert!(built, "the dependency did not build:\n{stderr}");
        std::fs::read_to_string(dir.join("libdep.rmeta")).expect("the image beside the rlib")
    };
    assert!(
        image.contains("generic-impl\tcore::iter::IntoIterator\t&mut Bag<param:0>"),
        "the image does not carry the generic `&mut Bag` impl row:\n{image}"
    );
    assert!(
        image.contains("generic-trait-method\t") && image.contains("\t&mut Bag<param:0>\tinto_iter\t"),
        "the image does not carry the generic `&mut Bag` method row:\n{image}"
    );
    let ours = build(&bustc(), &dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(ours.0, theirs.0, "this build's bytes differ from rustc's");
    assert_eq!(ours.1, theirs.1, "exit codes differ");
    assert_eq!(ours.0, "4\n5\n");
}
