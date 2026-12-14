// kind = "pass"
// stdout = "hELLO\nz\n[]\n\u00e9\u00c9\n"
// exit = 0
// ---
// heck's `capitalize`: the first character's byte index is dropped (`if let
// Some((_, c)) = char_indices.next()`), the second step's index is what the rest
// of the word is sliced from (`&s[i..]`), and an empty string runs neither
// branch. A `char_indices` iterator stepped twice, then abandoned while the
// string it borrowed is sliced by the index it answered.
use core::fmt;

fn capitalize(s: &str, f: &mut fmt::Formatter) -> fmt::Result {
    let mut char_indices = s.char_indices();
    if let Some((_, c)) = char_indices.next() {
        write!(f, "{}", c.to_lowercase())?;
        if let Some((i, _)) = char_indices.next() {
            write!(f, "{}", &s[i..])?;
        }
    }
    Ok(())
}

struct Cap<'a>(&'a str);

impl fmt::Display for Cap<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        capitalize(self.0, f)
    }
}

fn main() {
    println!("{}", Cap("hELLO"));
    println!("{}", Cap("Z"));
    println!("[{}]", Cap(""));
    println!("{}", Cap("éÉ"));
}
