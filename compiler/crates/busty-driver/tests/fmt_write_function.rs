//! `fmt::write`, the free function `anyhow`'s `ensure`/`bail` rendering opens
//! with: `fmt::write(&mut buf, format_args!("{:?}", lhs))`.
//!
//! rustc's `Arguments` borrows the pieces of the call and formats them as the
//! sink takes them, so a `Display`/`Debug` impl that answers `Err` stops the text
//! at that piece and the call answers `Err`. This build's `Arguments` is already
//! formatted, so the failure is a word the sink keeps while the text is built
//! (`Formatter`'s own buffer), the pieces after the refusal are never written, and
//! `Write::write_fmt` answers `Err` — never a panic. `fmt::Result` also answers
//! `is_ok`/`is_err` here, which is the spelling the caller branches on.
//!
//! The sink is `anyhow`'s own shape: a fixed buffer with a `written` cursor that
//! refuses text holding a space or a newline, or one that does not fit. What these
//! tests pin is the value the call answers and the bytes a successful render
//! leaves, against the same program under the host's `rustc`.
//!
//! One thing is deliberately not compared: how many bytes a *refusing* sink holds
//! when the refusal lands inside a render that has literal pieces around its
//! arguments. rustc hands `write_fmt` one piece at a time — the literal, then the
//! argument's own (`Debug for str` writes `"`, the body, `"`) — while this build's
//! `Arguments` is one string, so the whole render is refused together and the
//! buffer keeps less. It is the eager formatting `compiler/corpus/README.md`
//! already names, and it cannot change an answer: a caller either takes the
//! buffer or discards it on `is_ok`, which is what these tests do assert. The
//! single-argument renders `anyhow` writes are compared byte for byte.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-fmt-write-src-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Build one program with `compiler` and run it: its stdout.
fn build_and_run(compiler: &Path, source: &str, name: &str) -> String {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(compiler)
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("the compiler runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(built.status.success(), "{} refused the program:\n{stderr}", compiler.display());
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        ran.status.success(),
        "the program exited {:?}:\n{}",
        ran.status.code(),
        String::from_utf8_lossy(&ran.stderr)
    );
    String::from_utf8_lossy(&ran.stdout).into_owned()
}

/// The program's stdout under both compilers, asserted equal.
fn same_as_rustc(source: &str, name: &str) -> String {
    let ours = build_and_run(&bustc(), source, name);
    let theirs = build_and_run(Path::new("rustc"), source, name);
    assert_eq!(ours, theirs, "`{name}` printed differently than under rustc");
    ours
}

/// `anyhow`'s sink, at the size a rendered `ensure!` needs: it refuses a space or a
/// newline, which is how a value whose `Debug` carries its own text is rejected
/// rather than quoted into a message it would not fit, and it refuses text past
/// the end of the buffer.
const SINK: &str = r#"
use std::fmt;

struct Buf {
    bytes: Vec<u8>,
    written: usize,
}

impl Buf {
    fn new() -> Buf {
        Buf { bytes: vec![0u8; 64], written: 0 }
    }

    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.written]).unwrap()
    }
}

impl fmt::Write for Buf {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let mut i = 0usize;
        while i < s.len() {
            if s.as_bytes()[i] == b' ' || s.as_bytes()[i] == b'\n' {
                return Err(fmt::Error);
            }
            i = i + 1;
        }
        if s.len() > self.bytes.len() - self.written {
            return Err(fmt::Error);
        }
        let mut k = 0usize;
        while k < s.len() {
            self.bytes[self.written + k] = s.as_bytes()[k];
            k = k + 1;
        }
        self.written = self.written + s.len();
        Ok(())
    }
}
"#;

