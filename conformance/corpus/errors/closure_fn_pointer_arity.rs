// kind = "error"
// code = "E0593"
//
// A closure handed a `fn` pointer of a different arity is rustc's E0593, worded
// the way rustc words it — not the E0308 a plain type mismatch reports.
// ---
fn main() {
    let f: fn(i32) -> i32 = |x: i32, y: i32| x + y;
    println!("{}", f(1));
}
