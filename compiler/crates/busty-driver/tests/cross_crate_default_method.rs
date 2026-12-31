//! A trait's provided method body crosses the crate boundary so a local impl
//! that leaves the method out still runs it.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn a_local_impl_runs_the_dependencys_default_method_body() {
    let dir = std::env::temp_dir().join(format!("bustc-default-method-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (at, body) in [
        ("Cargo.toml", "[workspace]\nmembers = [\"dep\", \"app\"]\nresolver = \"2\"\n"),
        ("dep/Cargo.toml", "[package]\nname = \"dep\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"),
        (
            "dep/src/lib.rs",
            "pub trait Maps {\n    fn key(&self) -> i32;\n    fn value(&self) -> i32;\n    fn entry(&mut self) -> i32 { self.key() + self.value() }\n}\n",
        ),
        (
            "app/Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\ndep = { path = \"../dep\" }\n",
        ),
        (
            "app/src/main.rs",
            "use dep::Maps;\nstruct D;\nimpl Maps for D {\n    fn key(&self) -> i32 { 2 }\n    fn value(&self) -> i32 { 3 }\n}\nfn main() { let mut d = D; println!(\"{}\", d.entry()); }\n",
        ),
    ] {
        let target = dir.join(at);
        std::fs::create_dir_all(target.parent().expect("a parent")).expect("a directory");
        std::fs::write(&target, body).expect("a source file");
    }
    std::fs::create_dir_all(dir.join("tmp")).expect("a temporary directory");
    let run = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()))
        .args(["run", "--quiet"])
        .current_dir(&dir)
        .env("RUSTC", bustc())
        .env("TMPDIR", dir.join("tmp"))
        .env("CARGO_TARGET_DIR", dir.join("target"))
        .env_remove("RUSTC_WRAPPER")
        .env_remove("RUSTC_WORKSPACE_WRAPPER")
        .env_remove("RUSTC_BOOTSTRAP")
        .output()
        .expect("cargo runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(run.status.success(), "the dependent compiles and runs:\n{}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8_lossy(&run.stdout), "5\n");
}


#[test]
fn a_generic_bound_method_instantiates_from_the_carried_argument_type() {
    let dir = std::env::temp_dir().join(format!("bustc-bound-generic-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (at, body) in [
        ("Cargo.toml", "[workspace]\nmembers = [\"dep\", \"app\"]\nresolver = \"2\"\n"),
        ("dep/Cargo.toml", "[package]\nname = \"dep\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"),
        (
            "dep/src/lib.rs",
            "pub trait Map {\n    fn collect<T>(&mut self, v: T);\n    fn entry<T>(&mut self, v: T) { self.collect(v); }\n}\n",
        ),
        (
            "app/Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\ndep = { path = \"../dep\" }\n",
        ),
        (
            "app/src/main.rs",
            "use dep::Map;\nstruct S;\nimpl Map for S { fn collect<T>(&mut self, _v: T) {} }\nfn main() { let mut s = S; s.entry(3u8); println!(\"ok\"); }\n",
        ),
    ] {
        let target = dir.join(at);
        std::fs::create_dir_all(target.parent().expect("a parent")).expect("a directory");
        std::fs::write(&target, body).expect("a source file");
    }
    std::fs::create_dir_all(dir.join("tmp")).expect("a temporary directory");
    let run = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()))
        .args(["run", "--quiet"])
        .current_dir(&dir)
        .env("RUSTC", bustc())
        .env("TMPDIR", dir.join("tmp"))
        .env("CARGO_TARGET_DIR", dir.join("target"))
        .env_remove("RUSTC_WRAPPER")
        .env_remove("RUSTC_WORKSPACE_WRAPPER")
        .env_remove("RUSTC_BOOTSTRAP")
        .output()
        .expect("cargo runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(run.status.success(), "the generic bound call instantiates:\n{}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8_lossy(&run.stdout), "ok\n");
}


