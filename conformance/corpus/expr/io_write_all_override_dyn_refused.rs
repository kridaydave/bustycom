// kind = "pass"
// stdout = "0\n"
// exit = 0
// notes = "`write_all` is a provided method of `Write` now: the `impl`'s own body is the slot a `&mut dyn Write` dispatch runs."
//
// The override reached through a trait object, which is the path an adapter like
// anstyle walks: rustc dispatches `write_all` through the object's table, finds the
// `impl`'s own body, and the counter reads `0`. The trait's declaration carries the
// walk as a provided body, so an impl that writes its own shadows it on the impl and
// in the table alike, and the bytes the override refused are never written.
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
