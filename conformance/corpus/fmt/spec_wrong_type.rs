// kind = "error"
// code = "E0277"
//
// A spec's type character names a formatting trait, and the value's type has to
// implement it: `{:x}` of an `f64` is rustc's `the trait bound `f64: LowerHex` is
// not satisfied`. A parser cannot answer this — it does not know the type — so the
// checker does, and the diagnosis is rustc's rather than "a format spec is not
// implemented".
// ---
fn main() {
    println!("{:x}", 1.5f64);
}
