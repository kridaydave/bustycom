// kind = "pass"
// stdout = "true 7\n"
// exit = 0
//
// The prelude's conversion and comparison rows for the primitives, which no crate
// writes and the floor does not spell: `u32: From<u8>` is rustc's lossless
// integer conversion, `u32: Into<u64>` is that same impl read backwards, and
// `u32: PartialOrd` is the comparison every scalar has. A bound naming one of them
// is asked at the instantiation that settles it, and until these rows were
// answered every such bound failed for a primitive that rustc converts in its
// sleep.
//
// The rule is rustc's own — an integer converts when every value of the source
// fits in the destination, `bool` converts to every number, `f32` widens to
// `f64` — rather than a table of pairs, because a hand-written matrix that answers
// four types and not the fifth is a bound that type-checks in a test and not in a
// crate. `from_narrowing_refused` is the other side of the same rule.
// ---
fn wider<T: From<u8> + Into<u64> + PartialOrd>(x: T) -> bool {
    x > T::from(1u8)
}

fn main() {
    println!("{} {}", wider(4u32), u64::from(7u8));
}
