// kind = "pass"
// stdout = "37777777777\n100\n"
// exit = 0
//
// `Octal::fmt(&i32, f)` — the trait called by name, which is how a wrapper's own
// `Display` body forwards an integer to a radix the placeholder it was written for
// did not ask for. `quote`'s `IdentFragmentAdapter` is written this way for all
// four radix traits.
//
// A negative prints the two's complement **at the type's own width**, which is
// rustc's rule for a radix other than ten: `-1i32` is eight `f`s of octal, not the
// twenty-two a sign extension through `u64` would write. That is what the row's
// cast through `u32` is for, and why `-1i8` (in the `Binary` case beside this one)
// is eight bits and not sixty-four.
//
// `Octal` and its three siblings shipped nowhere in this build before: `impl
// fmt::Octal for …` was refused with "`fmt` ships as a module and `Octal` is not
// built in it yet", and the trait's own path was `E0405`. The placeholder's own
// radix is a leaf and printed rustc's bytes already (`fmt/spec_radix_edges.rs`);
// this case pins the *named* surface, not the format string.
// ---
use std::fmt;

struct Radix<T>(T);

impl fmt::Display for Radix<i32> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Octal::fmt(&self.0, f)
    }
}

fn main() {
    println!("{}", Radix(-1i32));
    println!("{}", Radix(64i32));
}
