// Mutual recursion between two items, and a call graph that is not a line: each
// signature is registered before either body is checked.
fn is_even(n: i64) -> bool {
    if n == 0 {
        return true;
    }
    is_odd(n - 1)
}

fn is_odd(n: i64) -> bool {
    if n == 0 {
        return false;
    }
    is_even(n - 1)
}

fn ping(n: i64) -> i64 {
    if n <= 0 {
        return 0;
    }
    pong(n - 1) + 1
}

fn pong(n: i64) -> i64 {
    if n <= 0 {
        return 0;
    }
    ping(n - 2) + 1
}

fn main() {
    println!("{} {} {} {}", is_even(10), is_even(7), is_odd(7), is_odd(10));
    println!("{} {}", ping(10), pong(10));
}
