//! `Trait::method(&opt)` resolves a generic `impl<T> Trait for Option<T>` when the
//! subject is `Option<&T>`, which this build represents as the niche'd `OptRef`.
//! Without the match the qualified call reports the bound unsatisfied even though
//! the method spelling `opt.method()` finds it.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-option-impl-{name}-{}", std::process::id()));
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

const DEP: &str = r#"
pub trait ToTokens {
    fn to_tokens(&self);
}

impl<T: ?Sized + ToTokens> ToTokens for &T {
    fn to_tokens(&self) {
        (**self).to_tokens();
    }
}

impl<T: ToTokens> ToTokens for Option<T> {
    fn to_tokens(&self) {
        if let Some(t) = self {
            t.to_tokens();
        }
    }
}
"#;

#[test]
fn qualified_trait_call_reaches_option_generic_impl_for_a_reference_payload() {
    let dir = scratch("optref");
    let (built, stderr) = build_dep(&bustc(), &dir, DEP);
    assert!(built, "the dependency did not build:\n{stderr}");
    let file = dir.join("probe.rs");
    std::fs::write(
        &file,
        r#"
struct Marker;

impl dep::ToTokens for Marker {
    fn to_tokens(&self) {}
}

fn call(w: Option<&Marker>) {
    dep::ToTokens::to_tokens(&w);
}

fn main() {
    let marker = Marker;
    call(Some(&marker));
    println!("ok");
}
"#,
    )
    .expect("the program");
    let out = Command::new(bustc())
        .args(["--edition=2021", "--extern"])
        .arg(format!("dep={}", dir.join("libdep.rlib").display()))
        .arg("-L")
        .arg(&dir)
        .arg("-o")
        .arg(dir.join("probe"))
        .arg(&file)
        .output()
        .expect("the compiler runs");
    assert!(
        out.status.success(),
        "the qualified trait call does not resolve the Option<&T> impl; stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let ran = Command::new(dir.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "ok\n");
}
