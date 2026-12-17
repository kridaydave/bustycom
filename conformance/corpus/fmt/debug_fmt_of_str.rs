// kind = "pass"
// stdout = "\"a\\tb\"\n\"a b\"\nplain\n\"\"\n"
// exit = 0
//
// `Debug::fmt(x, f)` with `x: &str` — the qualified spelling over the *unsized*
// `str`, not over a reference to a reference. The argument is exactly the `&Self`
// the method declares, so rustc settles `Self = str` and reads core's
// `impl Debug for str`; a build with no such row refuses a program rustc runs:
//
//     error[E0277]: the trait bound `str: Debug` is not satisfied: `Debug::fmt` has no impl for it
//
// clap_builder writes this in `src/util/escape.rs`: `struct Escape<'s>(&'s str)`
// whose `Display` answers `std::fmt::Debug::fmt(self.0, f)` where the text needs
// escaping. The second line is the neighbouring spelling in the same body,
// `self.0.fmt(f)`, which is `Display` for the same `str` and has its own row; the
// third is the empty string, which the debug leaf prints as two quotes and nothing
// between them. A row that wrote the text unquoted passes line two and fails one
// and three.
// ---
use std::fmt;

struct Escape<'s>(&'s str);

impl<'s> fmt::Debug for Escape<'s> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.0, f)
    }
}

struct Show<'s>(&'s str);

impl<'s> fmt::Display for Show<'s> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() || self.0.contains(char::is_whitespace) {
            fmt::Debug::fmt(self.0, f)
        } else {
            self.0.fmt(f)
        }
    }
}

fn main() {
    println!("{:?}", Escape("a\tb"));
    println!("{}", Show("a b"));
    println!("{}", Show("plain"));
    println!("{}", Show(""));
}
