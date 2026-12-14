// kind = "pass"
// stdout = "3\nhead-v=42!\n10\n"
// exit = 0
//
// `core::fmt::Write::write_fmt`, the one method rustc provides on the trait, over
// a crate's own sink and over a `String`. The trait carried only the two required
// methods, so `clap_derive`'s `self.output.write_fmt(arguments)` and anyhow's
// `Quoted(…).write_fmt(…)` were `E0599`. The body appends the `Arguments`' own text,
// which is what this build's `Arguments` holds. A fully-qualified
// `Write::write_fmt(&mut w, args)` — serde_core's spelling in a trait default body —
// still fails to link, because a provided body reached that way is never
// instantiated.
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

    fn write_char(&mut self, c: char) -> fmt::Result {
        self.bytes = self.bytes + 1;
        fmt::Result::Ok(())
    }
}

fn main() {
    let mut t = Tally { bytes: 0 };
    let _ = t.write_fmt(format_args!("ab{}", 7));
    let _ = t.write_fmt(format_args!(""));
    println!("{}", t.bytes);
    let mut s = String::new();
    let _ = s.write_str("head-");
    let _ = s.write_fmt(format_args!("v={}", 42));
    let _ = s.write_char('!');
    println!("{}", s);
    println!("{}", s.len());
}
