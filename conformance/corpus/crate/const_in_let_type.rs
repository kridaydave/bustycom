// kind = "error"
// code = "E0573"
//
// The same constant where a type belongs, reached through the other resolution
// seam: a `let` annotation is checked in the body rather than in the signature
// a parameter type is registered from, so a case that pins only the parameter
// form leaves the annotation form free to answer the wrong code.
// ---
const C: u8 = 1;

fn main() {
    let x: C = 0;
    println!("{}", x);
}
