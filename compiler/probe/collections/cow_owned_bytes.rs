// A byte `Cow` cannot be built owned: `Cow::Owned` resolves its payload as `String`
// whatever the annotation says. rustc prints `true / true / 2 / 2`; this build refuses
// the last line:
//
//   error[E0308]: mismatched types: expected `String`, found `Vec<u8>`
//
// The pre-bound `buffer` is what isolates it: the `Vec<u8>` is made one statement earlier,
// `Vec::from(&[u8])` on its own is green (`2` below), and `Cow::Owned(buffer)` still refuses
// with the same sentence — so the fault is the variant's payload type, not the argument's
// spelling and not `Vec::from`'s inference. `Cow<str>`'s owned half is the mirror and works,
// which is why this reads as one payload type chosen once rather than a missing `Cow`
// surface.
//
// #1239 added the byte `Cow`'s comparisons and its case builds every one of them with
// `Cow::Borrowed` — eight sites, all borrowed — so a table of what a byte `Cow` supports
// reads as whole when only its borrowed half has been exercised.
use std::borrow::Cow;

fn main() {
    let source: &[u8] = b"ab";

    let borrowed: Cow<[u8]> = Cow::Borrowed(source);
    println!("{}", borrowed == source);

    let text: Cow<str> = Cow::Owned(String::from("xy"));
    println!("{}", text == "xy");

    let buffer: Vec<u8> = Vec::from(source);
    println!("{}", buffer.len());

    let owned: Cow<[u8]> = Cow::Owned(buffer);
    println!("{}", owned == source);
}
