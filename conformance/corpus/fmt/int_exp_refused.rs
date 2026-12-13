// kind = "pass"
// stdout = "7e0\n7E0\n"
// exit = 0
//
// `{:e}`/`{:E}` on an integer: rustc implements `LowerExp` for every integer width
// and prints the digits in exponent form, and this build now lays the same bytes —
// the runtime's integer leaf carries the exponent, the shortest mantissa and the
// half-to-even rounding rustc's own `exp` routine uses. The case kept its path from
// the refusal it used to be, because a corpus case is compared as a path.
// ---
fn main() {
    println!("{:e}", 7i64);
    println!("{:E}", 7u8);
}
