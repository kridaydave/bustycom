// Code that cannot run is not analysed for an overflow or a zero divisor, which
// is where rustc's own lints stop: a branch behind a guard that folds away, and
// a statement after a `return`, build and run in both compilers.
fn guarded() -> i64 {
    let divisor = 0;
    if divisor != 0 {
        return 10 / divisor;
    }
    42
}

fn after_return() -> i64 {
    return 7;
    let a: i8 = 100;
    let b: i8 = 100;
    let sum = a + b;
    println!("{}", sum);
}

fn main() {
    println!("{}", guarded());
    println!("{}", after_return());
    if false {
        let a: i8 = 100;
        let b: i8 = 100;
        println!("{}", a + b);
    }
    let mut walked = 0;
    while false {
        walked = walked + 1;
    }
    println!("{}", walked);
}
