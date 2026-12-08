// kind = "refuse"
// code = "BUSTY002"
// stdout = "2\n"
// exit = 0
//
// The impl that binds the associated type is written *below* the block whose
// method signature names it. This build reads an impl's associated types where
// that block is read, so the later binding is refused by name rather than carried
// as a projection nothing settles. rustc accepts this order.
// ---
trait Sealed {
    type Buffer;
    fn write(self, buf: &mut Self::Buffer) -> i64;
}

trait Encode: Sealed {
    fn encode(self, buf: &mut Self::Buffer) -> i64;
}

struct Buf {
    n: i64,
}

impl Encode for u8 {
    fn encode(self, buf: &mut Self::Buffer) -> i64 {
        buf.n + self as i64
    }
}

impl Sealed for u8 {
    type Buffer = Buf;
    fn write(self, buf: &mut Self::Buffer) -> i64 {
        buf.n
    }
}

fn main() {
    let mut b = Buf { n: 1 };
    println!("{}", 1u8.encode(&mut b));
}
