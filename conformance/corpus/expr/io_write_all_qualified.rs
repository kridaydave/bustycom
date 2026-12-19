// kind = "pass"
// stdout = "true true 120\ntrue true 4 true\n"
// exit = 0
//
// A provided member written through its trait's path with the receiver as the
// first argument: `Write::write_all(&mut w, buf)`. rustc reads that as the method
// `w.write_all(buf)`, and so must this build — the modelled `io` traits declare
// `write` and `flush` and relate `write_all` to them in a table, so the path
// spelling found no member and answered `no function or associated item named
// `write_all` found for trait `Write``, naming the trait's own provided member
// absent one line after a case that dispatches it.
//
// Both writers are here: the override counts ten bytes a byte, the walk counts
// one. `Write::write` and `Write::flush` are the declared members beside it.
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
        self.total += 100;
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

fn main() {
    let mut doubled = Doubling { total: 0 };
    let first = Write::write_all(&mut doubled, b"ab");
    let second = Write::flush(&mut doubled);
    println!("{} {} {}", first.is_ok(), second.is_ok(), doubled.total);

    let mut plain = Plain { total: 0 };
    let third = Write::write_all(&mut plain, b"ab");
    let fourth = Write::write(&mut plain, b"c");
    let fifth = plain.write_all(b"d");
    println!("{} {} {} {}", third.is_ok(), fourth.is_ok(), plain.total, fifth.is_ok());
}
