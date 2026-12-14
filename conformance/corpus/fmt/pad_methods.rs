// kind = "pass"
// stdout = "[abc-]\n[abc-]\n"
// exit = 0
//
// `Formatter::pad`: the call a `Display` body makes when it wants its text laid
// out at the placeholder's width. This build does not carry a width down to a sink
// (a spec on a value whose own `fmt` runs is refused, see `fill_multibyte_refused`),
// so `pad` writes the text as it stands — the bytes rustc prints when no width was
// written either.
// ---
use core::fmt::{self, Display};

struct Word;

impl Display for Word {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.pad("abc")?;
        f.pad("-")
    }
}

fn main() {
    println!("[{}]", Word);
    println!("[{}]", format!("{}", Word));
}
