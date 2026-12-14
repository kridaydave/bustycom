// kind = "pass"
// stdout = "0\n"
// exit = 0
// notes = "An `impl` that declares `write_all` now owns the slot: the direct call runs the override and writes nothing."
//
// rustc lets an `impl` replace the provided `Write::write_all`, and this override
// accepts nothing, so the counter reads `0`. The trait's declaration carries the walk
// as a provided body, so an impl that writes its own shadows it — that is what the
// refusal here was waiting for, and the provided-method mechanism now removes it.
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
