// kind = "pass"
// stdout = "6\n"
// exit = 0
// ---
// A repeat at the bound a *written* length is held to, 65535 elements: an array
// this build lays out, cheap because the element is a byte. A repeat's own count
// runs to 1048576 (see `large_byte_repeat.rs`); past that, one more element is a
// refusal (see the corpus's `array_too_long_by_one`).
fn main() {
    let a = [3i8; 65535];
    println!("{}", a[0] + a[65534]);
}
