// kind = "error"
// code = "E0308"
//
// The same expectation on a callee that answers a number where a `bool` is
// wanted (1 + 256). `u8` above is a narrowing the compiler could invent a cast
// for; `bool` cannot be one, so this row says the expectation is compared at all.
// ---
struct Table {
    run: fn(i64) -> i64,
}

fn big(x: i64) -> i64 {
    x + 256
}

fn main() {
    let t = Table { run: big };
    let flag: bool = (t.run)(1);
    println!("{}", flag);
}
