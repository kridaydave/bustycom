// kind = "error"
// code = "E0527"
//
// A slice pattern naming three elements against an array of two: the length is
// the array's type, so rustc answers before any code exists, with its own code.
// ---
fn main() {
    let a = [1i64, 2];
    let [x, y, z] = a;
    println!("{x} {y} {z}");
}
