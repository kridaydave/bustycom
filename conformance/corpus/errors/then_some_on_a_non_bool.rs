// kind = "error"
// code = "E0599"
// ---
//
// `then_some` is a `bool`'s own method: `impl bool { pub fn then_some<T>(self, t:
// T) -> Option<T> }`. It is not a name every receiver has, so a call on an integer
// is `E0599 no method named then_some found for {integer}` in rustc, and this build
// answers the same sentence.
//
// The case that fails if the `then_some` arm reads the argument before it asks what
// the receiver is: a lookup that built the `Option` from the argument alone would
// accept this program and print `Some(1)`.
// ---
fn main() {
    let n = 5;
    let v = n.then_some(1);
    println!("{:?}", v);
}
