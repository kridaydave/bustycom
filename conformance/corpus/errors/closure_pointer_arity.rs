// kind = "error"
// code = "E0061"
//
// A call through a function pointer is an ordinary function call, and its arity
// error is rustc's `E0061` — not the `E0057` a closure's call reports.
// ---
fn add_one(x: i64) -> i64 {
    x + 1
}

fn main() {
    let p: fn(i64) -> i64 = add_one;
    println!("{}", p(1, 2));
}
