// kind = "pass"
// stdout = "[97, 98] 2\n0 false\ntrue false false\n"
// exit = 0
//
// The two surfaces a `-> &[T]` return unblocked, and the ordering they feed.
//
// `std::borrow::Borrow` for a byte vector: `Vec<u8>`'s `borrow` answers the buffer as
// the `&[u8]` it is — rustc's `impl<T> Borrow<[T]> for Vec<T>`, written for the byte
// element — so a map key that stores a vector can be read as a slice. The empty
// vector's view has length zero, and the two views compare equal or not by their
// bytes.
//
// `std::os::unix::ffi::OsStrExt::as_bytes`: an `OsStr` named as the bytes it is, and
// the view printed with `{:?}` (rustc has no `Display` for `&[u8]` either) and
// measured. `before` compares two OS strings the way `clap_lex` orders its arguments,
// by the bytes of each — which is the ordering case one line up, over views taken from
// a receiver rather than from a field.
//
// `OsStringExt`, `std::os::windows`, and a `&OsStr` parameter sourcing a `&[u8]`
// return (`fn first(s: &OsStr) -> &[u8]`) are not here: the first two need types this
// build does not have, and the third names a source the return-sourcing rule does not
// accept, so it is refused where it is written.
// ---
use std::borrow::Borrow;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;

fn bytes_of(view: &[u8]) -> usize {
    view.len()
}

fn before(first: &OsStr, second: &OsStr) -> bool {
    first.as_bytes() < second.as_bytes()
}

fn main() {
    let mut entry: Vec<u8> = Vec::new();
    entry.push(97);
    entry.push(98);
    let view: &[u8] = entry.borrow();
    println!("{:?} {}", view, bytes_of(view));
    let empty: Vec<u8> = Vec::new();
    let nothing: &[u8] = empty.borrow();
    println!("{} {}", nothing.len(), view == nothing);
    let early = OsString::from("alpha");
    let later = OsString::from("alphabet");
    println!("{} {} {}", before(&early, &later), before(&later, &early), before(&early, &early));
}
