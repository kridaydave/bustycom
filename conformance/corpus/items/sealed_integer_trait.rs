// kind = "pass"
// stdout = "20\n23\n"
// exit = 0
// ---
// itoa's buffer API: `pub trait Integer: private::Sealed { const MAX_STR_LEN:
// usize; }` over a `Sealed` that is `Copy` and carries `fn write(self, buf: &mut
// Self::Buffer) -> &str`, plus `format<I: Integer>(&mut self, i: I)`, which
// dispatches through the bound and reads `I::MAX_STR_LEN` from the same
// instantiation. The sealing is the point: `Integer` is not implemented outside
// the crate, and the by-value receiver copies the integer it formats.
trait Integer: Sealed {
    const MAX_STR_LEN: usize;
}

trait Sealed: Copy {
    fn write(self, buf: &mut [u8]) -> usize;
}

impl Integer for u32 {
    const MAX_STR_LEN: usize = 10;
}

impl Sealed for u32 {
    fn write(self, buf: &mut [u8]) -> usize {
        let mut v = self;
        let mut off = buf.len();
        if v == 0 {
            off -= 1;
            buf[off] = b'0';
        }
        while v != 0 {
            off -= 1;
            buf[off] = b'0' + (v % 10) as u8;
            v /= 10;
        }
        off
    }
}

struct Buffer {
    bytes: [u8; 24],
}

impl Buffer {
    fn new() -> Buffer {
        Buffer { bytes: [0u8; 24] }
    }

    fn format<I: Integer>(&mut self, i: I) -> usize {
        let n = i.write(&mut self.bytes);
        if n > I::MAX_STR_LEN {
            return n;
        }
        n
    }
}

fn main() {
    let mut b = Buffer::new();
    println!("{}", b.format(1234u32));
    let v: u32 = 7;
    println!("{}", b.format(v));
}
