// kind = "pass"
// stdout = "6\n2\n"
// exit = 0
// notes = "The trait's provided `write_all` runs for an impl that leaves it out: six bytes through `&mut dyn Write`, two through a direct call."
// ---
//
// The other half of the provided method: an impl that writes only `write` and
// `flush` inherits `write_all`, and the inherited body reaches the impl's own `write`
// both through the object's table and on a direct call.
use std::io::Write;

struct Plain {
    bytes: usize,
}

impl Write for Plain {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.bytes += buf.len();
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn main() {
    let mut plain = Plain { bytes: 0 };
    let through: &mut dyn Write = &mut plain;
    through.write_all(b"abcdef").unwrap();
    println!("{}", plain.bytes);

    let mut direct = Plain { bytes: 0 };
    direct.write_all(b"xy").unwrap();
    println!("{}", direct.bytes);
}
