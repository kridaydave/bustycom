//! `&mut T` where `&mut dyn Trait` is wanted, for the borrows that are not a
//! struct this crate declares.
//!
//! The unsizing coercion had two arms — `&Adt` and `Box<Adt>` — and the vtable's
//! `concrete` was a `DefId`, so every builtin pointee refused twice: `&mut
//! String` was `E0308` at the coercion, and `Box<String>` reached the table's
//! builder and was `BUSTY002` there. `write!(&mut s, …)` into a `String` — how
//! every crate builds text — is that shape, and so is passing `&mut s` to a
//! `fn f(w: &mut dyn fmt::Write)`.
//!
//! Two seams had to move, and the second is the one the error message hid: a
//! place borrow (`&mut s` on a `String`) answers its position with `expect`, a
//! unification, so the trait-object position refused before `coerce` ever ran.
//! A `Dyn` position now goes through the coercion; every other position keeps
//! the unification.
//!
//! The tests below are the census, not a spot list: each accepted shape is
//! compiled with both compilers and the programs' stdout compared. The two
//! shapes that cannot agree byte for byte are pinned against this build's own
//! output with rustc's bytes named beside them — they are the documented
//! piece-granularity divergence, not a new one.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn rustc() -> PathBuf {
    std::env::var_os("RUSTC_REAL").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("rustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-dyn-sink-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn build(compiler: &Path, source: &str, dir: &Path, name: &str) -> std::process::Output {
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    Command::new(compiler)
        .arg("--edition=2021")
        .arg("-o")
        .arg(dir.join(name))
        .arg(&file)
        .output()
        .expect("the compiler runs")
}

/// Compile and run `source` with this build alone, answering its stdout.
fn runs(source: &str, name: &str) -> String {
    let dir = scratch(name);
    let built = build(&bustc(), source, &dir, "probe");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(built.status.success(), "{name}: this build refused a program rustc runs:\n{stderr}");
    let ran = Command::new(dir.join("probe")).output().expect("the program runs");
    let _ = std::fs::remove_dir_all(&dir);
    String::from_utf8_lossy(&ran.stdout).into_owned()
}

/// The program's stdout under both compilers, which must agree byte for byte.
fn agrees_with_rustc(source: &str, name: &str) {
    let theirs = {
        let dir = scratch(&format!("{name}-rustc"));
        let built = build(&rustc(), source, &dir, "theirs");
        let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
        assert!(built.status.success(), "{name}: rustc refused the differential program, which is this test's own bug:\n{stderr}");
        let ran = Command::new(dir.join("theirs")).output().expect("rustc's program runs");
        let _ = std::fs::remove_dir_all(&dir);
        (String::from_utf8_lossy(&ran.stdout).into_owned(), ran.status.code())
    };
    let dir = scratch(name);
    let built = build(&bustc(), source, &dir, "probe");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(built.status.success(), "{name}: this build refused a program rustc runs:\n{stderr}");
    let ran = Command::new(dir.join("probe")).output().expect("the program runs");
    let _ = std::fs::remove_dir_all(&dir);
    let ours = String::from_utf8_lossy(&ran.stdout).into_owned();
    assert_eq!(ours, theirs.0, "{name}: this build's bytes differ from rustc's");
    assert_eq!(ran.status.code(), theirs.1, "{name}: exit codes differ");
}

/// A program that must not compile, and what this build says about it.
fn refuses(source: &str, name: &str) -> String {
    let dir = scratch(name);
    let built = build(&bustc(), source, &dir, "probe");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!built.status.success(), "{name}: a program that must not compile compiled");
    String::from_utf8_lossy(&built.stderr).into_owned()
}

/// `write!(&mut s, …)` into a `String` appends rustc's bytes, with a width, a
/// precision and an inline named argument in the format string, and the macro's
/// value is `Ok` because a `String` never refuses.
#[test]
fn write_into_a_string_appends_rustc_bytes() {
    agrees_with_rustc(
        r#"
use core::fmt::{self, Write};

fn main() {
    let mut s = String::new();
    let count = 42;
    let name = "ab";
    let first = write!(&mut s, "[{:>5}|{:.2}|{name}]", count, 3.14159);
    let mut tail = String::new();
    let filled = write!(&mut tail, "{}", 'x');
    s.push_str(tail.as_str());
    let more = write!(&mut s, "{:08}|{:#x}", 7, 255);
    let mut first_ok = false;
    match first {
        Ok(_) => first_ok = true,
        Err(_) => {}
    }
    let mut rest_ok = false;
    match more {
        Ok(_) => rest_ok = true,
        Err(_) => {}
    }
    let mut filled_ok = false;
    match filled {
        Ok(_) => filled_ok = true,
        Err(_) => {}
    }
    if first_ok && rest_ok && filled_ok {
        println!("ok {}", s.as_str());
    } else {
        println!("refused");
    }
}
"#,
        "write-into-a-string",
    );
}

/// `&mut s` handed to a `&mut dyn fmt::Write` parameter: the borrow unsizes, the
/// parameter writes through the table, and `Box<String>` unsizes the same way.
#[test]
fn a_string_borrow_reaches_a_dyn_parameter() {
    agrees_with_rustc(
        r#"
use core::fmt::{self, Write};

fn describe(w: &mut dyn fmt::Write, n: i64) -> fmt::Result {
    write!(w, "n={}", n)
}

fn measure(w: &dyn fmt::Write, n: i64) -> i64 {
    let sink = w;
    let _ = sink;
    n + 1
}

struct Held {
    inner: Box<dyn fmt::Write>,
}

fn main() {
    let mut t = String::new();
    let r = describe(&mut t, 7);
    let _ = r;
    println!("[{}]", t.as_str());
    let text = String::new();
    let shared: &dyn fmt::Write = &text;
    println!("{}", measure(shared, 3));
    let mut held = Held { inner: Box::new(String::new()) };
    let empty = held.inner.write_str("").is_ok();
    println!("{}", empty);
}
"#,
        "dyn-parameter",
    );
}

