// kind = "error"
// code = "E0603"
//
// A tuple struct whose field is private has a private constructor: `E0603`,
// reported for the constructor rather than for the field it would write.
// ---
mod a;

fn main() {
    let p = a::P(1);
    println!("x");
}
