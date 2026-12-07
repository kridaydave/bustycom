// Early `return` from the middle of a function, from an `if` whose other arm is
// a value, and from inside a loop.
fn first_divisor(n: i64) -> i64 {
    let mut candidate: i64 = 2;
    while candidate < n {
        if n % candidate == 0 {
            return candidate;
        }
        candidate = candidate + 1;
    }
    n
}

fn clamp(n: i64) -> i64 {
    if n < 0 {
        return 0;
    }
    if n > 100 {
        return 100;
    }
    n
}

fn withdraw(balance: i64, amount: i64) -> i64 {
    if amount > balance {
        return -1;
    }
    balance - amount
}

fn main() {
    println!("{} {} {}", first_divisor(7), first_divisor(100), first_divisor(91));
    println!("{} {} {}", clamp(-5), clamp(50), clamp(500));
    println!("{} {}", withdraw(100, 30), withdraw(10, 30));
}
