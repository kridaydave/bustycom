// kind = "pass"
// stdout = "Camel-Case-Here\nsolo\n"
// exit = 0
// ---
// heck's architecture in one function: a generic `transform` taking two closure
// parameters — `FnMut(&str, &mut fmt::Formatter) -> fmt::Result` and
// `FnMut(&mut fmt::Formatter) -> fmt::Result` — threading one `&mut Formatter`
// through both and forwarding their `?` to its own `fmt::Result`, reaching all of
// it from an `impl fmt::Display` on a borrowed wrapper. A body that returns
// `fmt::Result` and propagates another's is what makes a `Display` implementation
// composable, and it is how every case-conversion crate is written.
use core::fmt;

fn transform<F: FnMut(&str, &mut fmt::Formatter) -> fmt::Result,
             G: FnMut(&mut fmt::Formatter) -> fmt::Result>(
    s: &str,
    mut with_word: F,
    mut boundary: G,
    f: &mut fmt::Formatter,
) -> fmt::Result {
    let mut first = true;
    for word in s.split('|') {
        if !first {
            boundary(f)?;
        }
        first = false;
        with_word(word, f)?;
    }
    Ok(())
}

fn lowercase(s: &str, f: &mut fmt::Formatter) -> fmt::Result {
    for c in s.chars() {
        write!(f, "{}", c)?;
    }
    Ok(())
}

struct Dashed<'a>(&'a str);

impl fmt::Display for Dashed<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        transform(self.0, lowercase, |f| write!(f, "-"), f)
    }
}

fn main() {
    println!("{}", Dashed("Camel|Case|Here"));
    println!("{}", Dashed("solo"));
}
