// kind = "pass"
// stdout = "3\nhé\ntrue\n"
// exit = 0
//
// `std::os::unix::ffi::OsStringExt::from_vec`, and the `std::os` module tree it
// hangs off (`std::os`, `std::os::unix`, `std::os::unix::ffi`). The wall was serde's
// `use` at `src/core/de/impls.rs:1913` — `std::os` shipped as a module with no items
// below it, so the path could not be walked at all.
//
// **The divergence is what the bytes may be, and it is this build's `OsString`.**
// rustc's is a byte buffer that need not hold UTF-8, so its `from_vec` keeps any
// vector; this build's is a `String` (see `std::ffi`), so `from_vec` keeps the
// vectors that are UTF-8 — identically to rustc, byte for byte, and `3` is the
// length of `hé`'s three bytes not its two `char`s — and stops on the ones that are
// not rather than replacing them with text of its own. That boundary is the one
// `OsStr::to_str` already sits on: it always answers `Some` here because nothing a
// `String` cannot hold can be built.
//
// `compiler/corpus/README.md` names this beside the other divergences.
// ---
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;

fn main() {
    let mut v: Vec<u8> = Vec::new();
    v.push(b'h');
    v.push(0xC3);
    v.push(0xA9);
    let text = OsString::from_vec(v);
    println!("{}", text.len());
    println!("{}", text.to_str().unwrap());
    let empty: Vec<u8> = Vec::new();
    let none = OsString::from_vec(empty);
    println!("{}", none.is_empty());
}
