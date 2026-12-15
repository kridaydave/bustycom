//! `core::ptr::write_bytes`: the third of the family beside `copy` and
//! `copy_nonoverlapping`, and the one whose count is easy to misread.
//!
//! The count is in **elements of the pointee**, not in bytes: rustc's
//! `write_bytes::<u32>(p, 0, 2)` zeroes eight bytes, and the fill is a `u8`
//! whatever the pointee is, so the element width scales the *length* and never
//! the value. `zmij` calls `core::ptr::write_bytes(dst, b'0', n)` at
//! `src/lib.rs:1627` and the family's neighbours already had arms, so this one
//! member was the whole wall.
//!
//! What these tests pin is that the count is the element count — one `u32`
//! element is four bytes, two are eight, and a `u8` buffer is one byte each —
//! against rustc's own output, on a zero fill and on a non-zero one, plus the
//! two refusals rustc makes at the call: a `*const` destination and a fill that
//! is not a `u8`.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-ptr-write-bytes-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Build one program, and hand back the compiler's result and the binary's path.
fn build(compiler: &Path, source: &str, name: &str) -> (std::process::Output, PathBuf) {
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
    (built, out.join("probe"))
}

/// Build one program with `compiler` and run it: `(stdout, stderr)`.
fn build_and_run(compiler: &Path, source: &str, name: &str) -> (String, String) {
    let (built, binary) = build(compiler, source, name);
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(
        built.status.success(),
        "{} refused the program:\n{stderr}",
        compiler.display()
    );
    let ran = Command::new(&binary).output().expect("the program runs");
    assert!(
        ran.status.success(),
        "the program exited {:?}:\n{}",
        ran.status.code(),
        String::from_utf8_lossy(&ran.stderr)
    );
    (String::from_utf8_lossy(&ran.stdout).into_owned(), stderr)
}

/// The stdout both compilers must produce from one program.
fn same_as_rustc(source: &str, name: &str) -> String {
    let (ours, _) = build_and_run(&bustc(), source, name);
    let (theirs, _) = build_and_run(Path::new("rustc"), source, name);
    assert_eq!(ours, theirs, "`{name}` printed differently than under rustc");
    ours
}

/// Whether the compiler accepts one program, and what it says when it does not.
fn refused(compiler: &Path, source: &str, name: &str) -> String {
    let (built, _) = build(compiler, source, name);
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(!built.status.success(), "{} accepted a program rustc refuses:\n{source}", compiler.display());
    stderr
}

/// Eight bytes of a `u8` buffer, zeroed: the plain case, and the one the width
/// of the pointee cannot get wrong because it is one.
#[test]
fn zeroing_a_byte_buffer_clears_every_byte() {
    let out = same_as_rustc(
        r#"
use core::ptr;

fn main() {
    let mut buf = [0xFFu8; 8];
    unsafe { ptr::write_bytes(buf.as_mut_ptr(), 0u8, 8) };
    println!("{} {} {} {} {} {} {} {}", buf[0], buf[1], buf[2], buf[3], buf[4], buf[5], buf[6], buf[7]);
}
"#,
        "zero-eight",
    );
    assert_eq!(out, "0 0 0 0 0 0 0 0\n");
}

/// The count is the element count: one `u32` element is four bytes.
///
/// A byte-count implementation of the same call writes one byte and prints
/// `112233ff`; rustc prints four bytes of the fill, so the two are told apart by
/// the first word alone.
#[test]
fn one_element_of_a_word_is_the_pointees_width() {
    let out = same_as_rustc(
        r#"
use core::ptr;

fn main() {
    let mut words = [0x11223344u32, 0x55667788u32];
    unsafe { ptr::write_bytes(words.as_mut_ptr(), 0xFFu8, 1) };
    println!("{:x} {:x}", words[0], words[1]);
}
"#,
        "one-element",
    );
    assert_eq!(out, "ffffffff 55667788\n");
}

/// Two `u32` elements are eight bytes, so the second word goes too — and the
/// word past the write does not.
#[test]
fn two_elements_of_a_word_are_two_words() {
    let out = same_as_rustc(
        r#"
use core::ptr;

fn main() {
    let mut words = [0x11223344u32, 0x55667788u32, 0x99aabbccu32];
    unsafe { ptr::write_bytes(words.as_mut_ptr(), 0u8, 2) };
    println!("{:x} {:x} {:x}", words[0], words[1], words[2]);
}
"#,
        "two-elements",
    );
    assert_eq!(out, "0 0 99aabbcc\n");
}

