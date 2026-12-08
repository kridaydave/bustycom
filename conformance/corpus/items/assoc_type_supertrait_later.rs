// kind = "pass"
// stdout = "6\n"
// exit = 0
//
// The supertrait is declared below its user, and the associated type it declares
// is reached from a bound on the subtrait: the declarations are registered before
// any struct, signature or impl block reads one.
// ---
trait Encode: Sealed {
    fn encode(self) -> i64;
}

trait Sealed {
    type Buffer;
    fn write(self, buf: &mut Self::Buffer) -> i64;
}

struct Buf {
    n: i64,
}

impl Sealed for u8 {
    type Buffer = Buf;
    fn write(self, buf: &mut Self::Buffer) -> i64 {
        buf.n
    }
}

impl Encode for u8 {
    fn encode(self) -> i64 {
        4
    }
}

fn use_it<T: Encode>(v: T, buf: &mut T::Buffer) -> i64 {
    v.write(buf) + 4
}

fn main() {
    let mut b = Buf { n: 2 };
    println!("{}", use_it(1u8, &mut b));
}
