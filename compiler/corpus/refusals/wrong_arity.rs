// A call with the wrong number of arguments: rustc's E0061.
fn scale(value: i64) -> i64 {
    value * 2
}

fn main() {
    println!("{}", scale(1, 2));
}