/// A fill byte that is not zero, on a buffer whose second half a second call
/// writes: the value is the byte at every position, not a shifted word.
#[test]
fn a_non_zero_fill_byte_is_the_byte_at_every_position() {
    let out = same_as_rustc(
        r#"
use core::ptr;

fn main() {
    let mut buf = [0u8; 6];
    unsafe {
        ptr::write_bytes(buf.as_mut_ptr(), 0xABu8, 4);
        ptr::write_bytes(buf.as_mut_ptr().add(4), 0x7fu8, 2);
    }
    println!("{:02x} {:02x} {:02x} {:02x} {:02x} {:02x}", buf[0], buf[1], buf[2], buf[3], buf[4], buf[5]);
}
"#,
        "fill",
    );
    assert_eq!(out, "ab ab ab ab 7f 7f\n");
}

/// `zmij`'s own call, in its own shape: copy the digits down one, pad the tail
/// with `b'0'` to the exponent, and write the point. `src/lib.rs:1626` is the
/// `write_bytes` line, and the count there is `dec_exp as usize + 3 - length` —
/// byte-shaped only because the buffer is a `*mut u8`.
#[test]
fn zmij_pads_the_tail_with_zeros() {
    let out = same_as_rustc(
        r#"
use core::ptr;

fn pad(buffer: *mut u8, length: usize, dec_exp: i32) {
    unsafe {
        ptr::copy(buffer.add(1), buffer, length);
        ptr::write_bytes(buffer.add(length), b'0', dec_exp as usize + 3 - length);
        *buffer.add(dec_exp as usize + 1) = b'.';
    }
}

fn main() {
    let mut buf = [b'1', b'2', b'3', 0u8, 0, 0, 0, 0];
    pad(buf.as_mut_ptr(), 3, 2);
    println!("{} {} {} {} {} {} {}", buf[0], buf[1], buf[2], buf[3], buf[4], buf[5], buf[6]);
}
"#,
        "zmij",
    );
    assert_eq!(out, "50 51 0 46 48 0 0\n");
}

/// A length larger than the allocation is not a compile error, and rustc does not
/// make it one: `write_bytes` is a raw write, so an oversized count is undefined
/// behaviour the type system never sees. Both compilers accept it and neither
/// checks it, which is the only matching claim available at this point —
/// rustc's own check for a length is in `const` evaluation (E0080, "attempting
/// to access 8 bytes, but got alloc2 which is only 4 bytes from the end of the
/// allocation"), and this build does not evaluate a `const` block's statements
/// at all, so it refuses that program earlier and for an unrelated reason.
///
/// The program is built and never run: the write past the end is the undefined
/// behaviour, not a result either compiler promises.
#[test]
fn an_oversized_length_is_accepted_and_unchecked_by_both() {
    let source = r#"
use core::ptr;

fn main() {
    let mut buf = [0u8; 4];
    unsafe { ptr::write_bytes(buf.as_mut_ptr(), 0u8, 8) };
    println!("{}", buf[0]);
}
"#;
    let (ours, _) = build(&bustc(), source, "oversized");
    let (theirs, _) = build(Path::new("rustc"), source, "oversized");
    assert!(
        theirs.status.success(),
        "rustc refused the program this test claims it accepts:\n{}",
        String::from_utf8_lossy(&theirs.stderr)
    );
    assert!(
        ours.status.success(),
        "this build refused a program rustc accepts:\n{}",
        String::from_utf8_lossy(&ours.stderr)
    );
}

/// The two calls rustc refuses, refused with rustc's own code.
#[test]
fn a_const_destination_and_a_non_byte_fill_are_refused() {
    let const_destination = r#"
use core::ptr;

fn main() {
    let mut x = 7u32;
    let p: *const u32 = &x;
    unsafe { ptr::write_bytes(p, 0u8, 1) };
}
"#;
    for compiler in [Path::new("rustc"), bustc().as_path()] {
        let stderr = refused(compiler, const_destination, "const-dst");
        assert!(stderr.contains("E0308"), "expected E0308 from {}:\n{stderr}", compiler.display());
    }

    let word_fill = r#"
use core::ptr;

fn main() {
    let mut x = 7u32;
    unsafe { ptr::write_bytes(&mut x as *mut u32, 0u32, 1) };
}
"#;
    for compiler in [Path::new("rustc"), bustc().as_path()] {
        let stderr = refused(compiler, word_fill, "word-fill");
        assert!(stderr.contains("E0308"), "expected E0308 from {}:\n{stderr}", compiler.display());
    }

    let no_unsafe = r#"
use core::ptr;

fn main() {
    let mut buf = [0u8; 4];
    ptr::write_bytes(buf.as_mut_ptr(), 0u8, 4);
}
"#;
    for compiler in [Path::new("rustc"), bustc().as_path()] {
        let stderr = refused(compiler, no_unsafe, "no-unsafe");
        assert!(stderr.contains("E0133"), "expected E0133 from {}:\n{stderr}", compiler.display());
    }
}
