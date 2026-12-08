// kind = "error"
// code = "E0308"
//
// A closure that captures its environment is two words, and a function pointer is
// one: rustc refuses the coercion.
// ---
fn main() {
    let n = 1;
    let f: fn(i64) -> i64 = |x: i64| x + n;
    println!("{}", f(1));
}
