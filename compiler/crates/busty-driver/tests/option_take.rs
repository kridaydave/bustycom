//! `Option::take`: the payload out of a place, and `None` written back into it.
//!
//! rustc's body is `self.replace(None)`, and the two representations of an
//! `Option` here are why that body — not a zero-filled slot — is the one to take:
//! a tagged `{ i1, T }` writes `None` as all-zero bytes, while `Option<char>` and
//! `Option<&T>` keep their tag in a niche (`0x11_0000`, a null data word). A
//! `mem::take` that zero-filled the slot would answer `Some('\0')` and
//! `Some("")` for those two, which is a wrong answer with no diagnostic.
//!
//! Three tests. The first pins rustc's bytes on both backends across the two
//! representations, a `Vec` payload, a struct field and a `&mut Option<T>`
//! parameter. The second pins the temporary: rustc `&mut`-borrows the statement's
//! own temporary, so `Some(String::from("x")).take()` runs. The third pins the
//! refusal a shared binding gets — rustc's E0596, not a missing method.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-option-take-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Compile `source` with bustc, the LLVM text arm selected when `llvm` is set.
/// Answers the build's stderr and the `probe` binary, or the stderr alone when the
/// build refused.
fn build(dir: &Path, name: &str, source: &str, llvm: bool) -> (String, Option<PathBuf>) {
    let file = dir.join(format!("{name}.rs"));
    std::fs::write(&file, source).expect("the program is written out");
    let out = dir.join(format!("{name}-out"));
    std::fs::create_dir_all(&out).expect("an output directory");
    let mut command = Command::new(bustc());
    command
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .current_dir(dir);
    if llvm {
        command.env("BUSTY_BACKEND", "llvm");
    }
    let built = command.output().expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    if built.status.success() {
        (stderr, Some(out.join("probe")))
    } else {
        (stderr, None)
    }
}

/// Both representations of `None`, a payload that owns a buffer, a struct field,
/// and a slot drained through a `&mut` parameter.
const TAKE: &str = r#"struct Holder {
    slot: Option<String>,
}

fn drain(slot: &mut Option<String>) -> Option<String> {
    slot.take()
}

fn main() {
    let mut held: Option<String> = Some(String::from("held"));
    let taken = held.take();
    println!("{:?} {:?}", taken, held);
    println!("{:?} {:?}", held.take(), held);

    let mut letter: Option<char> = Some('x');
    println!("{:?} {:?} {}", letter.take(), letter, letter.is_none());

    let text = String::from("abc");
    let mut view: Option<&str> = Some(text.as_str());
    println!("{:?} {:?}", view.take(), view);

    let mut nested: Option<Vec<u8>> = Some(vec![1, 2, 3]);
    println!("{:?} {:?}", nested.take(), nested);

    let mut holder = Holder { slot: Some(String::from("in a field")) };
    println!("{:?} {:?}", holder.slot.take(), holder.slot);

    let mut own = Some(String::from("through a reference"));
    println!("{:?} {:?}", drain(&mut own), own);
}
"#;

const TAKE_STDOUT: &str = "Some(\"held\") None\nNone None\nSome('x') None true\nSome(\"abc\") None\nSome([1, 2, 3]) None\nSome(\"in a field\") None\nSome(\"through a reference\") None\n";

#[test]
fn take_moves_the_payload_and_writes_none_on_both_backends() {
    let dir = scratch("payload");
    let (stderr, binary) = build(&dir, "payload", TAKE, false);
    let Some(binary) = binary else { panic!("this build refused `Option::take`, which rustc reads:\n{stderr}") };
    let ran = Command::new(&binary).output().expect("the program runs");
    let out = String::from_utf8_lossy(&ran.stdout);
    eprintln!("native arm printed:\n{out}");
    assert_eq!(out, TAKE_STDOUT, "the native arm printed the wrong lines (stderr: {})", String::from_utf8_lossy(&ran.stderr));

    let (stderr, binary) = build(&dir, "payload-llvm", TAKE, true);
    // The backend needs an assembler — a child `clang`, or the in-process helper
    // this build was not compiled with. Neither is a statement about the slot the
    // take wrote, so this test says out loud that it did not run.
    if binary.is_none() && (stderr.contains("no LLVM IR assembler found") || stderr.contains("the `llvm` feature")) {
        eprintln!("no LLVM assembler on this host, so the LLVM arm was not exercised:\n{stderr}");
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    let binary = binary.expect("the LLVM arm refused `Option::take`");
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        TAKE_STDOUT,
        "the LLVM arm printed the wrong lines (stderr: {})",
        String::from_utf8_lossy(&ran.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A temporary is a place rustc will `&mut`-borrow for the length of the
/// statement, so `Some(..).take()` runs there and the `None` it writes lands in
/// the statement's own slot.
#[test]
fn take_on_a_temporary_runs() {
    let dir = scratch("temporary");
    let source = r#"fn make() -> Option<String> {
    Some(String::from("from a call"))
}

fn main() {
    let taken = Some(String::from("x")).take();
    println!("{:?}", taken);
    println!("{:?}", make().take());
}
"#;
    let (stderr, binary) = build(&dir, "temporary", source, false);
    let Some(binary) = binary else { panic!("this build refused a `take` on a temporary, which rustc runs:\n{stderr}") };
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "Some(\"x\")\nSome(\"from a call\")\n",
        "a temporary's `take` printed the wrong lines (stderr: {})",
        String::from_utf8_lossy(&ran.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// `take` borrows mutably, so an `Option` bound without `mut` is rustc's E0596.
#[test]
fn take_on_a_shared_binding_refuses_with_e0596() {
    let dir = scratch("shared");
    let source = r#"fn main() {
    let held = Some(String::from("x"));
    let taken = held.take();
    println!("{:?}", taken);
}
"#;
    let (stderr, binary) = build(&dir, "shared", source, false);
    assert!(binary.is_none(), "a `&mut self` method answered a shared binding");
    assert!(stderr.contains("E0596"), "the refusal is not rustc's E0596:\n{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}
