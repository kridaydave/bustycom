//! A trait default method instantiated at a function item reaches its own trait
//! method through a blanket impl bounded by `FnOnce`, and its `Self::Output`
//! projection is the concrete impl's binding rather than `()`.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn a_default_method_on_a_fn_item_binds_its_output_from_the_call_bound() {
    let dir = std::env::temp_dir().join(format!("bustc-default-call-bound-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
trait Parser: Sized {
    type Output;
    fn parse2(self, tokens: u16) -> Result<Self::Output, ()>;
    fn parse_str(self, s: &str) -> Result<Self::Output, ()> {
        self.parse2(1)
    }
}
impl<F, T> Parser for F
where
    F: FnOnce(u16) -> Result<T, ()>,
{
    type Output = T;
    fn parse2(self, tokens: u16) -> Result<T, ()> {
        self(tokens)
    }
}
trait Parse: Sized {
    fn parse(x: u16) -> Result<Self, ()>;
}
struct E;
impl Parse for E {
    fn parse(x: u16) -> Result<E, ()> {
        if x == 1 { Ok(E) } else { Err(()) }
    }
}
fn main() {
    match Parser::parse_str(E::parse, "x") {
        Ok(_) => println!("ok"),
        Err(_) => println!("err"),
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
    assert!(compiled.status.success(), "the default method compiles; stderr: {stderr}");
    let ran = ran.expect("the program was built");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "ok\n");
}
