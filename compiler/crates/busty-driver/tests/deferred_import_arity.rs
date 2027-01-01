//! A dependent may name a generic struct whose fields wait for the prelude's
//! generic applications.
//!
//! `dep`'s `Impossible<Ok, Error>` and `Seq<I, E>` hold private `PhantomData`
//! fields, so their imported records are deferred until the prelude is
//! classified. A record that deferred also deferred its parameter row, and a
//! dependent writing `Impossible<(), u32>` was told the type expects zero type
//! arguments while `impl Deserializer for Seq<I, E>` was refused as not
//! satisfying its own bound.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-deferred-import-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

const DEP: &str = r#"
#![allow(dead_code)]
use core::marker::PhantomData;

pub struct Impossible<Ok, Error> {
    ok: PhantomData<Ok>,
    error: PhantomData<Error>,
}

pub struct Seq<I, E> {
    done: bool,
    marker: PhantomData<(I, E)>,
}

pub trait Deserializer {
    fn finish(&self) -> bool;
}

impl<I, E> Deserializer for Seq<I, E> {
    fn finish(&self) -> bool {
        self.done
    }
}

pub trait IntoDeserializer {
    type Deserializer: Deserializer;
}

impl<I, E> IntoDeserializer for Seq<I, E> {
    type Deserializer = Seq<I, E>;
}

pub fn make() -> Seq<u8, u8> {
    Seq { done: true, marker: PhantomData }
}
"#;

fn build_dep(compiler: &Path, dir: &Path) -> (bool, String) {
    let file = dir.join("dep.rs");
    std::fs::write(&file, DEP).expect("the dependency");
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

#[test]
fn a_generic_struct_with_phantom_fields_keeps_its_arity() {
    let dir = scratch("arity");
    let (ok, stderr) = build_dep(&bustc(), &dir);
    assert!(ok, "the dependency did not build:\n{stderr}");
    let out = build_user(
        &bustc(),
        &dir,
        r#"
use dep::{Deserializer, Impossible, IntoDeserializer, Seq};

type Never = Impossible<(), u32>;

fn main() {
    let seq: Seq<u8, u8> = dep::make();
    let via: <Seq<u8, u8> as IntoDeserializer>::Deserializer = seq;
    let never: Option<Never> = None;
    if never.is_none() && via.finish() {
        println!("ok");
    }
}
"#,
    );
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(out.status.success(), "a dependent of a deferred generic struct was refused:\n{stderr}");
}
