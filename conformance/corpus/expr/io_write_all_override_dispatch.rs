// kind = "pass"
// stdout = "true 30\ntrue 3\ntrue true 4 0\ntrue 20\n"
// exit = 0
//
// The discriminating pair for a provided-member override: two writers, one `impl`
// that writes its own `Write::write_all` and one that leaves the member to the
// trait, driven through the same call. The override counts ten bytes per byte
// written and the walk counts one, so a build that accepted the override and then
// ignored it prints the pair `3 30` in place of `30 3` — the same call, different
// bytes, which is the whole question.
//
// The third writer is the shape that made this a wall rather than a preference:
// serde_json's `WriterFormatter` writes `write_all` itself and its `write` calls
// `self.write_all`, so a `write_all` lowered to a walk over `write` walked back
// into itself. The fourth is the same override reached through a `where W:
// io::Write` bound, which is how serde_json's `Formatter` methods spell it.
// ---
use std::io::Write;

struct Doubling {
    total: usize,
}

impl Write for Doubling {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.total += buf.len();
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }

    fn write_all(&mut self, buf: &[u8]) -> std::io::Result<()> {
        self.total += buf.len() * 10;
        Ok(())
    }
}

struct Plain {
    total: usize,
}

impl Write for Plain {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.total += buf.len();
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct Buffered {
    total: usize,
    held: usize,
}

impl Write for Buffered {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.write_all(buf)?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.total += self.held;
        self.held = 0;
        Ok(())
    }

    fn write_all(&mut self, buf: &[u8]) -> std::io::Result<()> {
        self.held += buf.len();
        Ok(())
    }
}

fn through_bound<W: Write>(w: &mut W, buf: &[u8]) -> std::io::Result<()> {
    w.write_all(buf)
}

fn main() {
    let mut doubled = Doubling { total: 0 };
    let first = doubled.write_all(b"abc");
    let mut plain = Plain { total: 0 };
    let second = plain.write_all(b"abc");
    println!("{} {}", first.is_ok(), doubled.total);
    println!("{} {}", second.is_ok(), plain.total);

    let mut buffered = Buffered { total: 0, held: 0 };
    let third = buffered.write(b"abcd");
    let fourth = Write::flush(&mut buffered);
    println!("{} {} {} {}", third.is_ok(), fourth.is_ok(), buffered.total, buffered.held);

    let mut bounded = Doubling { total: 0 };
    let fifth = through_bound(&mut bounded, b"ab");
    println!("{} {}", fifth.is_ok(), bounded.total);
}
