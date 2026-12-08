// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// The sealed-trait shape a published crate writes: a public trait whose
// supertrait lives in a private module declares the associated type, and the
// bound `T: Encode` reaches it through `Encode: private::Sealed`.
// ---
use private::Sealed;

mod private {
    pub trait Sealed: Copy {
        type Buffer: 'static;
        fn write(self, buf: &mut Self::Buffer) -> usize;
    }
}

pub struct Buf {
    pub n: usize,
}

trait Encode: private::Sealed {
    fn encode(self, buf: &mut Self::Buffer) -> usize;
}

impl private::Sealed for u8 {
    type Buffer = Buf;
    fn write(self, buf: &mut Self::Buffer) -> usize {
        buf.n = buf.n + self as usize;
        1
    }
}

impl Encode for u8 {
    fn encode(self, buf: &mut Self::Buffer) -> usize {
        self.write(buf) + 1
    }
}

fn fill<T: Encode>(v: T, buf: &mut <T as Sealed>::Buffer) -> usize {
    v.encode(buf)
}

fn main() {
    let mut b = Buf { n: 1 };
    println!("{}", fill(1u8, &mut b));
}
