// kind = "error"
// code = "E0277"
//
// A marker bound is an obligation of the call: `g` promises to copy its
// argument, and a `String` owns a heap buffer, so rustc refuses the call
// rather than compiling a program whose bound nothing checked.
// ---
fn g<T: Copy>(x: T) -> T {
    x
}

fn main() {
    let s = String::from("hi");
    let t = g(s);
    println!("{}", t.len());
}
