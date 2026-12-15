// kind = "pass"
// stdout = "first\nsecond\nthird\n123\nreceiver\narg\n1 4\n"
// exit = 0
//
// A call's operands are evaluated in the order they are written: the callee's
// arguments left to right, and a method call's receiver before any of its
// arguments. Every operand here prints, and `mix` packs its three arguments into
// the digits of its answer, so swapping two of them changes both the line order
// and the number. `make().push(..)` is the receiver case: the temporary is built
// before the argument is, the other order prints `arg` first.
// ---
fn note(tag: &'static str, n: i64) -> i64 {
    println!("{}", tag);
    n
}

fn mix(a: i64, b: i64, c: i64) -> i64 {
    a * 100 + b * 10 + c
}

fn make() -> Vec<i64> {
    println!("receiver");
    Vec::new()
}

fn main() {
    let packed = mix(note("first", 1), note("second", 2), note("third", 3));
    println!("{}", packed);
    let mut v = make();
    v.push(note("arg", 4));
    println!("{} {}", v.len(), v[0]);
}
