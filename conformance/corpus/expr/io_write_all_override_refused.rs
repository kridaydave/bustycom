// kind = "refuse"
// stdout = "0\n"
// exit = 0
// code = "BUSTY002"
// phrase = "an `impl` of `std::io::Write` that declares `write_all`"
//
// rustc lets an `impl` replace the provided `Write::write_all`, and this override
// accepts nothing, so on a real toolchain the counter reads `0`. This build lowers
// `write_all` from `write` as a body beside the trait rather than as a member an
// `impl` may replace, so the declaration was accepted and then ignored: the same
// program printed `3` here — the three bytes the override said not to write — and
// nothing in the lane results could see it. Refused at the declaration, which is the
// only place that knows an override exists; a wrong answer is worse than a refusal,
// and the provided-method mechanism removes the refusal when it lands.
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
