// kind = "pass"
// stdout = "  hello world\n\n"
// exit = 0
//
// A decorator over a **formatter** — anyhow's `Indented<'a, D> { inner: &'a mut D }`
// built with `inner: f` inside a `Display` body, so `D` settles on `Formatter`.
// Two rows this build did not have are what it asks for: `impl Write for Formatter`
// (rustc has it, and without it `Formatter: Write` does not hold, so the decorator's
// `impl<T: Write> Write for Indented<'_, T>` does not apply at that instantiation);
// and the struct literal as a *reborrow* position, because the literal stands in a
// loop and `f` is read again on the next iteration — rustc's coercion borrows
// through the `&mut` rather than moving it (`E0382` here before).
//
// The decorator's own `write_str` brackets the first piece only, so "  hello "
// and "world\n" are the two calls a reader sees, and the trailing blank line is
// `println!`'s.
// ---
use std::fmt::{self, Write};

struct Indented<'a, D> {
    inner: &'a mut D,
    started: bool,
}

impl<T> Write for Indented<'_, T>
where
    T: Write,
{
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if !self.started {
            self.started = true;
            self.inner.write_str("  ")?;
        }
        self.inner.write_str(s)
    }
}

struct Text;

impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let mut indented = Indented { inner: f, started: false };
        write!(indented, "hello ")?;
        writeln!(indented, "world")
    }
}

fn main() {
    println!("{}", Text);
}
