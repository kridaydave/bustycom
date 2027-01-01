//! `&*item.kind()` borrows the pointee of a user `Deref` temporary. The
//! deref call names a field of the temporary the statement still holds, so the
//! match reads the right variant and payload.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn borrow_of_a_deref_temporary_reads_its_pointee() {
    let dir = std::env::temp_dir().join(format!("bustc-borrow-deref-temp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
use std::ops::Deref;

struct Sp<T> {
    val: T,
}

impl<T> Deref for Sp<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.val
    }
}

enum Kind {
    Command(u32),
    Other,
}

struct Item {
    kind: Kind,
}

impl Item {
    fn kind(&self) -> Sp<Kind> {
        match &self.kind {
            Kind::Command(n) => Sp { val: Kind::Command(*n) },
            Kind::Other => Sp { val: Kind::Other },
        }
    }
}

fn describe(item: &Item) -> u32 {
    if !matches!(&*item.kind(), Kind::Command(_)) {
        return 0;
    }
    match &*item.kind() {
        Kind::Command(n) => *n,
        Kind::Other => 99,
    }
}

fn main() {
    let command = Item { kind: Kind::Command(7) };
    let other = Item { kind: Kind::Other };
    println!("{} {}", describe(&command), describe(&other));
}
"#,
    )
    .expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let compiled = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .args(["--error-format=json", "--out-dir"])
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    assert!(
        compiled.status.success(),
        "the deref-temporary borrow compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "7 0\n");
}
