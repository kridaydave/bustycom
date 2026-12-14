//! A field whose type has no layout, at the process boundary.
//!
//! `type Bad = Box<()>;` is refused where it is declared — a box of nothing has no
//! storage in this build — so the alias stores no right-hand side, and a struct
//! whose field names it has a field with no type at all. That silence used to reach
//! the operator as `BUSTY001 the fields of def 1849 could not be resolved: a type
//! they name is not available`: an internal code, a bare def number, and no span,
//! which is a diagnostic nothing can be done with. The pass that runs after the
//! alias fixpoint names the field and its struct at the field's own span, and this
//! test is what keeps that true — it reads stderr, because a corpus row here would
//! pin the alias refusal that comes first, not the sentence this one carries.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-field-layout-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn compile(dir: &PathBuf) -> (Option<i32>, String) {
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let output = Command::new(bustc())
        .args(["--crate-name", "field_layout", "--edition=2024", "--crate-type", "lib", "--emit=metadata"])
        .arg("--out-dir")
        .arg(&out)
        .arg(dir.join("lib.rs"))
        .output()
        .expect("bustc runs");
    (output.status.code(), String::from_utf8_lossy(&output.stderr).into_owned())
}

#[test]
fn a_field_naming_a_refused_alias_is_reported_at_the_field() {
    let dir = scratch("alias");
    std::fs::write(
        dir.join("lib.rs"),
        "type Bad = Box<()>;\n\npub struct W {\n    pub b: Bad,\n}\n",
    )
    .expect("the crate");
    let (code, stderr) = compile(&dir);
    assert!(code.is_some_and(|code| code != 0), "the crate is refused:\n{stderr}");
    assert!(
        stderr.contains("the type of field `b` of `W` has no layout in this build"),
        "the field is named, with its struct:\n{stderr}"
    );
    assert!(
        stderr.contains("lib.rs:4:5"),
        "the message carries the field's own span, not a bare def number:\n{stderr}"
    );
    assert!(
        !stderr.contains("BUSTY001"),
        "no spanless internal code reaches the operator:\n{stderr}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
