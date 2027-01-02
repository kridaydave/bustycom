//! A `Box<str>` moved out of an `Option` payload leaves its source empty, so the
//! option's drop frees nothing after the binding's own drop.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-box-str-move-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

#[test]
fn a_boxed_str_moved_out_of_an_option_payload_is_not_freed_twice() {
    let dir = scratch("bustc");
    let src = dir.join("probe.rs");
    std::fs::write(
        &src,
        r#"
fn mk(s: &str) -> Box<str> {
    s.to_owned().into_boxed_str()
}
fn pair(s: &str) -> (Box<str>, u32) {
    (mk(s), 7)
}
fn main() {
    let y: Option<(Box<str>, u32)> = Some(pair("z"));
    if let Some((a, b)) = y {
        println!("{} {}", a, b);
    }
    let parsed: Option<(Box<str>, Box<str>)> = Some((mk("hi"), mk("")));
    if let Some((a, b)) = parsed {
        println!("{} {}", a, b);
    }
}
"#,
    )
    .expect("the program");
    let out = Command::new(bustc())
        .args(["--edition=2021", "-o"])
        .arg(dir.join("probe"))
        .arg(&src)
        .output()
        .expect("the compiler runs");
    assert!(
        out.status.success(),
        "`{}` refused the program:\n{}",
        bustc().display(),
        String::from_utf8_lossy(&out.stderr)
    );
    let ran = Command::new(dir.join("probe")).output().expect("the program runs");
    assert!(ran.status.success(), "the program aborted:\n{}", String::from_utf8_lossy(&ran.stderr));
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "z 7\nhi \n");
    let _ = std::fs::remove_dir_all(&dir);
}
