// kind = "pass"
// stdout = "false true false true\n"
// exit = 0
//
// The shape `csv-core`'s `is_non_numeric` writes, and its last wall: bytes
// validated as text, the `&str` borrowed from a *parameter* rather than a
// literal, and `parse::<f64>()` reached through a turbofish in boolean position.
// Nothing here is `'static`, which is the point — a parse that only reads a
// literal would compile this and answer `false` for `abc`.
//
// Expected text was taken from rustc 1.99.0 running the same program.
// ---
use std::str;

fn is_non_numeric(input: &[u8]) -> bool {
    let s = match str::from_utf8(input) {
        Err(_) => return true,
        Ok(s) => s,
    };
    s.parse::<f64>().is_err() && s.parse::<i128>().is_err()
}

fn main() {
    println!("{} {} {} {}", is_non_numeric(b"1.5"), is_non_numeric(b"abc"), is_non_numeric(b"-2e10"), is_non_numeric(b"0x1"));
}
