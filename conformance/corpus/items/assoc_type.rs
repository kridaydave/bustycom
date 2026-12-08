// kind = "pass"
// stdout = "13\n4\n"
// exit = 0
//
// A trait declares an associated type, an impl binds it, and a function bounded
// on the trait names it: `&mut T::Buffer` is the type the impl gave.
// ---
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
        buf.n = buf.n + self as i64;
        buf.n
    }
}

fn fill<T: Sealed>(v: T, buf: &mut T::Buffer) -> i64 {
    v.write(buf)
}

fn main() {
    let mut b = Buf { n: 10 };
    println!("{}", fill(3u8, &mut b));
    let mut c = Buf { n: 0 };
    println!("{}", fill(4u8, &mut c));
}
