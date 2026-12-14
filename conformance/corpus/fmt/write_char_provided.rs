// kind = "pass"
// stdout = "caf\u00e9~ \n"
// exit = 0
//
// `core::fmt::Write`'s provided `write_char`: rustc encodes the scalar and hands
// the bytes to `write_str`, so an impl declares one method and gets the other.
// `Meter` writes only `write_str`, and `write_char` is called twice through the
// provided body — `\u{e9}` (two bytes) and `~` (one) — so an impl that has to
// write `write_char` itself refuses this program, and a default body that dropped
// the encoding would append neither.
// ---
use core::fmt;
use core::fmt::Write;

struct Meter {
    bytes: usize,
    text: String,
}

impl fmt::Write for Meter {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.bytes = self.bytes + s.len();
        self.text.write_str(s)?;
        Ok(())
    }
}

struct Glyph;

impl fmt::Display for Glyph {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut m = Meter { bytes: 0, text: String::new() };
        m.write_str("caf")?;
        m.write_char('\u{e9}')?;
        m.write_char('~')?;
        f.write_str(m.text.as_str())?;
        f.write_char(' ')
    }
}

fn main() {
    println!("{}", Glyph);
}
