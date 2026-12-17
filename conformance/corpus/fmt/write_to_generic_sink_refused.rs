// kind = "pass"
// stdout = "[n ][7][ done]\n"
// exit = 0
//
// `write!` into a sink whose type carries a generic parameter — anyhow's
// `Indented<'_, D> where D: Write` reaches `write!(self.inner, …)` this way.
// The sink here was a struct literal's, so its argument was still the inference
// variable that settled it (`Wrap<?0>` on the interned row after `?0` was
// `String`), and the lookup against that open row found no impl at all; reading
// the sink through its variables first is what answers the bound. The decorator,
// its own `write_str` and the pieces are the sink's own, so the bracket lands
// where rustc puts it and the tally `[n ][7][ done]` is the same three calls.
// A concrete sink runs in `conformance/corpus/fmt/write_to_sink.rs`.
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
