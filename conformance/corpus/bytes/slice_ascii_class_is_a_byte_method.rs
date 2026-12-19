// kind = "error"
// code = "E0599"
//
// The ASCII classes are declared on the integer and not on the slice: rustc has
// `[u8]::is_ascii` and no `[u8]::is_ascii_digit`, so the family's other ten names
// stay `E0599` on a byte slice. This is the control for the arm that answers them
// on a `u8` — an arm keyed on the name alone would compile this and print a `true`
// rustc never answers.
// ---
fn main() {
    println!("{}", b"09".is_ascii_digit());
}
