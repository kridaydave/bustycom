// kind = "error"
// code = "E0308"
//
// The expected type reaches a call through a value. The callee answers `i64`
// (1 + 300), and binding that to a `u8` is rustc's mismatch — an arm that returns
// its own value without comparing the surrounding expectation accepts the program
// and prints 301.
// ---
struct Table {
    run: fn(i64) -> i64,
}

fn big(x: i64) -> i64 {
    x + 300
}

fn main() {
    let t = Table { run: big };
    let small: u8 = (t.run)(1);
    println!("{}", small);
}
