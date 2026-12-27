//! A carried generic body that reads an associated constant of an open type
//! parameter (`I::MAX_STR_LEN`) and casts a raw pointer through an associated
//! type (`*mut I::Buffer`) crosses the crate boundary and runs.
//!
//! The shape is `itoa`'s `Buffer::format<I: Integer>`; the constant and the
//! projection come from the trait's impl for the concrete `I` at the
//! dependent's instantiation.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn rustc() -> PathBuf {
    std::env::var_os("RUSTC_REAL").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("rustc"))
}

fn scratch(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("bustc-trait-const-{}-{name}-{nanos}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn run_on(args: &[&std::ffi::OsStr]) -> (Option<i32>, String, String) {
    let output = Command::new(bustc()).args(args).output().expect("bustc runs");
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

const DEP: &str = "\
pub trait Sealed: Copy {
    type Buffer;
    fn write(self, buf: &mut Self::Buffer) -> usize;
}

pub trait Integer: Sealed {
    const MAX_STR_LEN: usize;
}

impl Integer for u64 {
    const MAX_STR_LEN: usize = 20;
}

impl Sealed for u64 {
    type Buffer = [u8; 20];
    fn write(self, buf: &mut Self::Buffer) -> usize {
        let n = (self % 10) as usize;
        buf[0] = n as u8;
        n
    }
}

pub struct Buffer {
    bytes: [u8; 40],
}

impl Buffer {
    pub fn new() -> Buffer {
        Buffer { bytes: [0; 40] }
    }
    pub fn format<I: Integer>(&mut self, i: I) -> usize {
        let buf_ptr = self.bytes.as_mut_ptr().cast::<I::Buffer>();
        let string = i.write(unsafe { &mut *buf_ptr });
        if string > I::MAX_STR_LEN {
            return 0;
        }
        string
    }
    pub fn as_text<I: Integer>(&mut self, i: I) -> usize {
        let buf_ptr = self.bytes.as_mut_ptr().cast::<I::Buffer>();
        let n = i.write(unsafe { &mut *buf_ptr });
        let base = self.bytes.as_ptr().cast::<u8>();
        let end = self.bytes.as_mut_ptr().cast::<u8>();
        let _dist = unsafe { end.offset_from(base) };
        let bytes = unsafe { core::slice::from_raw_parts(base, n) };
        let text = unsafe { core::str::from_utf8_unchecked(bytes) };
        text.len()
    }
}
";

const APP: &str = "\
extern crate dep;
use dep::Integer;

fn main() {
    let mut b = dep::Buffer::new();
    let n = b.format(7u64);
    let t = b.as_text(7u64);
    println!(\"{} {}\", n, t);
}
";

fn dependency(dir: &PathBuf) -> PathBuf {
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(dir.join("dep.rs"), DEP).expect("the dependency");
    let (code, _, stderr) = run_on(&[
        "--crate-name".as_ref(),
        "dep".as_ref(),
        "--edition=2024".as_ref(),
        "--crate-type".as_ref(),
        "lib".as_ref(),
        "--emit=dep-info,metadata,link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        dir.join("dep.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the dependency compiles:\n{stderr}");
    out
}

fn program_on(dir: &PathBuf, out: &PathBuf, source: &str) -> (Option<i32>, String, String) {
    std::fs::write(dir.join("app.rs"), source).expect("the program");
    let binary = dir.join("app");
    let (code, stdout, stderr) = run_on(&[
        "--crate-name".as_ref(),
        "app".as_ref(),
        "--edition=2024".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        "-o".as_ref(),
        binary.as_os_str(),
        "-L".as_ref(),
        format!("dependency={}", out.display()).as_ref(),
        "--extern".as_ref(),
        format!("dep={}", out.join("libdep.rlib").display()).as_ref(),
        dir.join("app.rs").as_os_str(),
    ]);
    if code != Some(0) {
        return (code, stdout, stderr);
    }
    let ran = Command::new(&binary).output().expect("the program runs");
    (ran.status.code(), String::from_utf8_lossy(&ran.stdout).into_owned(), stderr)
}

fn rustc_program(dir: &PathBuf, source: &str) -> String {
    let out = dir.join("rustc-out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(rustc())
        .args(["--crate-name", "dep", "--edition", "2024", "--crate-type", "lib", "--out-dir"])
        .arg(&out)
        .arg(dir.join("dep.rs"))
        .output()
        .expect("rustc runs");
    assert!(built.status.success(), "the dependency builds under rustc:\n{}", String::from_utf8_lossy(&built.stderr));
    std::fs::write(dir.join("app.rs"), source).expect("the program");
    let binary = dir.join("rustc-app");
    let built = Command::new(rustc())
        .args(["--edition", "2024", "--out-dir"])
        .arg(&out)
        .arg("-o")
        .arg(&binary)
        .arg("--extern")
        .arg(format!("dep={}", out.join("libdep.rlib").display()))
        .arg(dir.join("app.rs"))
        .output()
        .expect("rustc runs");
    assert!(built.status.success(), "the program builds under rustc:\n{}", String::from_utf8_lossy(&built.stderr));
    let ran = Command::new(&binary).output().expect("the program runs");
    String::from_utf8_lossy(&ran.stdout).into_owned()
}

#[test]
fn a_carried_body_reads_an_associated_const_and_a_projected_pointer() {
    let dir = scratch("assoc-const");
    let out = dependency(&dir);
    let side = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side file");
    assert!(side.contains("\nassocconst\t"), "the constant crosses as the record: {side}");
    let (code, stdout, stderr) = program_on(&dir, &out, APP);
    assert_eq!(code, Some(0), "the program builds and runs:\n{stderr}");
    assert_eq!(stdout, rustc_program(&dir, APP), "and prints what rustc prints for it");
}
