//! A concrete trait impl and a blanket parametrised impl share a method name;
//! the expected type picks the blanket one instead of preferring concreteness.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn a_blanket_impl_with_other_trait_args_still_wins_by_expected_type() {
    let dir = std::env::temp_dir().join(format!("bustc-blanket-trait-args-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
#[derive(Debug)]
enum Resettable<T> {
    Value(T),
    Reset,
}
impl<T> Resettable<T> {
    fn into_option(self) -> Option<T> {
        match self {
            Self::Value(v) => Some(v),
            Self::Reset => None,
        }
    }
}
trait IntoResettable<T> {
    fn into_resettable(self) -> Resettable<T>;
}
impl IntoResettable<usize> for usize {
    fn into_resettable(self) -> Resettable<usize> {
        Resettable::Value(self)
    }
}
#[derive(Debug)]
struct ValueRange(usize);
impl From<usize> for ValueRange {
    fn from(n: usize) -> Self {
        ValueRange(n)
    }
}
impl<I: Into<ValueRange>> IntoResettable<ValueRange> for I {
    fn into_resettable(self) -> Resettable<ValueRange> {
        Resettable::Value(self.into())
    }
}
struct Arg {
    num_vals: Option<ValueRange>,
}
impl Arg {
    fn num_args(mut self, qty: impl IntoResettable<ValueRange>) -> Self {
        self.num_vals = qty.into_resettable().into_option();
        self
    }
    fn number_of_values(self, qty: usize) -> Self {
        self.num_args(qty)
    }
}
fn main() {
    let a = Arg { num_vals: None }.number_of_values(3);
    match a.num_vals {
        Some(ValueRange(n)) => println!("{}", n),
        None => println!("none"),
    }
}
"#,
    )
    .expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let compiled = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&compiled.stderr).into_owned();
    let ran = compiled.status.success().then(|| Command::new(out.join("probe")).output().expect("the program runs"));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(compiled.status.success(), "the program compiles; stderr: {stderr}");
    let ran = ran.expect("the program was built");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "3\n");
}
