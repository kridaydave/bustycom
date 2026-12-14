// kind = "error"
// code = "E0277"
//
// A tuple answers a comparison bound only when every element does: `f64` is
// `PartialOrd` and not `Ord`, so `(f64,): Ord` does not hold and rustc refuses the
// instantiation with `E0277`. The elementwise answer must be able to say no — a
// bound arm that answered `true` for any tuple would compile this program and run
// it, which is the wrong-accept half of the same change that lets `(u8, u8): Ord`
// hold.
//
// Rustc names the element it could not satisfy (`f64: Ord`); this build names the
// tuple, and the code is what a build system reads.
// ---
fn pick<T: Ord>(a: T, b: T) -> T {
    if a < b {
        a
    } else {
        b
    }
}

fn main() {
    let m = pick((1.5f64,), (2.5f64,));
    println!("{}", m.0);
}
