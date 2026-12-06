// Unary minus on an unsigned type: rustc's E0600.
fn main() {
    let x: u8 = 1;
    println!("{}", -x);
}
