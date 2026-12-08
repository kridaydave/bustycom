// kind = "pass"
// stdout = "6\n6\n10\n10\n13\n"
// exit = 0
//
// A closure, a closure literal, a function item and a function pointer all
// satisfy `F: Fn(i64) -> i64`: the bound is checked against the instantiation the
// call site names.
// ---
fn apply<F: Fn(i64) -> i64>(f: F, x: i64) -> i64 {
    f(x)
}

fn add_one(x: i64) -> i64 {
    x + 1
}

fn main() {
    let triple = |x: i64| x * 3;
    println!("{}", apply(triple, 2));
    println!("{}", apply(|x: i64| x - 4, 10));
    println!("{}", apply(add_one, 9));
    let pointer: fn(i64) -> i64 = add_one;
    println!("{}", apply(pointer, 9));
    let n = 5;
    let offset = |x: i64| x + n;
    println!("{}", apply(offset, 1) + apply(offset, 2));
}
