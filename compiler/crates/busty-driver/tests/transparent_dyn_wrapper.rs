//! A `#[repr(transparent)]` newtype that implements a trait itself is still the
//! concrete type a coercion to `dyn Trait` builds its table over: peeling it to
//! the one field it wraps would build the table over a type the wrapper is not.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn a_transparent_wrapper_implements_its_own_object_table() {
    let dir = std::env::temp_dir().join(format!("bustc-transparent-dyn-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
use std::error::Error;
use std::fmt;

struct Leaf;

impl fmt::Debug for Leaf {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("leaf")
    }
}

impl fmt::Display for Leaf {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("leaf")
    }
}

impl Error for Leaf {}

#[repr(transparent)]
struct Wrapped(Box<dyn Error + Send + Sync>);

impl fmt::Debug for Wrapped {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Debug::fmt(&self.0, f)
    }
}

impl fmt::Display for Wrapped {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

impl Error for Wrapped {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        self.0.source()
    }
}

fn as_error<T: Error + Send + Sync + 'static>(value: T) -> Box<dyn Error + Send + Sync> {
    Box::new(value)
}

fn main() {
    let inner = as_error(Leaf);
    let wrapped = Wrapped(inner);
    let outer = as_error(wrapped);
    println!("{}", outer);
}
"#,
    )
    .expect("the program");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&dir)
        .arg(&file)
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(built.status.success(), "this build refused a program rustc runs:\n{stderr}");
    let ran = Command::new(dir.join("probe")).output().expect("the program runs");
    assert!(ran.status.success(), "the program exits cleanly");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "leaf\n");
    let _ = std::fs::remove_dir_all(&dir);
}
