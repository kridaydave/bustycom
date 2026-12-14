// kind = "pass"
// stdout = "2\n5\n6\n"
// exit = 0
//
// `core::fmt::Write::write_char` is a provided method: rustc's declaration gives
// it the body `self.write_str(c.encode_utf8(…))`, so a sink that writes only
// `write_str` is a complete impl and a call to `write_char` runs the declaration's
// body at that type. This build declared it required and had no body for it, so
// `anyhow`'s three `impl Write` blocks — `Quoted`, `Buf` and `Indented`, each
// writing `write_str` alone, with `Indented` calling `self.inner.write_char('\n')`
// under a `T: Write` bound — were `E0046`. The two calls below are that shape: the
// one inside `Forward` resolves through the bound rather than through a row the
// impl wrote, and the scalar is multi-byte, so the body's own encoding runs.
// ---
use core::fmt::{self, Write};

struct Tally {
    bytes: usize,
}

impl Write for Tally {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.bytes = self.bytes + s.len();
        fmt::Result::Ok(())
    }
}

struct Forward<'a, T> {
    inner: &'a mut T,
}

impl<T: Write> Write for Forward<'_, T> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.inner.write_char('>')?;
        self.inner.write_str(s)
    }
}

fn emit<T: Write>(sink: &mut T) {
    let _ = sink.write_char('\n');
}

fn main() {
    let mut t = Tally { bytes: 0 };
    let _ = t.write_char('é');
    println!("{}", t.bytes);

    let mut f = Forward { inner: &mut t };
    let _ = f.write_str("ab");
    println!("{}", t.bytes);

    emit(&mut t);
    println!("{}", t.bytes);
}
