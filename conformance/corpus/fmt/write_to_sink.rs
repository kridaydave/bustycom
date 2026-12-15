// kind = "pass"
// stdout = "<n=><7>< tail>\n14\n4 10\n1 4\n"
// exit = 0
//
// `write!` over a crate's own `core::fmt::Write` sink rather than a `&mut Formatter`
// — `anyhow`'s `Indented` and `clap`'s markdown writer both write that way. The macro
// was refused with "writes through a `&mut Formatter`, and this is `Indented`". Each
// piece is now formatted into a buffer of its own and handed to the sink's own
// `write_str`, which is the granularity rustc's adapter writes at, so the bracket
// sink's `<` and `>` land where rustc puts them and the call tally agrees. The binding
// is borrowed, not moved, so it is still readable after the macro, and `&mut sink`
// writes the same bytes as a sink named by value.
//
// Two divergences sit under it, both from rustc's handling of literal arguments: a
// placeholder whose argument is a *constant* is folded by rustc into the text
// before the call — one `write_str` for the whole piece, where this build writes a
// piece per literal and per argument — and a constant `char` reaches `write_char`
// there and `write_str` here. A variable argument, which is every call site in the
// reference tree, agrees byte for byte, and that is what this case pins.
// ---
use core::fmt::{self, Write};

struct Bracket {
    text: String,
}

impl Write for Bracket {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.text.push('<');
        self.text.push_str(s);
        self.text.push('>');
        fmt::Result::Ok(())
    }

    fn write_char(&mut self, c: char) -> fmt::Result {
        self.text.push(c);
        fmt::Result::Ok(())
    }
}

struct Tally {
    calls: usize,
    bytes: usize,
}

impl Write for Tally {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.calls = self.calls + 1;
        self.bytes = self.bytes + s.len();
        fmt::Result::Ok(())
    }

    fn write_char(&mut self, c: char) -> fmt::Result {
        self.calls = self.calls + 1;
        self.bytes = self.bytes + 1;
        fmt::Result::Ok(())
    }
}

fn build(t: &mut Tally, n: i64) -> fmt::Result {
    write!(t, "n={}!", n)?;
    write!(t, "plain")
}

fn main() {
    let mut b = Bracket { text: String::new() };
    let seven = 7;
    let r = write!(b, "n={} tail", seven);
    let _ = r;
    println!("{}", b.text.as_str());
    println!("{}", b.text.len());
    let mut t = Tally { calls: 0, bytes: 0 };
    let _ = build(&mut t, 42);
    println!("{} {}", t.calls, t.bytes);
    let mut s = Tally { calls: 0, bytes: 0 };
    let thousand = 1000;
    let _ = write!(&mut s, "{}", thousand);
    println!("{} {}", s.calls, s.bytes);
}
