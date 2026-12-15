// kind = "pass"
// stdout = "7\n7\n0\n"
// exit = 0
//
// `Cell::take` is `replace(T::default())`, which is rustc's body: the value read
// out, the default written back, the old value returned. It was refused by name
// until this build had a `Default` to call — the declaration named an intrinsic no
// backend emitted, the honest refusal for a body that could not be written. The
// header is at this path because a corpus case is compared as a path: a promotion
// is the same file changing its verdict.
//
// The third line is what makes the case a test of `take` and not of `get`: a
// refusal answered with the old value twice would still print `7` twice, and only
// the read after the take can see that the default was written back.
// ---
use std::cell::Cell;

fn main() {
    let c = Cell::new(7u8);
    println!("{}", c.get());
    println!("{}", c.take());
    println!("{}", c.get());
}
