// kind = "pass"
// stdout = "x\u03c3x\u03c3 ba\ufb04e\n\u00e4\u00f6\u00fc \u03c3\u03c2\nplain\n"
// exit = 0
// ---
// heck's `lowercase` writes a character's case mapping straight into a formatter:
// `write!(f, "{}", c.to_lowercase())`, where `to_lowercase` answers an iterator
// struct that itself implements `Display`. The final-sigma rule is the crate's
// own: a `Σ` with nothing behind it in the peeked stream is `ς`, so the
// `Peekable` decides between one `write!` and another, and the two must not
// disagree about how many characters the mapping produced.
use core::fmt;

fn lowercase(s: &str, f: &mut fmt::Formatter) -> fmt::Result {
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == 'Σ' && chars.peek().is_none() {
            write!(f, "ς")?;
        } else {
            write!(f, "{}", c.to_lowercase())?;
        }
    }
    Ok(())
}

struct Lower<'a>(&'a str);

impl fmt::Display for Lower<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        lowercase(self.0, f)
    }
}

fn main() {
    println!("{}", Lower("XΣXΣ baﬄe"));
    println!("{}", Lower("ÄÖÜ ΣΣ"));
    println!("{}", Lower("plain"));
}
