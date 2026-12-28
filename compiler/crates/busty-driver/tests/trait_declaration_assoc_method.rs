//! A trait declaration's method signature names `Self::Error`: the metadata row
//! must spell the projection rather than skip the whole declaration method.

use std::process::Command;

#[test]
fn a_declaration_method_naming_an_associated_type_crosses() {
    let dir = std::env::temp_dir().join(format!("bustc-trait-decl-assoc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a directory");
    std::fs::write(
        dir.join("dep.rs"),
        "pub trait Map { type Error; fn entry(&mut self, k: u8) -> Result<(), Self::Error>; }\n",
    )
    .expect("the dependency");
    let build = Command::new(env!("CARGO_BIN_EXE_bustc"))
        .args(["--crate-name", "dep", "--edition=2021", "--crate-type", "lib", "--emit=metadata", "--out-dir"])
        .arg(&dir)
        .arg(dir.join("dep.rs"))
        .output()
        .expect("the compiler runs");
    let meta = std::fs::read_to_string(dir.join("libdep.rmeta")).expect("the metadata image");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(build.status.success(), "the dependency compiles:\n{}", String::from_utf8_lossy(&build.stderr));
    assert!(
        meta.lines().any(|line| line.starts_with("trait-method\t-\tMap\tSelf\tentry\t")),
        "the declaration method row crosses:\n{meta}"
    );
    assert!(
        meta.contains("assoc:Map#Error#param:0"),
        "its Self::Error return keeps the projection:\n{meta}"
    );
}
