// kind = "refuse"
// code = "BUSTY002"
// stdout = "[n ][7][ done]\n"
// exit = 0
//
// `write!` into a sink whose type carries a generic parameter — anyhow's
// `Indented<'_, D> where D: Write` reaches `write!(self.inner, …)` this way. rustc
// writes the pieces through the bound; this build's call names a body that
// monomorphisation never instantiates, so the program type-checked and then failed
// to *link* (`undefined reference to busty_<crate>_<n>`). Refused by name now, with
// the mono/trait lane owning the fix. A concrete sink runs
// (`conformance/corpus/fmt/write_to_sink.rs`).
// ---
use core::fmt::{self, Write};

struct Wrap<'a, W: fmt::Write> {
    inner: &'a mut W,
}

impl<'a, W: fmt::Write> fmt::Write for Wrap<'a, W> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.inner.write_str("[")?;
        self.inner.write_str(s)?;
        self.inner.write_str("]")
    }
    fn write_char(&mut self, c: char) -> fmt::Result {
        self.inner.write_char(c)
    }
}

fn shout<W: fmt::Write>(w: &mut W, n: i64) -> fmt::Result {
    let mut inner = Wrap { inner: w };
    write!(inner, "n {}", n)?;
    write!(inner, " done")
}

fn main() {
    let mut s = String::new();
    let r = shout(&mut s, 7);
    let _ = r;
    println!("{}", s);
}
