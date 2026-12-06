// Everything the language core has, in one program: parameters, returns, typed
// and inferred locals, integer and float arithmetic, comparison, calls,
// recursion, `if`/`else`, `while`, `loop`, and early `return`.
fn gcd(a: i64, b: i64) -> i64 {
    let mut x = a;
    let mut y = b;
    while y != 0 {
        let next = x % y;
        x = y;
        y = next;
    }
    x
}

fn collatz_steps(start: i64) -> i64 {
    let mut n = start;
    let mut steps = 0;
    loop {
        if n == 1 {
            break;
        }
        if n % 2 == 0 {
            n = n / 2;
        } else {
            n = 3 * n + 1;
        }
        steps = steps + 1;
    }
    steps
}

fn fib(n: i64) -> i64 {
    if n < 2 {
        return n;
    }
    fib(n - 1) + fib(n - 2)
}

fn mean_is_above(values: i64, total: i64) -> bool {
    let mean = total / values;
    mean > 10
}

fn main() {
    println!("gcd(48, 18) = {}", gcd(48, 18));
    println!("gcd(1071, 462) = {}", gcd(1071, 462));
    println!("collatz(27) = {}", collatz_steps(27));
    println!("fib(15) = {}", fib(15));
    let mut total = 0;
    let mut i = 1;
    while i <= 10 {
        total = total + fib(i);
        i = i + 1;
    }
    println!("sum of fib(1..10) = {}", total);
    if mean_is_above(10, total) {
        println!("mean above 10");
    } else {
        println!("mean at or below 10");
    }
    let ratio: f64 = 1.0 / 4.0;
    if ratio * 4.0 == 1.0 {
        println!("float identity holds");
    }
}
