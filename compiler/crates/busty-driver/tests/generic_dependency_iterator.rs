//! A braced generic struct literal in a dependent settles its arguments, so a
//! generic `Iterator` impl from the dependency answers `.map`.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn a_generic_dependency_iterator_answers_map_from_a_struct_literal() {
    let dir = std::env::temp_dir().join(format!("bustc-generic-dep-iter-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let out = dir.join("g");
    std::fs::create_dir_all(&out).expect("a scratch directory");
    let dep = dir.join("dep.rs");
    std::fs::write(
        &dep,
        r#"
pub struct Countdown<T> { pub cur: T, pub left: u32 }
impl<T: Copy> Iterator for Countdown<T> {
    type Item = T;
    fn next(&mut self) -> Option<T> {
        if self.left == 0 { None } else { self.left -= 1; Some(self.cur) }
    }
}
"#,
    )
    .expect("the dependency");
    let app = dir.join("app.rs");
    std::fs::write(
        &app,
        r#"
fn main() {
    let c = dep::Countdown { cur: 5u32, left: 3 };
    let v: Vec<u32> = c.map(|x| x + 1).collect();
    println!("{:?}", v);
}
"#,
    )
    .expect("the program");
    let built_dep = Command::new(bustc())
        .args(["--crate-name", "dep", "--edition", "2024", "--crate-type", "lib", "--emit=metadata,link", "--out-dir"])
        .arg(&out)
        .arg(&dep)
        .output()
        .expect("bustc runs");
    assert!(
        built_dep.status.success(),
        "the dependency builds:\n{}",
        String::from_utf8_lossy(&built_dep.stderr)
    );
    let built_app = Command::new(bustc())
        .args(["--edition", "2024", "--extern"])
        .arg(format!("dep={}", out.join("libdep.rlib").display()))
        .arg("-L")
        .arg(format!("dependency={}", out.display()))
        .arg(&app)
        .arg("-o")
        .arg(dir.join("app"))
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built_app.stderr).into_owned();
    let ran = built_app.status.success().then(|| Command::new(dir.join("app")).output().expect("the program runs"));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(built_app.status.success(), "the dependent builds:\n{stderr}");
    let ran = ran.expect("the program was built");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "[6, 6, 6]\n");
}
