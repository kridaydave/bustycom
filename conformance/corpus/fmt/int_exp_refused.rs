// kind = "refuse"
// code = "BUSTY002"
// stdout = "7e0\n7E0\n"
// exit = 0
//
// `{:e}`/`{:E}` on an integer: rustc implements `LowerExp` for every integer and
// prints `7e0`, and this build's integer leaf has no exponent form. The shape is
// refused by name rather than printed as a plain decimal — `7` where rustc says
// `7e0` is a wrong value, and this case exists because it was printed that way
// for the length of one review (BUST-246's battery found all 560 of them).
// ---
fn main() {
    println!("{:e}", 7i64);
    println!("{:E}", 7u8);
}
