// kind = "pass"
// stdout = "42\n2\n0\n7\n"
// exit = 0
//
// A closure that captures nothing has an empty environment, so it is the same
// shape as a function pointer and coerces into one.
// ---
fn run(f: fn(i64) -> i64, x: i64) -> i64 {
    f(x)
}

fn main() {
    let times_two: fn(i64) -> i64 = |x| x * 2;
    println!("{}", times_two(21));
    println!("{}", run(|x| x + 1, 1));
    let zero = move |x: i64| x * 0;
    println!("{}", run(zero, 5));
    let stored = |x: i64| x - 3;
    println!("{}", stored(10));
}