#[test]
fn a_blanket_impl_in_a_dependency_builds_a_vtable_in_the_dependent() {
    let dir = std::env::temp_dir().join(format!("bustc-blanket-vtable-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (at, body) in [
        ("Cargo.toml", "[workspace]\nmembers = [\"dep\", \"app\"]\nresolver = \"2\"\n"),
        ("dep/Cargo.toml", "[package]\nname = \"dep\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"),
        (
            "dep/src/lib.rs",
            "pub trait Visitor<'de> { type Value; }\npub trait Expected { fn fmt(&self) -> i32; }\nimpl<'de, T: Visitor<'de>> Expected for T { fn fmt(&self) -> i32 { 1 } }\n",
        ),
        (
            "app/Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\ndep = { path = \"../dep\" }\n",
        ),
        (
            "app/src/main.rs",
            "use dep::{Visitor, Expected};\nstruct V;\nimpl<'de> Visitor<'de> for V { type Value = (); }\nfn coerce<'de, T: Visitor<'de>>(v: &T) -> &dyn Expected { v }\nfn main() { let v = V; println!(\"{}\", coerce(&v).fmt()); }\n",
        ),
    ] {
        let target = dir.join(at);
        std::fs::create_dir_all(target.parent().expect("a parent")).expect("a directory");
        std::fs::write(&target, body).expect("a source file");
    }
    std::fs::create_dir_all(dir.join("tmp")).expect("a temporary directory");
    let run = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()))
        .args(["run", "--quiet"])
        .current_dir(&dir)
        .env("RUSTC", bustc())
        .env("TMPDIR", dir.join("tmp"))
        .env("CARGO_TARGET_DIR", dir.join("target"))
        .env_remove("RUSTC_WRAPPER")
        .env_remove("RUSTC_WORKSPACE_WRAPPER")
        .env_remove("RUSTC_BOOTSTRAP")
        .output()
        .expect("cargo runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(run.status.success(), "the blanket impl builds the vtable:\n{}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8_lossy(&run.stdout), "1\n");
}


#[test]
fn a_reexported_trait_provided_method_runs_on_a_local_impl() {
    let dir = std::env::temp_dir().join(format!("bustc-default-method-reexport-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (at, body) in [
        ("Cargo.toml", "[workspace]\nmembers = [\"dep\", \"app\"]\nresolver = \"2\"\n"),
        ("dep/Cargo.toml", "[package]\nname = \"dep\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"),
        ("dep/src/lib.rs", "mod to_tokens;\npub use crate::to_tokens::{TokenStream, ToTokens};\n"),
        (
            "dep/src/to_tokens.rs",
            "#[derive(Clone)]\npub struct TokenStream(pub Vec<i32>);\nimpl TokenStream { pub fn new() -> TokenStream { TokenStream(Vec::new()) } }\npub trait ToTokens {\n    fn to_tokens(&self, out: &mut TokenStream);\n    fn to_token_stream(&self) -> TokenStream {\n        let mut tokens = TokenStream::new();\n        self.to_tokens(&mut tokens);\n        tokens\n    }\n    fn into_token_stream(self) -> TokenStream where Self: Sized { self.to_token_stream() }\n}\n",
        ),
        (
            "app/Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\ndep = { path = \"../dep\" }\n",
        ),
        (
            "app/src/main.rs",
            "use dep::{TokenStream, ToTokens};\nstruct S;\nimpl ToTokens for S { fn to_tokens(&self, out: &mut TokenStream) { out.0.push(3); out.0.push(4); } }\nfn new_spanned<T: ToTokens>(tokens: T) -> TokenStream { tokens.into_token_stream() }\nfn main() { let out = new_spanned(S); println!(\"{} {}\", out.0[0], out.0[1]); }\n",
        ),
    ] {
        let target = dir.join(at);
        std::fs::create_dir_all(target.parent().expect("a parent")).expect("a directory");
        std::fs::write(&target, body).expect("a source file");
    }
    std::fs::create_dir_all(dir.join("tmp")).expect("a temporary directory");
    let run = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()))
        .args(["run", "--quiet"])
        .current_dir(&dir)
        .env("RUSTC", bustc())
        .env("TMPDIR", dir.join("tmp"))
        .env("CARGO_TARGET_DIR", dir.join("target"))
        .env_remove("RUSTC_WRAPPER")
        .env_remove("RUSTC_WORKSPACE_WRAPPER")
        .env_remove("RUSTC_BOOTSTRAP")
        .output()
        .expect("cargo runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        run.status.success(),
        "the re-exported provided method runs:\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run.stdout), "3 4\n");
}

