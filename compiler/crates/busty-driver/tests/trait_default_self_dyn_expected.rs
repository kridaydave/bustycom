//! A trait default method coerces its own generic parameter to a trait object
//! backed by a blanket impl, and the dependent builds the table for its type.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn a_generic_trait_default_coerces_self_to_a_trait_object_in_a_dependent() {
    let dir = std::env::temp_dir().join(format!("bustc-self-dyn-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (at, body) in [
        ("Cargo.toml", "[workspace]\nmembers = [\"dep\", \"app\"]\nresolver = \"2\"\n"),
        ("dep/Cargo.toml", "[package]\nname = \"dep\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"),
        (
            "dep/src/lib.rs",
            "pub trait Expected { fn show(&self) -> u8; }\n\
             pub trait Error: Sized { fn invalid(v: &str, exp: &dyn Expected) -> Self; }\n\
             pub trait Visitor: Sized {\n\
                 fn expecting(&self) -> u8;\n\
                 fn visit_str<E: Error>(self, v: &str) -> Result<u8, E> { Err(Error::invalid(v, &self)) }\n\
             }\n\
             impl<T: Visitor> Expected for T { fn show(&self) -> u8 { self.expecting() } }\n",
        ),
        (
            "app/Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\ndep = { path = \"../dep\" }\n",
        ),
        (
            "app/src/main.rs",
            "use dep::{Error, Expected, Visitor};\n\
             struct V;\n\
             impl Visitor for V { fn expecting(&self) -> u8 { 9 } }\n\
             struct Bad;\n\
             impl Error for Bad {\n\
                 fn invalid(_v: &str, exp: &dyn Expected) -> Self { println!(\"{}\", exp.show()); Bad }\n\
             }\n\
             fn main() { let _: Result<u8, Bad> = V.visit_str(\"x\"); }\n",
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
    assert_eq!(String::from_utf8_lossy(&run.stdout), "9\n");
}
