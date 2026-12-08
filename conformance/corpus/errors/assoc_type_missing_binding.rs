// kind = "error"
// code = "E0046"
//
// An impl that does not bind an associated type its trait declares.
// ---
trait Sealed {
    type Buffer;
    fn write(self, buf: &mut Self::Buffer) -> i64;
}

struct Buf {
    n: i64,
}

impl Sealed for Buf {
    fn write(self, buf: &mut Self::Buffer) -> i64 {
        buf.n
    }
}

fn main() {
    println!("x");
}
