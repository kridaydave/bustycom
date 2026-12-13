// kind = "pass"
// stdout = "7.000000000000000000000e0\n7.0000000000000000000000e0\n7.0000000000000000000000000000000000000000e0\n"
// exit = 0
//
// A precision on an integer's exponent form, at the boundary the digit buffer used
// to end at. `{:.21e}` was the last precision that printed, `{:.22e}` aborted with
// `*** buffer overflow detected ***` and `{:.40e}` printed
// `7.00000000000000000000000000000007.0000000e0` from a smashed frame — one buffer
// sized by a constant while the format named the count. rustc reads a precision up
// to `u16::MAX` and prints every digit of it, so the body is now sized from the
// spec; these three lines are the boundary, the crash and the wrong value, all of
// them rustc's own bytes.
// ---
fn main() {
    println!("{:.21e}", 7);
    println!("{:.22e}", 7);
    println!("{:.40e}", 7);
}
