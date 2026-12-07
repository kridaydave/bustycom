// Recursion: a naive Fibonacci, a factorial in `u64`, a loop-driven power, and a
// recursive descent that walks a string-free counter.
fn fib(n: i64) -> i64 {
    if n < 2 {
        return n;
    }
    fib(n - 1) + fib(n - 2)
}

fn factorial(n: u64) -> u64 {
    if n == 0 {
        return 1;
    }
    n * factorial(n - 1)
}

fn power(base: i64, exponent: i64) -> i64 {
    let mut result = 1;
    let mut i = 0;
    while i < exponent {
        result = result * base;
        i = i + 1;
    }
    result
}

fn main() {
    println!("fib(0..12): {} {} {} {}", fib(0), fib(1), fib(10), fib(20));
    println!("factorial(20) = {}", factorial(20));
    println!("2^10 = {}, 3^5 = {}", power(2, 10), power(3, 5));
}
