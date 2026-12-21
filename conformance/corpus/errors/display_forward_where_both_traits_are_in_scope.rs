// kind = "error"
// code = "E0034"
// ---
//
// The direction a forwarded `fmt` must not drift in. `Both` implements `Display` and
// `Debug`, and this file imports both, so the field's `fmt` is `E0034 multiple
// applicable items in scope` in rustc — the impl header's trait is one more name in
// scope, not a preference over another.
//
// A lookup that treated the enclosing impl's trait as a tie-breaker rather than as a
// scope rule would pick `Display` here and print `D`.
// ---
use std::fmt::{Debug, Display, Formatter, Result};

struct Both;

impl Display for Both {
    fn fmt(&self, f: &mut Formatter) -> Result {
        f.write_str("D")
    }
}

impl Debug for Both {
    fn fmt(&self, f: &mut Formatter) -> Result {
        f.write_str("B")
    }
}

struct W(Both);

impl Display for W {
    fn fmt(&self, f: &mut Formatter) -> Result {
        self.0.fmt(f)
    }
}

fn main() {
    println!("{}", W(Both));
}
