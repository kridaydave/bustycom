// A reference type in a signature: this build has no borrows to check.
fn peek(value: &i64) -> i64 {
    value
}

fn main() {
    let x = 1;
    println!("{}", peek(&x));
}
