//! An `impl` a body declared is expanded even when a macro wrote the body.
//!
//! `serde` 1.0.230 writes `mod private` through its `crate_root!()` macro, and
//! `private/de.rs` has a function whose body declares an `impl` that invokes a
//! macro at item position (`forward_to_deserialize_any!`). Items a body declares
//! are hoisted to the enclosing module: the pass that runs before macro expansion
//! expands the block's invocations in the item walk, but an `impl` hoisted out of a
//! body an expansion wrote arrives *after* that walk, and reached resolution with
//! its invocation still there — "a macro item inside an `impl` block this build did
//! not expand".
//!
//! The whole shape is here: a `#[macro_use]` module holding `crate_root!`, the
//! macro emitting a module whose function body declares an `impl` invoking another
//! macro at item position, and a `main` that calls the method the invocation wrote.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

const SOURCE: &str = r#"
macro_rules! methods {
    ($($f:ident ($($arg:ty),*))*) => {
        $(
            fn $f<V>(self, $(_: $arg,)* _v: V) -> i64 {
                self.0
            }
        )*
    };
}

#[macro_use]
mod crate_root {
    macro_rules! crate_root {
        () => {
            mod private {
                pub fn make() -> i64 {
                    struct W(i64);
                    impl W {
                        methods! {
                            a()
                            b(u8)
                        }
                    }
                    W(7).a(())
                }
            }
        };
    }
}

crate_root!();

fn main() {
    println!("{}", private::make());
}
"#;

#[test]
fn an_impl_a_macro_written_body_declares_still_expands_its_invocation() {
    let dir = std::env::temp_dir().join(format!("bustc-impl-macro-hoisted-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(&file, SOURCE).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(built.status.success(), "bustc refused the program:\n{stderr}");
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "7\n");
}
