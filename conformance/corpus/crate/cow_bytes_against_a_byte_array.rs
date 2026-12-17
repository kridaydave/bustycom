// kind = "pass"
// stdout = "false true\nfalse true\n"
// exit = 0
// ---
// A `Cow<[u8]>` compared with a `Cow` built from a byte **array**
// (`Cow::Borrowed(b"h")`), in both orders and with `!=`. rustc compares the bytes
// each half views; this build read the value side through its own path, where a
// `Cow` of an array had no row, and refused it as its own gap. The comparison now
// borrows the place side — so the answers are rustc's, including the row that must
// be `false`.
use std::borrow::Cow;

fn main() {
    let c: Cow<[u8]> = Cow::Borrowed(b"hi");
    println!("{} {}", c == Cow::Borrowed(b"h"), c == Cow::Borrowed(b"hi"));
    println!("{} {}", Cow::Borrowed(b"h") == c, c != Cow::Borrowed(b"ho"));
}
