// kind = "error"
// code = "E0790"
//
// A `push` into a vector nothing ever annotates settles the vector's element — and the
// binding — on nothing: rustc refuses the call with `E0790`, and so does this build.
//
// The pair to `expr/default_settled_by_a_push`: a container's element is a settling use
// only where something names that element, and here nothing does. A rule that reads any
// `push` as a settlement compiles this program and prints `1`, on a program rustc never
// accepts.
// ---
fn main() {
    let x = Default::default();
    let mut v = Vec::new();
    v.push(x);
    println!("{}", v.len());
}
