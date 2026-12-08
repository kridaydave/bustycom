// kind = "error"
// code = "E0528"
//
// A rest makes the length test "at least N", and an array smaller than N is
// rustc's own code for that shape — `E0528`, one number on from the exact test's
// `E0527`. This build answered `E0527` for both until round four; the two are
// different errors and a program that reads the code should get the one rustc
// gives.
// ---
fn main() {
    let a = [1i64, 2];
    let [x, y, z, ..] = a;
    println!("{x} {y} {z}");
}
