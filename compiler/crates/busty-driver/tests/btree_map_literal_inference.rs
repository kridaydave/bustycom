//! A `BTreeMap` local inferred from unsuffixed literals settles its open
//! arguments against a later `&BTreeMap<&'static str, i64>` parameter: the two
//! instantiation rows are one map type even though the local's value argument
//! is still an inference variable when the argument is passed.

use std::path::PathBuf;
use std::process::Command;

#[test]
fn a_literal_inserted_map_passes_to_a_static_key_signature() {
    let dir = std::env::temp_dir().join(format!("bustc-btree-infer-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let source = dir.join("main.rs");
    std::fs::write(
        &source,
        "use std::collections::BTreeMap;\n\
         fn dump(m: &BTreeMap<&'static str, i64>) -> i64 {\n\
             let mut s = 0;\n\
             for (k, v) in m {\n\
                 s += k.len() as i64 * 10 + v;\n\
             }\n\
             s\n\
         }\n\
         fn main() {\n\
             let mut m = BTreeMap::new();\n\
             m.insert(\"a\", 2);\n\
             m.insert(\"bb\", 4);\n\
             println!(\"{}\", dump(&m));\n\
         }\n",
    )
    .expect("a source file");
    let built = Command::new(PathBuf::from(env!("CARGO_BIN_EXE_bustc")))
        .args(["--crate-name", "main", "--edition=2021", "-o"])
        .arg(dir.join("main.out"))
        .arg(&source)
        .output()
        .expect("the compiler runs");
    assert!(
        built.status.success(),
        "the literal map settles against the signature:\n{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(dir.join("main.out")).output().expect("the program runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(ran.status.code(), Some(0), "the program exited cleanly");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "36\n");
}
