// kind = "pass"
// stdout = "11 15\n"
// exit = 0
//
// a closure parameter is a binding a transcriber writes, so it is renamed per
// expansion exactly as a `let` is: the call site's `x` and the closure's `x` stay
// apart, in a statement position and as the arm's whole value
// ---
macro_rules! add_to {
    ($e:expr) => {{ let f = |x: i64| x + $e; f(1) }};
}
macro_rules! make {
    ($e:expr) => { |x: i64| x + $e };
}
fn main() {
    let x = 10;
    let f = make!(x);
    println!("{} {}", add_to!(x), f(5));
}
