// Parameters of several types, calls between items in both source orders, and
// arguments that are themselves calls.
fn scale(value: i64, factor: i64) -> i64 {
    value * factor
}

fn mix(a: i32, b: u8, c: bool) -> i32 {
    if c && b > 100 {
        return a + 100;
    }
    a - 1
}

fn main() {
    println!("{}", scale(6, 7));
    println!("{}", mix(1, 200, true));
    println!("{}", mix(1, 200, false));
    println!("{}", scale(scale(2, 3), 4));
    println!("{}", forward(10));
}

fn forward(n: i64) -> i64 {
    scale(n, 2) + 1
}
