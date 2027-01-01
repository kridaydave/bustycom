//! A generic function parameter bounded by a trait re-exported from a private
//! module (`P: Peek`) settles a projection `<P as Peek>::Token` for a function
//! item argument, and the metadata carries the trait under its public re-export
//! path so the dependent's impls and the projection are the same trait.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-private-reexport-projection-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn build_dep(compiler: &Path, dir: &Path) -> (bool, String) {
    let file = dir.join("dep.rs");
    std::fs::write(
        &file,
        r#"
mod private {
    pub struct Marker;
    pub struct Comma {
        pub spans: [u8; 1],
    }

    pub trait Token {}
    pub trait Peek {
        type Token;
    }

    impl Token for Comma {}
    impl<F, T> Peek for F
    where
        F: FnOnce(Marker) -> T,
        T: Token,
    {
        type Token = T;
    }
}

pub mod parse {
    pub use crate::private::{Comma, Marker, Peek};
}

#[allow(non_snake_case)]
pub fn Comma(_: private::Marker) -> parse::Comma {
    parse::Comma { spans: [0] }
}

pub struct List<T, P> {
    pub items: Vec<T>,
    pub mark: std::marker::PhantomData<P>,
}

impl<T, P> List<T, P> {
    pub fn new() -> Self {
        List { items: Vec::new(), mark: std::marker::PhantomData }
    }
}

pub struct Buf;

impl Buf {
    pub fn parse<T, P>(&self, parser: fn(private::Marker) -> T, separator: P) -> List<T, P::Token>
    where
        P: private::Peek,
    {
        let _ = (parser, separator);
        List::new()
    }
}
"#,
    )
    .expect("the dependency");
    let out = Command::new(compiler)
        .args(["--edition=2021", "--crate-name", "dep", "--crate-type", "lib", "--emit=metadata,link"])
        .arg("-o")
        .arg(dir.join("libdep.rlib"))
        .arg(&file)
        .output()
        .expect("the compiler runs");
    (out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn a_projection_on_a_reexported_private_trait_settles_in_a_dependent() {
    let dir = scratch();
    let (built, stderr) = build_dep(&bustc(), &dir);
    assert!(built, "the dependency did not build:\n{stderr}");
    let file = dir.join("probe.rs");
    std::fs::write(
        &file,
        r#"
fn main() {
    let buf = dep::Buf;
    let list: dep::List<dep::parse::Comma, dep::parse::Comma> = buf.parse(dep::Comma, dep::Comma);
    let _ = list;
}
"#,
    )
    .expect("the program");
    let out = Command::new(bustc())
        .args(["--edition=2021", "--emit=metadata", "--extern"])
        .arg(format!("dep={}", dir.join("libdep.rlib").display()))
        .arg("-L")
        .arg(&dir)
        .arg("-o")
        .arg(dir.join("probe.bmeta"))
        .arg(&file)
        .output()
        .expect("the compiler runs");
    assert!(
        out.status.success(),
        "the projection settles; stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
