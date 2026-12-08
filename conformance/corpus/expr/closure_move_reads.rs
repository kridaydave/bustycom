// kind = "pass"
// stdout = "5\n4\n5\n"
// exit = 0
//
// A `move` closure that only reads is `Fn`: its environment is its own copy, and a
// call borrows that copy rather than consuming it.
// ---
struct Pair {
    left: i64,
    right: i64,
}

fn apply<F: Fn(i64) -> i64>(f: F, x: i64) -> i64 {
    f(x)
}

fn main() {
    let pair = Pair { left: 4, right: 5 };
    let sum = move |x: i64| x + pair.left;
    println!("{}", apply(sum, 1));
    let other = Pair { left: 1, right: 2 };
    let again = move |x: i64| x + other.left + other.right;
    println!("{}", again(1));
    println!("{}", again(2));
}
