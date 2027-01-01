//! A method's open serializer parameter is settled by the argument, not by a
//! concrete impl whose associated type happens to match the expected result.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn a_projection_does_not_bind_an_open_parameter_from_a_lone_impl() {
    let dir = std::env::temp_dir().join(format!("bustc-trait-projection-inference-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
trait Serializer {
    type Ok;
    type Error;
    fn serialize_bool(self, v: bool) -> Result<Self::Ok, Self::Error>;
}
trait Serialize {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error>;
}
#[derive(Clone, Copy)]
struct Ser;
impl Serializer for Ser {
    type Ok = ();
    type Error = ();
    fn serialize_bool(self, v: bool) -> Result<(), ()> { Ok(()) }
}
impl<T: Serializer + Copy> Serializer for &mut T {
    type Ok = T::Ok;
    type Error = T::Error;
    fn serialize_bool(self, v: bool) -> Result<Self::Ok, Self::Error> { (*self).serialize_bool(v) }
}
struct V;
impl Serialize for V {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> { serializer.serialize_bool(true) }
}
fn to_writer<T: Serialize + ?Sized>(value: &T) -> Result<(), ()> {
    let mut ser = Ser;
    value.serialize(&mut ser)
}
fn main() {
    let v = V;
    let _ = to_writer(&v);
    println!("ok");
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
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "ok\n");
}
