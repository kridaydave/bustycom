// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// `core::cmp::Reverse` is built now: a transparent newtype whose ordering is the
// **opposite** of its payload's. It was a `refuse` case — "an item this build has
// not built, in a module it does ship" — and the item exists, so the claim moves
// with it. The inversion itself is pinned by `items/cmp_reverse_order`, because a
// derived order would compile and compare forwards.
// ---
use core::cmp::Reverse;

fn main() {
    let wrapped = Reverse(1i32);
    println!("{}", wrapped.0);
}
