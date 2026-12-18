// kind = "pass"
// stdout = "ff\n0\n80\n"
// exit = 0
//
// `LowerHex::fmt(&u32, f)` and `LowerHex::fmt(&i8, f)` called by name from a
// `Display` body. `255u32` is `ff`; `0u32` is one `0` (no digit loop runs, and an
// empty write is not what rustc prints); `-128i8` is `80`, the two's complement at
// eight bits rather than the sixteen `f`s a `u64` cast would give.
//
// Before this, `impl fmt::LowerHex for …` was refused with "`fmt` ships as a module
// and `LowerHex` is not built in it yet" and the trait's path was `E0405`. The one
// thing this case does not pin is the `#` flag: a prefix is the format leaf's
// (`fmt/spec_radix_edges.rs` pins `{:#X}` as `0xFF`), because a placeholder's flags
// never reach a body in this build — `Formatter::alternate` says so in its own doc.
// A `{:#x}` on a type whose own `LowerHex` forwards to an integer is refused by
// name rather than printed without its prefix.
// ---
use std::fmt;

struct Radix<T>(T);

impl fmt::Display for Radix<u32> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::LowerHex::fmt(&self.0, f)
    }
}

impl fmt::Display for Radix<i8> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::LowerHex::fmt(&self.0, f)
    }
}

fn main() {
    println!("{}", Radix(255u32));
    println!("{}", Radix(0u32));
    println!("{}", Radix(-128i8));
}
