// kind = "pass"
// stdout = "6\n"
// exit = 0
// ---
// The largest array this build lays out, at 65535 elements: the length on the
// accepted side of the bound, and cheap because the element is a byte. One more
// element is a refusal (see the corpus's `array_too_long_by_one`).
fn main() {
    let a = [3i8; 65535];
    println!("{}", a[0] + a[65534]);
}
