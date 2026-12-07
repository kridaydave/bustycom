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

fn main() {
    println!("gcd(48, 18) = {}", gcd(48, 18));
    println!("collatz(27) = {}", collatz_steps(27));
    println!("fib(15) = {}", fib(15));
    let ratio: f64 = 1.0 / 4.0;
    if ratio * 4.0 == 1.0 {
        println!("float identity holds");
    }
}
