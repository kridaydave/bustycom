// kind = "error"
// code = "E0057"
//
// A call through a closure value takes exactly the closure's parameters.
// ---
fn main() {
    let f = |x: i64| x + 1;
    println!("{}", f(1, 2));
}
