// kind = "pass"
// stdout = "4\n0\n5\n-1\n5\n5\n"
// exit = 0
// ---
// `Option::unwrap_or(default)`: the payload where there is one, the default
// otherwise. A default that is itself an `unwrap_or` call is a plain value by
// the time the outer call reads it, whichever of the two is empty.
fn half(n: i64) -> Option<i64> {
    if n % 2 == 0 { Some(n / 2) } else { None }
}

fn main() {
    println!("{}", half(8).unwrap_or(0));
    println!("{}", half(7).unwrap_or(0));
    let some: Option<i64> = Some(5);
    let none: Option<i64> = None;
    println!("{}", some.unwrap_or(0));
    println!("{}", none.unwrap_or(-1));
    println!("{}", none.unwrap_or(some.unwrap_or(3)));
    println!("{}", some.unwrap_or(none.unwrap_or(42)));
}