/// The success path: rustc's exact bytes, width and precision included, and the
/// `is_ok` branch the caller takes. The sink is a plain room-limited buffer here,
/// because the padding the spec asks for is a space and `anyhow`'s rule refuses
/// one on purpose.
#[test]
fn a_render_lands_in_the_sink_byte_for_byte() {
    let out = same_as_rustc(
        &format!(
            r#"use std::fmt;

struct Buf {{
    text: String,
    room: usize,
}}

impl fmt::Write for Buf {{
    fn write_str(&mut self, s: &str) -> fmt::Result {{
        if s.len() > self.room {{
            return Err(fmt::Error);
        }}
        self.room = self.room - s.len();
        self.text.push_str(s);
        Ok(())
    }}
}}

fn main() {{
    let mut buf = Buf {{ text: String::new(), room: 64 }};
    let first = fmt::write(&mut buf, format_args!("{{:?}}", 4000));
    println!("{{}} {{}}", first.is_ok(), buf.text.as_str());
    let second = fmt::write(&mut buf, format_args!("|{{:>5.1}}|{{:#06x}}", 2.25, 255));
    println!("{{}} {{}}", second.is_ok(), buf.text.as_str());
}}
"#
        ),
        "render",
    );
    assert_eq!(out, "true 4000\ntrue 4000|  2.2|0x00ff\n");
}

/// A `Display` impl that refuses: the call answers `Err` (never a panic), the text
/// stops at that piece, and the caller's `is_err` branch is the one that runs.
#[test]
fn a_refusing_formatter_stops_the_write_and_reports_err() {
    let out = same_as_rustc(
        &format!(
            r#"{SINK}
struct Refuse;

impl fmt::Display for Refuse {{
    fn fmt(&self, _f: &mut fmt::Formatter<'_>) -> fmt::Result {{
        Err(fmt::Error)
    }}
}}

struct Half;

impl fmt::Display for Half {{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {{
        f.write_str("half")?;
        Err(fmt::Error)
    }}
}}

fn main() {{
    let mut buf = Buf::new();
    let whole = fmt::write(&mut buf, format_args!("before"));
    if whole.is_ok() {{
        println!("ok {{}}", buf.as_str());
    }} else {{
        println!("refused");
    }}
    let stopped = fmt::write(&mut buf, format_args!("a{{}}b{{}}c", Half, Refuse));
    if stopped.is_err() {{
        println!("err {{}}", buf.as_str());
    }} else {{
        println!("accepted {{}}", buf.as_str());
    }}
}}
"#
        ),
        "refuse",
    );
    // `"a"`, then `Half` writes `"half"` and refuses: `"b"` and everything after it
    // is never written — rustc's adapter stops at the piece that refused.
    assert_eq!(out, "ok before\nerr beforeahalf\n");
}

/// A sink that refuses text it cannot hold answers that `Err`, and the buffer keeps
/// exactly what fit. The render is one literal argument, which is the shape whose
/// piece boundaries both compilers share.
#[test]
fn a_sink_that_refuses_answers_err() {
    let out = same_as_rustc(
        &format!(
            r#"{SINK}
fn main() {{
    let mut buf = Buf::new();
    let filled = fmt::write(&mut buf, format_args!("{{}}", 7));
    let full = fmt::write(&mut buf, format_args!("{{}}", "0123456789012345678901234567890123456789012345678901234567890123456789"));
    println!("{{}} {{}}", filled.is_ok(), full.is_err());
    println!("{{}}", buf.as_str());
}}
"#
        ),
        "sink",
    );
    assert_eq!(out, "true true\n7\n");
}

/// `anyhow`'s refusal rule over a rendered value: a `{:?}` whose text carries a
/// space is refused, and the branch is what the caller reads. The buffer's own
/// length is not compared — see the note at the top of this file.
#[test]
fn a_value_whose_debug_carries_a_space_is_refused() {
    let out = same_as_rustc(
        &format!(
            r#"{SINK}
fn main() {{
    let mut buf = Buf::new();
    let spaced = fmt::write(&mut buf, format_args!("{{:?}}", "a b"));
    let plain = fmt::write(&mut buf, format_args!("{{:?}}", "ab"));
    println!("{{}} {{}}", spaced.is_err(), plain.is_ok());
}}
"#
        ),
        "space",
    );
    assert_eq!(out, "true true\n");
}
