// kind = "pass"
// stdout = "0\n"
// exit = 0
//
// rustc lets an `impl` replace the provided `Write::write_all`, and this override
// accepts nothing, so the counter reads `0`. This case used to be a refusal: the
// build lowered `write_all` from `write` as a body beside the trait rather than as
// a member an `impl` may replace, so a declaration was accepted and then ignored
// and the program printed `3` — the three bytes the override said not to write.
// The call now dispatches to the `impl`'s own body whenever the `impl` writes one,
// and the refusal that stood in its place is gone; the case keeps the name it was
// opened under because a case is promoted where it is, never renamed.
// ---
use std::io::Write;

struct Sink {
    bytes: usize,
}

impl Write for Sink {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.bytes += buf.len();
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }

    fn write_all(&mut self, _buf: &[u8]) -> std::io::Result<()> {
        Ok(())
    }
}

fn main() {
    let mut sink = Sink { bytes: 0 };
    sink.write_all(b"abc").unwrap();
    println!("{}", sink.bytes);
}
