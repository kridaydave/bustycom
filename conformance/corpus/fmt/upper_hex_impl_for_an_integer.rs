// kind = "pass"
// stdout = "FFFFFFFFFFFFFFFF\nBEEF\n"
// exit = 0
//
// `UpperHex::fmt(&u64, f)` called by name from a `Display` body: the digits past
// nine are `A`-`F` and not `a`-`f`, and `u64::MAX` is sixteen of them, so the digit
// buffer has to hold a width's whole magnitude rather than a byte's.
//
// Before this, `impl fmt::UpperHex for …` was refused with "`fmt` ships as a module
// and `UpperHex` is not built in it yet" and the trait's path was `E0405`.
// ---
use std::fmt;

struct Radix<T>(T);

impl fmt::Display for Radix<u64> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::UpperHex::fmt(&self.0, f)
    }
}

fn main() {
    println!("{}", Radix(18446744073709551615u64));
    println!("{}", Radix(48879u64));
}
