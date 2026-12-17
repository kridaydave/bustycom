//! `std::io::Bytes`: the adaptor `Read::bytes` hands back.
//!
//! rustc writes `bytes` as a *provided* trait method, and this build writes no
//! trait method body, so the call is lowered to the modelled io module's own
//! constructor — `bytes_of(reader)` — and the walk beside it is real source:
//! `impl<R: Read> Iterator for Bytes<R>` with `Ok(0)` from `read` as the end.
//!
//! The two receivers that matter are exercised here, because they are two
//! different questions: a concrete reader (`impl Read` found by the receiver's
//! type) and a body's own `R: Read` parameter, which is the one serde_json's
//! `IoRead::new` writes inside a `LineColIterator<io::Bytes<R>>`. The last two
//! tests pin what must *not* change: a type with no `Read` still refuses by
//! name, and an inherent `bytes` on the receiver still wins over the adaptor.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn rustc() -> PathBuf {
    std::env::var_os("RUSTC_REAL").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("rustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-io-bytes-{}-{name}", std::process::id()));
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

/// The program's stdout and exit code under both compilers, which must agree.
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

/// A reader of a fixed byte string, which is the concrete receiver a program
/// writes for itself.
const JOURNAL: &str = r#"
struct Journal {
    data: Vec<u8>,
    at: usize,
}

impl std::io::Read for Journal {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.at >= self.data.len() {
            return Ok(0);
        }
        let mut n = 0;
        while n < buf.len() && self.at + n < self.data.len() {
            buf[n] = self.data[self.at + n];
            n += 1;
        }
        self.at += n;
        Ok(n)
    }
}
"#;

/// `reader.bytes()` over a concrete `Read`: one byte a turn, `Ok(0)` the end,
/// and the adaptor's `Item` is `io::Result<u8>` rather than a bare byte.
#[test]
fn the_adaptor_walks_a_concrete_reader() {
    agrees_with_rustc(
        &format!(
            r#"
use std::io::Read;
{JOURNAL}
fn main() {{
    let journal = Journal {{ data: vec![b'a', b'b', b'c'], at: 0 }};
    let mut bytes: std::io::Bytes<Journal> = journal.bytes();
    let mut seen = 0;
    let mut text = String::new();
    loop {{
        match bytes.next() {{
            Some(Ok(byte)) => {{
                seen += 1;
                text.push(byte as char);
            }}
            Some(Err(error)) => {{
                let _ = error.kind();
                break;
            }}
            None => break,
        }}
    }}
    println!("{{}} {{}}", seen, text.as_str());
}}
"#
        ),
        "concrete-reader",
    );
}

/// The receiver serde_json writes: `reader.bytes()` at a body's own `R: Read`
/// parameter, with the adaptor's type written out at that parameter and walked
/// through `for`.
#[test]
fn the_adaptor_is_a_parameters_own_type() {
    agrees_with_rustc(
        &format!(
            r#"
{JOURNAL}
fn adapt<R: std::io::Read>(reader: R) -> std::io::Bytes<R> {{
    reader.bytes()
}}

fn main() {{
    let journal = Journal {{ data: vec![b'o', b'k'], at: 0 }};
    let mut total = 0;
    let mut text = String::new();
    for step in adapt(journal) {{
        match step {{
            Ok(byte) => {{
                total += 1;
                text.push(byte as char);
            }}
            Err(_) => break,
        }}
    }}
    println!("{{}} {{}}", total, text.as_str());
}}
"#
        ),
        "read-parameter",
    );
}

/// The end-of-stream byte is read and not reported: a reader that answers one
/// byte and then `Ok(0)` yields exactly one step, which is the difference
/// between this adaptor and a loop that reads a buffer itself.
#[test]
fn the_zero_read_ends_the_walk() {
    agrees_with_rustc(
        r#"
use std::io::Read;

struct Empty;

impl std::io::Read for Empty {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        Ok(0)
    }
}

fn main() {
    let mut bytes = Empty.bytes();
    let mut steps = 0;
    loop {
        match bytes.next() {
            Some(_) => steps += 1,
            None => break,
        }
    }
    println!("{}", steps);
}
"#,
        "zero-read",
    );
}

/// A type with no `Read` impl still refuses by name: the adaptor is the
/// reader's, not every receiver's.
#[test]
fn a_receiver_without_read_still_names_the_method() {
    let stderr = refuses(
        r#"
struct Plain {
    value: u64,
}

fn main() {
    let plain = Plain { value: 1 };
    let _bytes = plain.bytes();
    println!("{}", plain.value);
}
"#,
        "no-read",
    );
    assert!(
        stderr.contains("no method named `bytes` found for struct `Plain`"),
        "an unknown `bytes` must be refused by name, got:\n{stderr}"
    );
}

/// An inherent `bytes` on the receiver wins over the trait's adaptor, exactly as
/// it wins over any trait method at the same step.
#[test]
fn an_inherent_bytes_wins_over_the_adaptor() {
    agrees_with_rustc(
        &format!(
            r#"
{JOURNAL}
struct Wrapped {{
    journal: Journal,
}}

impl Wrapped {{
    fn bytes(&self) -> u64 {{
        7
    }}
}}

fn main() {{
    let wrapped = Wrapped {{ journal: Journal {{ data: vec![b'z'], at: 0 }} }};
    println!("{{}}", wrapped.bytes());
}}
"#
        ),
        "inherent-wins",
    );
}
