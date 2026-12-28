//! A derived `PartialEq` on a generic struct whose field is a `Vec<T>` must
//! borrow the element instead of reading it out of the index by value. clap's
//! `FlatMap<K, V>` is `{ keys: Vec<K>, values: Vec<V> }` with a non-`Copy` `K`
//! (`Id`), and reading `self.keys[i] != other.keys[i]` by value is `E0507`.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-generic-eq-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn build(source: &str, name: &str) -> (Option<i32>, String, String) {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let compiled = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .args(["--error-format=json", "--out-dir"])
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    if compiled.status.code() != Some(0) {
        return (compiled.status.code(), String::new(), String::from_utf8_lossy(&compiled.stderr).into_owned());
    }
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    (
        ran.status.code(),
        String::from_utf8_lossy(&ran.stdout).into_owned(),
        String::from_utf8_lossy(&ran.stderr).into_owned(),
    )
}

const GENERIC_VEC_EQ: &str = r#"
#[derive(Clone, PartialEq, Eq)]
struct Id(String);

#[derive(Clone, Debug)]
struct MatchedArg {
    vals: Vec<String>,
}

impl PartialEq for MatchedArg {
    fn eq(&self, other: &MatchedArg) -> bool {
        self.vals == other.vals
    }
}

impl Eq for MatchedArg {}

#[derive(Clone, PartialEq, Eq)]
struct FlatMap<K, V> {
    keys: Vec<K>,
    values: Vec<V>,
}

fn main() {
    let a: FlatMap<Id, MatchedArg> = FlatMap {
        keys: vec![Id(String::from("x"))],
        values: vec![MatchedArg { vals: vec![String::from("one")] }],
    };
    let b = a.clone();
    println!("{}", a == b);
    let c: FlatMap<Id, MatchedArg> = FlatMap {
        keys: vec![Id(String::from("y"))],
        values: a.values,
    };
    println!("{}", a == c);
}
"#;

#[test]
fn a_derived_eq_over_generic_vec_fields_compares_by_borrow() {
    let (status, stdout, stderr) = build(GENERIC_VEC_EQ, "generic-vec-eq");
    assert_eq!(status, Some(0), "the probe compiles and runs; stderr: {stderr}");
    assert_eq!(stdout, "true\nfalse\n", "the derived equality compares the elements, not the vector moves");
}
