//! `as_ptr` off a `Vec`, a `String` and a borrowed `str`: the buffer word of a
//! sequence rustc declares the method on.
//!
//! `Vec::as_ptr` is `&self` and answers the first word of the three a vector is,
//! which is the same word a slice's fat pointer holds — so the pointer is read
//! where the sequence stands and copied nowhere. `String`'s and `str`'s are that
//! pair with a byte element, and the `&Vec`/`&String` receivers rustc's signature
//! makes legal are the same read one dereference away.
//!
//! Two tests. The first pins rustc's bytes on both backends: a pointer read from
//! the wrong word, or from the slot holding the reference rather than from the
//! sequence, prints a different address or reads different memory, so the bytes
//! written through the pointer and the values read back are the whole answer. The
//! second pins the shape that must still refuse — `as_mut_ptr` on a binding that
//! is not `mut` — with rustc's own E0596, because answering the address there
//! would compile a program rustc refuses.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-as-ptr-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Compile `source` with bustc, the LLVM text arm selected when `llvm` is set.
/// Answers the build's stderr and the `probe` binary, or the stderr alone when the
/// build refused. `current_dir` is the scratch directory: two of these run in one
/// process, and the object scratch is per invocation but was once per directory.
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

/// Every receiver the method is declared for: a `Vec` and a `String` place, a
/// borrowed `str`, the two reference receivers, and a write through
/// `as_mut_ptr` that the vector then reads back.
const BUFFER_WORD: &str = r#"fn first_byte(text: &String) -> u8 {
    unsafe { *text.as_ptr() }
}

fn main() {
    let mut numbers = vec![1u8, 2, 3, 4];
    let writable = numbers.as_mut_ptr();
    unsafe {
        *writable.add(1) = 9;
    }
    println!("{:?} {}", numbers, numbers.as_ptr() == writable);

    let view: &[u8] = unsafe { std::slice::from_raw_parts(numbers.as_ptr(), numbers.len()) };
    println!("{:?}", view);

    let text = String::from("hello");
    println!("{} {}", first_byte(&text), text.as_bytes().len());
    let wide = vec![7u16, 300];
    println!("{}", unsafe { *wide.as_ptr().add(1) });
    let borrowed: &str = "héllo";
    println!("{}", unsafe { *borrowed.as_ptr() });
}
"#;

const BUFFER_WORD_STDOUT: &str = "[1, 9, 3, 4] true\n[1, 9, 3, 4]\n104 5\n300\n104\n";

#[test]
fn as_ptr_reads_the_buffer_word_on_both_backends() {
    let dir = scratch("word");
    let (stderr, binary) = build(&dir, "word", BUFFER_WORD, false);
    let Some(binary) = binary else {
        panic!("this build refused `Vec::as_ptr`, which rustc reads:\n{stderr}")
    };
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        BUFFER_WORD_STDOUT,
        "the native arm read the wrong word (stderr: {})",
        String::from_utf8_lossy(&ran.stderr)
    );

    let (stderr, binary) = build(&dir, "word-llvm", BUFFER_WORD, true);
    // The backend needs an assembler — a child `clang`, or the in-process helper
    // this build was not compiled with. Neither is a statement about the word the
    // lowering read, so this test says out loud that it did not run.
    if binary.is_none() && (stderr.contains("no LLVM IR assembler found") || stderr.contains("the `llvm` feature")) {
        eprintln!("no LLVM assembler on this host, so the LLVM arm was not exercised:\n{stderr}");
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    let binary = binary.expect("the LLVM arm refused `Vec::as_ptr`");
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        BUFFER_WORD_STDOUT,
        "the LLVM arm read the wrong word (stderr: {})",
        String::from_utf8_lossy(&ran.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// `as_mut_ptr` takes `&mut self`, so a binding that is not `mut` is rustc's
/// E0596. The address is not a wrong number here — it is a pointer the program
/// was never given, and answering it compiles a program rustc refuses.
#[test]
fn as_mut_ptr_on_a_shared_binding_refuses_with_e0596() {
    let dir = scratch("shared");
    let source = r#"fn main() {
    let numbers = vec![1u8, 2, 3];
    let pointer = numbers.as_mut_ptr();
    println!("{:?}", pointer);
}
"#;
    let (stderr, binary) = build(&dir, "shared", source, false);
    assert!(binary.is_none(), "a `&self`-only method answered a write receiver");
    assert!(
        stderr.contains("E0596"),
        "the refusal is not rustc's E0596:\n{stderr}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
