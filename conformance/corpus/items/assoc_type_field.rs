// kind = "refuse"
// code = "BUSTY002"
// stdout = "3\n"
// exit = 0
//
// A struct field whose type is an associated type: its layout exists only at an
// instantiation, and this build reads a template's field types once. Refused by
// name rather than read as a field that has no type.
// ---
trait Sealed {
    type Buffer;
    fn write(self) -> i64;
}

struct Holder<T: Sealed> {
    b: T::Buffer,
}

struct Buf {
    n: i64,
}

impl Sealed for u8 {
    type Buffer = Buf;
    fn write(self) -> i64 {
        7
    }
}

fn main() {
    let h: Holder<u8> = Holder { b: Buf { n: 3 } };
    println!("{}", h.b.n);
}
