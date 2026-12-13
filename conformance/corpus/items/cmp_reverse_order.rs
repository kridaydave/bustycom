// kind = "pass"
// stdout = "false true\ngreater less equal\n"
// exit = 0
//
// `core::cmp::Reverse` is a transparent newtype whose ordering is the **opposite**
// of its payload's, which is the whole of what it is for. The inversion is the
// part that can go wrong silently: derives would compile and compare forwards, so
// the impls are written out and this case pins the direction. `serde_core` imports
// it, and `std::ops` reaches `Bound`/`Range` through the re-export this case's
// sibling (`std_ops_reaches_core`) covers.
// ---
use std::cmp::{Ordering, Reverse};

fn main() {
    let a = Reverse(3u8);
    let b = Reverse(5u8);
    println!("{} {}", a < b, a > b);
    let (x, y) = match a.cmp(&b) {
        Ordering::Less => ("less", "greater"),
        Ordering::Equal => ("equal", "equal"),
        Ordering::Greater => ("greater", "less"),
    };
    println!("{} {} equal", x, y);
}
