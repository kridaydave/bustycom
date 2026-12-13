// kind = "pass"
// stdout = "true true 6\nfalse true\n"
// exit = 0
//
// `Write::write_all` is rustc's *provided* method: `std::io::Write` declares
// `write` and `flush`, and `write_all` is handed to every writer from them. This
// build has no provided methods, so the call is lowered to the body rustc provides —
// a run at a time until the buffer empties, `Ok(())` when it does — which the
// modelled `io` module spells out and the checker calls.
//
// Two receivers, because they are two different lowerings: a `&mut dyn Write`
// dispatches `write` through the object's table, and a concrete writer calls its own
// `write`. The third check is the error the provided body answers when a writer
// accepts nothing, which is not `Ok(())` in either arm.
// ---
use std::io::Write;

struct Sink {
    bytes: Vec<u8>,
}

impl Write for Sink {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let mut i = 0usize;
        while i < buf.len() {
            self.bytes.push(buf[i]);
            i = i + 1;
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct Stuck {
    seen: usize,
}

impl Write for Stuck {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.seen = self.seen + buf.len();
        Ok(0)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn write_through(w: &mut dyn Write, bytes: &[u8]) -> std::io::Result<()> {
    w.write_all(bytes)
}

fn main() {
    let mut sink = Sink { bytes: Vec::new() };
    let through = write_through(&mut sink, b"hello");
    let direct = sink.write_all(b"!");
    println!("{} {} {}", through.is_ok(), direct.is_ok(), sink.bytes.len());

    let mut stuck = Stuck { seen: 0 };
    let refused = stuck.write_all(b"hello");
    println!("{} {}", refused.is_ok(), stuck.write(b"x").is_ok());
}
