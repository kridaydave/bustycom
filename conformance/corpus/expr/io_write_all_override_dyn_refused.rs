// kind = "refuse"
// stdout = "0\n"
// exit = 0
// code = "BUSTY002"
// phrase = "an `impl` of `std::io::Write` that declares `write_all`"
//
// The same override reached through a trait object, which is the path an adapter like
// anstyle walks: rustc dispatches `write_all` through the object's table, finds the
// `impl`'s own body, and the counter reads `0`. A call through `&mut dyn Write` names
// no concrete type, so no check at the call site could see the override — the
// declaration is where this build refuses it, and that covers the object path
// wherever the object came from. Without the refusal this program wrote the three
// bytes the override refused.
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
    let writer: &mut dyn Write = &mut sink;
    writer.write_all(b"abc").unwrap();
    println!("{}", sink.bytes);
}
