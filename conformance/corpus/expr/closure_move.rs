// kind = "pass"
// stdout = "10\n8\n"
// exit = 0
//
// `move` takes the value into the environment instead of borrowing it: the
// struct is owned by the closure, and a call through an `FnOnce` bound consumes
// it.
// ---
struct Pair {
    left: i64,
    right: i64,
}

fn call_once<F: FnOnce(i64) -> i64>(f: F, x: i64) -> i64 {
    f(x)
}

fn main() {
    let pair = Pair { left: 4, right: 5 };
    let sum = move |x: i64| x + pair.left + pair.right;
    println!("{}", call_once(sum, 1));
    let n = 7;
    let add = move |x: i64| x + n;
    println!("{}", add(1));
}
