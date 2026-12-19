// kind = "refuse"
// stdout = "0\n"
// exit = 0
// code = "BUSTY002"
// phrase = "`&dyn Write` over the type `Sink`, which writes its own `write_all`"
//
// The same override reached through a trait object, which is the path an adapter
// like anstyle walks: rustc dispatches `write_all` through the object's table,
// finds the `impl`'s own body, and the counter reads `0`. This build's table for
// `dyn Write` is the declaration's own member list — `write` and `flush` — because
// the modelled trait relates `write_all` to `write` in a table *beside* the trait
// rather than as a member the declaration carries, so the object has no slot the
// override could occupy and a call through it would run the walk over `write`
// instead. A concrete receiver is a call the `impl`'s body answers (see
// `io_write_all_override_refused`); a trait object names no concrete type at the
// call, so the coercion is where the concrete type is still known, and it is
// refused there by name rather than answered wrongly.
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
