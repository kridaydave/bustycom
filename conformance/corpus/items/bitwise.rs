// kind = "pass"
// stdout = "4\n7\n7\n24\n1\n"
// exit = 0
// ---
// The bit operators, including a shift whose count is a different width than the
// value it shifts: `u8 << u32` is ordinary Rust, and the count is converted to the
// value's own width on the way in.
fn main() {
    let a: u8 = 6;
    let b: u8 = 5;
    println!("{}", a & b);
    println!("{}", a | b);
    println!("{}", a ^ 1);
    println!("{}", a << 2u32);
    println!("{}", b >> 2);
}
