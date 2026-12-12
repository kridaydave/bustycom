//! A value of no bytes in the LLVM backend.
//!
//! `void` is legal in LLVM in exactly one position: a function's result. Every
//! other place a value sits — a struct member, a parameter, a call argument, an
//! `insertvalue`'s inserted value — needs a type of its own, and the empty struct
//! `{}` is the one a zero-sized value has. Writing `void` into any of those makes
//! a module every assembler rejects, which the native backend never sees because
//! it does not go through text at all: `Option<Unit>`, `enum Flag { Set(Unit), … }`
//! and `Cell::<()>` compiled natively and failed under `BUSTY_BACKEND=llvm`, where
//! the module text is what the assembler reads.
//!
//! So this test compiles and runs one program that puts a zero-sized value in each
//! of those positions, with the LLVM backend selected. It asserts the program's
//! output, not the module's text: a `{}` that reaches an assembler either lowers
//! to a working program or does not compile at all.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-llvm-zst-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

const PROGRAM: &str = r#"use std::cell::Cell;

struct Unit;

enum Flag {
    Set(Unit),
    Unset,
}

fn labelled(flag: bool) -> Flag {
    if flag {
        Flag::Set(Unit)
    } else {
        Flag::Unset
    }
}

fn main() {
    // A type parameter bound to a type of no bytes: `new(())`, `get()`, `set(())`
    // and `replace(())` each take or return a `()` by value.
    let cell = Cell::new(());
    cell.set(());
    cell.replace(());
    cell.get();
    println!("cell");

    // A member of an `{ i1, T }` whose `T` is zero-sized, built by `Some`.
    let option: Option<Unit> = Some(Unit);
    match option {
        Some(_) => println!("some"),
        None => println!("none"),
    }

    // The same member inside an enum's payload, both written and matched.
    match labelled(true) {
        Flag::Set(_) => println!("set"),
        Flag::Unset => println!("unset"),
    }
}
"#;

#[test]
fn a_zero_sized_value_survives_the_llvm_backend() {
    let dir = scratch("program");
    let file = dir.join("main.rs");
    std::fs::write(&file, PROGRAM).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .env("BUSTY_BACKEND", "llvm")
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    // The backend needs an assembler — a child `llc`/`clang`, or the in-process
    // helper this build was not compiled with. Neither is a statement about the
    // module text, so this test says out loud that it did not run.
    if !built.status.success() && (stderr.contains("no LLVM IR assembler found") || stderr.contains("the `llvm` feature")) {
        eprintln!("no LLVM assembler on this host, so the LLVM backend's text was not exercised:\n{stderr}");
        return;
    }
    assert!(built.status.success(), "the LLVM backend refused a zero-sized value:\n{stderr}");
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "cell\nsome\nset\n",
        "the program printed the wrong lines (stderr: {})",
        String::from_utf8_lossy(&ran.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The seam this test hangs on: the LLVM backend is selected by an environment
/// variable, so a build that maps anything but `llvm` to the native encoder would
/// leave this test compiling a program the native backend never failed on.
#[test]
fn the_llvm_backend_is_the_one_this_test_selects() {
    let printed = Command::new(bustc()).args(["--print", "busty-backend"]).env("BUSTY_BACKEND", "llvm").output();
    let Ok(printed) = printed else { return };
    let backend = String::from_utf8_lossy(&printed.stdout).trim().to_owned();
    assert!(
        backend.starts_with("llvm"),
        "`BUSTY_BACKEND=llvm` selected `{backend}`, so the zero-sized test above would not exercise the LLVM arm"
    );
}
