//! A `Cow<'_, str>` releases its owned buffer and never frees a borrowed one.
//!
//! `Cow` is the build's two-shaped text: a borrowed half (`Cow::Borrowed`) and an
//! owned half (`Cow::Owned`). Releasing it is the whole risk — a `Cow::Borrowed`
//! that frees its borrowed text corrupts static memory, and a `Cow::Owned` that is
//! read through `Display`/`as_ref` and then never freed leaks the buffer. stdout
//! cannot see either: an owned `Cow` that leaks prints exactly the bytes an owned
//! `Cow` that is freed prints. This gate reads valgrind's accounting instead —
//! `allocs == frees`, nothing in use at exit, no invalid free — and the program's
//! bytes are asserted too, so a `Cow::Owned` printed through the wrong (borrowed)
//! half — the empty text — fails here as a value, not only as a leak.
//!
//! It failed on master: reading a bare `Cow` binding for a view lowered the local
//! as a whole-value *move*, which cleared its drop flag. The guarded `Drop` at the
//! end of the scope then never ran and every `Cow::Owned`'s buffer was lost —
//! `10 bytes in 1 block definitely lost` on a single owned value. The value was
//! still correct (`Display` read the owned half before the flag was consulted), so
//! the corpus was green while the allocator lost the buffer.
//!
//! A `Cow::Borrowed` whose release freed the borrowed text would abort under
//! valgrind as an invalid free on static memory; the borrowed half here is a
//! `&'static str` printed and dropped every round.
//!
//! It needs valgrind, which the shipped build requires: a check that cannot be
//! required is not a gate.

use std::path::{Path, PathBuf};
use std::process::Command;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("busty-cow-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// The program under test: many rounds of both halves. Each owned `Cow` is printed
/// through `Display` and then `as_ref`, and kept so a bug that frees it under the
/// view would surface as a later print, a leak, or an invalid free. A `Cow::Owned`
/// printed twice at the end proves the view does not consume the binding.
const PROGRAM: &str = r#"
use std::borrow::Cow;

fn emit_owned(tag: i64) -> i64 {
    let o: Cow<str> = Cow::Owned(String::from("owned-buffer-payload"));
    println!("{}:{}", tag, o);
    println!("{}r:{}", tag, o.as_ref());
    println!("{}a:{}", tag, o);
    o.as_ref().len() as i64
}

fn main() {
    let mut total = 0;
    let mut i = 0;
    while i < 200 {
        let b: Cow<str> = Cow::Borrowed("borrowed-static-text");
        println!("b:{}", b);
        total = total + b.as_ref().len() as i64;
        total = total + emit_owned(i);
        i = i + 1;
    }
    let kept: Cow<str> = Cow::Owned(String::from("kept-owned"));
    println!("first:{}", kept);
    println!("second:{}", kept);
    total = total + kept.as_ref().len() as i64;
    println!("total:{}", total);
}
"#;

fn compile(dir: &Path) -> PathBuf {
    let source = dir.join("main.rs");
    std::fs::write(&source, PROGRAM).expect("the program is written out");
    let binary = dir.join("main");
    let built = Command::new(env!("CARGO_BIN_EXE_bustc"))
        .arg(&source)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("this compiler runs");
    assert!(
        built.status.success(),
        "the compiler refused the program: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    binary
}

/// One line of valgrind's summary, or a panic naming what it read instead.
fn summary<'a>(text: &'a str, label: &str) -> &'a str {
    text.lines()
        .find(|line| line.contains(label))
        .unwrap_or_else(|| panic!("valgrind printed no `{label}`:\n{text}"))
}

#[test]
fn a_cow_gives_back_its_owned_buffer_and_leaves_the_borrowed_one() {
    let dir = scratch("leak");
    let binary = compile(&dir);
    let ran = Command::new("valgrind")
        .arg("--leak-check=full")
        .arg("--error-exitcode=99")
        .arg(&binary)
        .output()
        .expect(
            "valgrind runs: this test reads the allocator's own accounting, and stdout cannot see a free",
        );
    let report = String::from_utf8_lossy(&ran.stderr).into_owned();
    // `99` is valgrind's own leak/invalid-access code; a crash would be a signal.
    assert_eq!(
        ran.status.code(),
        Some(0),
        "valgrind reported a leak or an invalid access (a `Cow::Borrowed` freeing its \
         borrowed text, or a `Cow::Owned` never freed):\n{report}"
    );
    let usage = summary(&report, "total heap usage:");
    let allocations: u64 = usage
        .split("total heap usage: ")
        .nth(1)
        .and_then(|rest| rest.split(" allocs,").next())
        .and_then(|count| count.replace(',', "").parse().ok())
        .unwrap_or_else(|| panic!("no alloc count in `{usage}`"));
    let frees: u64 = usage
        .split(" allocs, ")
        .nth(1)
        .and_then(|rest| rest.split(" frees,").next())
        .and_then(|count| count.replace(',', "").parse().ok())
        .unwrap_or_else(|| panic!("no free count in `{usage}`"));
    assert_eq!(
        allocations, frees,
        "the program allocated {allocations} blocks and freed {frees}: {usage}"
    );
    // A run that gave every block back says so in one line and prints no leak
    // summary at all; a run that leaked prints one. Both are read here, so the
    // assertion holds whichever shape valgrind's report takes.
    let gave_everything_back = report.contains("All heap blocks were freed -- no leaks are possible");
    let nothing_lost = report
        .lines()
        .any(|line| line.contains("definitely lost:") && line.contains("0 bytes in 0 blocks"));
    assert!(
        summary(&report, "in use at exit:").contains("0 bytes in 0 blocks"),
        "nothing may be in use at exit: {}",
        summary(&report, "in use at exit:")
    );
    assert!(
        gave_everything_back || nothing_lost,
        "a `Cow::Owned`'s buffer is lost:\n{report}"
    );
    // The value half: the owned half prints its own text (not the empty borrowed
    // one), the borrowed half prints the static text, and a `Cow` read through a
    // view is still its own to print a second time.
    let stdout = String::from_utf8_lossy(&ran.stdout).into_owned();
    assert!(
        stdout.contains("0:owned-buffer-payload"),
        "a `Cow::Owned` must print its owned text: {}",
        &stdout[..stdout.len().min(240)]
    );
    assert!(
        stdout.contains("b:borrowed-static-text"),
        "a `Cow::Borrowed` must print its borrowed text: {}",
        &stdout[..stdout.len().min(240)]
    );
    assert!(
        stdout.contains("first:kept-owned") && stdout.contains("second:kept-owned"),
        "a `Cow` read through `Display` keeps its value for a second print: {}",
        &stdout[..stdout.len().min(240)]
    );
    assert!(
        stdout.trim_end().ends_with("total:8010"),
        "the program's byte total is wrong: {}",
        stdout.trim_end().rsplit('\n').next().unwrap_or("")
    );
}