/// A crate's own `Write` behind `&mut dyn`, written through the parameter: the
/// sink's own `write_str` runs, so the table's entry is the impl's body.
#[test]
fn a_user_sink_reaches_the_table() {
    let stdout = runs(
        r#"
use core::fmt::{self, Write};

struct Tagged {
    text: String,
}

impl Write for Tagged {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.text.push('<');
        self.text.push_str(s);
        self.text.push('>');
        fmt::Result::Ok(())
    }
}

fn describe(w: &mut dyn fmt::Write, n: i64) -> fmt::Result {
    write!(w, "n={}", n)
}

fn main() {
    let mut t = Tagged { text: String::new() };
    let kept = Tagged { text: String::from("kept") };
    let r = describe(&mut t, 3);
    let _ = r;
    println!("{}", t.text.as_str());
    println!("{}", kept.text.as_str());
}
"#,
        "user-sink",
    );
    // rustc brackets each piece — `<n=><3>` — because its adapter calls
    // `write_str` once per literal and once per argument. This build's
    // `Arguments` is one string, so the sink is called once. The corpus README
    // names the divergence; the bytes here are this build's own.
    assert_eq!(stdout, "<n=3>\nkept\n", "the user sink's bytes");
}

/// The `Err` path: a sink that refuses makes `write!` answer `Err`, through the
/// object and through a concrete `&mut Write` alike — rustc's answer in both
/// spellings.
#[test]
fn a_refusing_sink_answers_err() {
    agrees_with_rustc(
        r#"
use core::fmt::{self, Write};

struct Refuse;

impl Write for Refuse {
    fn write_str(&mut self, _s: &str) -> fmt::Result {
        fmt::Result::Err(fmt::Error)
    }
}

fn describe(w: &mut dyn fmt::Write, n: i64) -> fmt::Result {
    write!(w, "n={}", n)
}

fn main() {
    let mut bad = Refuse;
    let through_object = describe(&mut bad, 9);
    let mut sink = Refuse;
    let concrete = write!(&mut sink, "x{}", 1);
    let mut text = String::new();
    let fine = write!(&mut text, "fine");
    let mut both = String::new();
    match through_object {
        Ok(_) => both.push_str("object ok;"),
        Err(_) => both.push_str("object err;"),
    }
    match concrete {
        Ok(_) => both.push_str("concrete ok;"),
        Err(_) => both.push_str("concrete err;"),
    }
    match fine {
        Ok(_) => both.push_str("string ok"),
        Err(_) => both.push_str("string err"),
    }
    println!("{}", both.as_str());
}
"#,
        "refusing-sink",
    );
}

/// A sink that refuses everything after its first piece keeps what it took, and
/// the answer is `Err`. This build hands the whole text over in one call, so the
/// sink is called once and never refuses — rustc's adapter stops at the second
/// piece and answers `Err`. Same divergence as above, pinned so a change that
/// moves it is seen.
#[test]
fn a_sink_that_takes_only_some_pieces_keeps_what_it_took() {
    let stdout = runs(
        r#"
use core::fmt::{self, Write};

struct FirstOnly {
    text: String,
    calls: i64,
}

impl Write for FirstOnly {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.calls = self.calls + 1;
        if self.calls > 1 {
            return fmt::Result::Err(fmt::Error);
        }
        self.text.push_str(s);
        fmt::Result::Ok(())
    }
}

fn whole(w: &mut dyn fmt::Write, n: i64) -> fmt::Result {
    write!(w, "n={}", n)
}

fn main() {
    let mut sink = FirstOnly { text: String::new(), calls: 0 };
    let r = whole(&mut sink, 5);
    match r {
        Ok(_) => println!("ok {} {}", sink.calls, sink.text.as_str()),
        Err(_) => println!("err {} {}", sink.calls, sink.text.as_str()),
    }
}
"#,
        "partial-sink",
    );
    // rustc: `err 2 n=` — its adapter refuses at the second piece.
    assert_eq!(stdout, "ok 1 n=5\n", "the partial sink's answer");
}

/// A sink whose type implements nothing is rustc's `E0277`, not a table this
/// build pretends to build.
#[test]
fn a_sink_without_an_impl_is_refused_by_name() {
    let stderr = refuses(
        r#"
use std::io::{self, Write};

fn take(w: &mut dyn Write) -> io::Result<()> {
    w.write_all(b"x")
}

fn main() {
    let mut v: Vec<u8> = Vec::new();
    let _ = take(&mut v);
}
"#,
        "no-impl",
    );
    assert!(stderr.contains("E0277"), "expected rustc's E0277, got:\n{stderr}");
    assert!(stderr.contains("Vec<u8>: Write"), "the refusal must name the missing impl:\n{stderr}");
}

/// A shared borrow where an exclusive object is wanted stays rustc's refusal:
/// the coercion adds `&T → &dyn Trait`, never the reverse of mutability.
#[test]
fn a_shared_borrow_is_not_a_mutable_object() {
    let stderr = refuses(
        r#"
use core::fmt::{self, Write};

fn take(w: &mut dyn Write) -> fmt::Result {
    w.write_str("x")
}

fn main() {
    let s = String::new();
    let _ = take(&s);
}
"#,
        "shared-borrow",
    );
    assert!(stderr.contains("E0308") || stderr.contains("E0596"), "expected a borrow-shape refusal, got:\n{stderr}");
}