/// Build and run a two-crate workspace whose `dep` library and `app` binary are
/// the two sources given, returning the program's standard output.
fn run_two_crate_workspace(tag: &str, dep_src: &str, app_src: &str) -> std::process::Output {
    let dir = std::env::temp_dir().join(format!("bustc-cross-default-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (at, body) in [
        ("Cargo.toml", "[workspace]\nmembers = [\"dep\", \"app\"]\nresolver = \"2\"\n"),
        ("dep/Cargo.toml", "[package]\nname = \"dep\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"),
        ("dep/src/lib.rs", dep_src),
        (
            "app/Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\ndep = { path = \"../dep\" }\n",
        ),
        ("app/src/main.rs", app_src),
    ] {
        let target = dir.join(at);
        std::fs::create_dir_all(target.parent().expect("a parent")).expect("a directory");
        std::fs::write(&target, body).expect("a source file");
    }
    std::fs::create_dir_all(dir.join("tmp")).expect("a temporary directory");
    let run = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()))
        .args(["run", "--quiet"])
        .current_dir(&dir)
        .env("RUSTC", bustc())
        .env("TMPDIR", dir.join("tmp"))
        .env("CARGO_TARGET_DIR", dir.join("target"))
        .env_remove("RUSTC_WRAPPER")
        .env_remove("RUSTC_WORKSPACE_WRAPPER")
        .env_remove("RUSTC_BOOTSTRAP")
        .output()
        .expect("cargo runs");
    let _ = std::fs::remove_dir_all(&dir);
    run
}

/// A trait's associated-type bound and its bindings cross the crate boundary:
/// `type Seq: Seq<Ok = Self::Ok, Error = Self::Error>` is what lets a dependent
/// calling `seq.finish()` on the projection resolve it against `Seq`'s methods
/// and match its error type against the bound declaration's projection.
#[test]
fn an_associated_type_bound_crosses_the_crate_boundary() {
    let run = run_two_crate_workspace(
        "assoc-bound",
        "pub trait Seq { fn finish(self) -> i32; }\npub trait Map {\n    type Seq: Seq;\n    fn seq(&self) -> Self::Seq;\n}\npub fn run<M: Map>(m: M) -> i32 { m.seq().finish() }\n",
        "use dep::{Map, Seq};\nstruct S;\nstruct M;\nimpl Seq for S { fn finish(self) -> i32 { 7 } }\nimpl Map for M {\n    type Seq = S;\n    fn seq(&self) -> S { S }\n}\nfn main() { println!(\"{}\", dep::run(M)); }\n",
    );
    assert!(
        run.status.success(),
        "the associated type bound crosses:\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run.stdout), "7\n");
}

/// A provided method's row is chosen by the implementing type even when that type
/// is an instantiation of a generic template behind a reference: the row filed
/// under `&mut A<param:0>` answers `&mut A<u8>`, not whichever impl was declared
/// first.
#[test]
fn a_provided_method_row_matches_an_instantiated_reference_receiver() {
    let run = run_two_crate_workspace(
        "provided-ref-row",
        "pub struct A<T>(pub T);\npub struct Z;\npub trait Tr {\n    fn tag(&self) -> i32;\n    fn m(&self) -> i32 { self.tag() }\n}\nimpl Tr for Z {\n    fn tag(&self) -> i32 { 9 }\n}\nimpl<T> Tr for &mut A<T> {\n    fn tag(&self) -> i32 { 7 }\n}\npub fn call<T: Tr>(t: T) -> i32 { t.m() }\n",
        "fn main() {\n    let mut a = dep::A(1u8);\n    println!(\"{}\", dep::call(&mut a));\n}\n",
    );
    assert!(
        run.status.success(),
        "the provided row matches the instantiated receiver:\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run.stdout), "7\n");
}

/// A carried generic body that walks an `IntoIterator` parameter reaches the
/// borrowed `BTreeMap` walk: the dependent's `&BTreeMap<K, V>` is projected to
/// `btree_map::Iter<K, V>`, the walk is built from the table place, and
/// `Iterator::next` steps it.
#[test]
fn a_carried_body_iterates_a_borrowed_btree_map() {
    let run = run_two_crate_workspace(
        "btree-into-iter",
        "pub fn count<'a, I: IntoIterator<Item = (&'a i32, &'a i32)>>(iter: I) -> usize {\n    let mut n = 0usize;\n    for _x in iter {\n        n += 1;\n    }\n    n\n}\n",
        "use std::collections::BTreeMap;\nfn main() {\n    let mut m: BTreeMap<i32, i32> = BTreeMap::new();\n    m.insert(1, 1);\n    m.insert(2, 2);\n    println!(\"{}\", dep::count(&m));\n}\n",
    );
    assert!(
        run.status.success(),
        "the carried body walks the borrowed map:\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run.stdout), "2\n");
}
