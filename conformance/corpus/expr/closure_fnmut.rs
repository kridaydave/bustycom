// kind = "pass"
// stdout = "12\n8\n2\n6\n6\n"
// exit = 0
//
// `F: FnMut(i64) -> i64` is called through a mutable borrow of the parameter, so
// the closure's writes reach the variable it captured.
// ---
fn each<F: FnMut(i64) -> i64>(mut f: F, n: i64) -> i64 {
    f(n) + f(n)
}

fn main() {
    let mut total = 0;
    let mut add = |x: i64| {
        total = total + x;
        total
    };
    println!("{}", each(add, 4));
    println!("{}", total);
    let mut running = 0;
    let mut tally = |x: i64| {
        running = running + x * 2;
        running
    };
    println!("{}", tally(1));
    println!("{}", tally(2));
    println!("{}", running);
}
