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
