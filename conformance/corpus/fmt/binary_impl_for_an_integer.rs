// kind = "pass"
// stdout = "10000000\n101\n0\n"
// exit = 0
//
// `Binary::fmt(&i8, f)` and `Binary::fmt(&u8, f)` called by name from a `Display`
// body: `-128i8` is its eight-bit two's complement (`10000000`, not a sign extension
// to sixty-four bits), `5u8` is `101`, and `0u8` is one `0` rather than no digits.
//
// Before this, `impl fmt::Binary for …` was refused with "`fmt` ships as a module
// and `Binary` is not built in it yet" and the trait's path was `E0405`.
// ---
use std::fmt;

struct Radix<T>(T);

impl fmt::Display for Radix<i8> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Binary::fmt(&self.0, f)
    }
}

impl fmt::Display for Radix<u8> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Binary::fmt(&self.0, f)
    }
}

fn main() {
    println!("{}", Radix(-128i8));
    println!("{}", Radix(5u8));
    println!("{}", Radix(0u8));
}
