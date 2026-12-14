// kind = "error"
// code = "E0382"
//
// A comparison borrows its operands, so `a < b` on a by-value type parameter is
// not a read that moves `a`. That must not become a licence to compare what was
// already moved: the `let` above gives the parameter's value away, and the
// comparison below is rustc's `E0382` against it. This is the red arm of the
// rule that lets `core::cmp::min`'s own body compile — the occurrences a
// comparison counts go back afterwards, and the ones it inherits stay.
//
// Rustc words it `borrow of moved value` and this build `use of moved value`;
// the code is the same, and the code is what a build system reads.
// ---
fn least<T: Ord>(a: T, b: T) -> T {
    let first = a;
    let _ = a < b;
    first
}

fn main() {
    println!("{}", least(1u8, 2u8));
}
