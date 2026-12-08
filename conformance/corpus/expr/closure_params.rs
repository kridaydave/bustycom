// kind = "pass"
// stdout = "12\n42\n41\n9\n0\n"
// exit = 0
//
// A closure's parameters are its own signature: two of them, with the return type
// inferred from the body and a local binding inside it.
// ---
fn combine<F: Fn(i64, i64) -> i64>(f: F) -> i64 {
    f(6, 7)
}

fn main() {
    let product = |a: i64, b: i64| a * b;
    println!("{}", product(3, 4));
    println!("{}", combine(product));
    let scaled = |n: i64| {
        let doubled = n * 2;
        doubled + 1
    };
    println!("{}", scaled(20));
    let pick = |a: i64, b: bool| {
        if b {
            a
        } else {
            a * 0
        }
    };
    println!("{}", pick(9, true));
    println!("{}", pick(9, false));
}
